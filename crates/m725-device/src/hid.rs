//! OS/HID layer: `hidapi` backend, device enumeration and selection.
//!
//! Configuration and battery operations can open either the wired collection
//! (VID `0x320F`, PID `0x226E`, usage page `0xFF1C`, usage `0x0092`,
//! fallback: interface number 1 when usage data is unreported) or the 2.4 GHz
//! receiver collection (PID `0x226F`, same usage). [`open_config`] applies a
//! [`LinkPreference`]: `Auto` prefers the wired collection when both are
//! present, otherwise uses the receiver.

use std::fmt;

use hidapi::{DeviceInfo, HidApi};
use m725_protocol::{PID_RECEIVER, PID_WIRED, USAGE, USAGE_PAGE, VID};

use crate::session::{LinkKind, Transport, TransportError};

/// Plain-data view of an enumerated HID device, for selection logic and tests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceCandidate {
    pub vendor_id: u16,
    pub product_id: u16,
    pub interface_number: i32,
    pub usage_page: u16,
    pub usage: u16,
}

fn choose_config_index_for_pid(candidates: &[DeviceCandidate], pid: u16) -> Option<usize> {
    if let Some(i) = candidates.iter().position(|c| {
        c.vendor_id == VID && c.product_id == pid && c.usage_page == USAGE_PAGE && c.usage == USAGE
    }) {
        return Some(i);
    }
    candidates
        .iter()
        .position(|c| c.vendor_id == VID && c.product_id == pid && c.usage_page == 0 && c.interface_number == 1)
}

/// Pick the wired configuration collection from enumerated candidates.
///
/// 1. Prefer an exact match: VID, PID `0x226E`, usage page `0xFF1C`, usage
///    `0x0092` (the captured MI_01 / Col02 collection).
/// 2. Otherwise fall back to VID, PID `0x226E`, interface 1, but only when the
///    usage page is unreported (`0`), so other known interfaces are not picked.
/// 3. Never pick the dongle PID `0x226F` or another vendor.
pub fn choose_config_index(candidates: &[DeviceCandidate]) -> Option<usize> {
    choose_config_index_for_pid(candidates, PID_WIRED)
}

/// Pick the receiver configuration collection: VID, PID `0x226F`, usage page
/// `0xFF1C`, usage `0x0092` (captured live on MI_01 / Col02), with the same
/// interface-1 fallback only when usage is unreported. Never picks wired PID.
pub fn choose_receiver_index(candidates: &[DeviceCandidate]) -> Option<usize> {
    choose_config_index_for_pid(candidates, PID_RECEIVER)
}

/// Device enumeration error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeviceError {
    /// hidapi could not be initialised or enumerate devices.
    HidInit(String),
    /// The requested configuration collection is not present.
    NotFound { link: &'static str, pid: u16 },
    /// Neither the wired nor the receiver configuration collection is present.
    NoBatteryLink,
    /// The collection was found but could not be opened.
    Open { path: String, message: String },
}

impl fmt::Display for DeviceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DeviceError::HidInit(msg) => write!(f, "HID initialisation failed: {msg}"),
            DeviceError::NotFound { link, pid } => write!(
                f,
                "no {link} Redragon M725-LIT config collection found (VID 0x320F, PID 0x{pid:04X}, \
                 usage page 0xFF1C, usage 0x0092); check the device is plugged in and close the original app \
                 if it is holding the device"
            ),
            DeviceError::NoBatteryLink => write!(
                f,
                "no Redragon M725-LIT config collection found: plug in the 2.4 GHz receiver (PID 0x226F) \
                 or the USB cable (PID 0x226E), and close the original app if it is holding the device"
            ),
            DeviceError::Open { path, message } => write!(f, "could not open HID device {path}: {message}"),
        }
    }
}

impl std::error::Error for DeviceError {}

/// Summary of one enumerated Redragon HID device (`list` command).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceSummary {
    pub path: String,
    pub vendor_id: u16,
    pub product_id: u16,
    pub interface_number: i32,
    pub usage_page: u16,
    pub usage: u16,
    pub product: Option<String>,
    pub manufacturer: Option<String>,
    /// True only for the wired configuration collection.
    pub is_wired_config: bool,
    /// True only for the receiver configuration collection (configuration and
    /// battery traffic).
    pub is_receiver_config: bool,
}

fn summary(d: &DeviceInfo) -> DeviceSummary {
    let is_config = d.vendor_id() == VID && d.usage_page() == USAGE_PAGE && d.usage() == USAGE;
    DeviceSummary {
        path: d.path().to_string_lossy().into_owned(),
        vendor_id: d.vendor_id(),
        product_id: d.product_id(),
        interface_number: d.interface_number(),
        usage_page: d.usage_page(),
        usage: d.usage(),
        product: d.product_string().map(str::to_owned),
        manufacturer: d.manufacturer_string().map(str::to_owned),
        is_wired_config: is_config && d.product_id() == PID_WIRED,
        is_receiver_config: is_config && d.product_id() == PID_RECEIVER,
    }
}

/// Enumerate all HID devices from Redragon's vendor ID (read-only; opens
/// nothing). Includes the dongle and non-config interfaces so `list` can show
/// what is attached.
pub fn list_devices() -> Result<Vec<DeviceSummary>, DeviceError> {
    let api = HidApi::new().map_err(|e| DeviceError::HidInit(e.to_string()))?;
    Ok(api.device_list().filter(|d| d.vendor_id() == VID).map(summary).collect())
}

/// Transport backed by a real HID device handle.
pub struct HidTransport {
    device: hidapi::HidDevice,
    path: String,
    started: std::time::Instant,
}

impl HidTransport {
    /// HID path of the opened collection.
    pub fn path(&self) -> &str {
        &self.path
    }

    /// Print raw I/O frames to stderr when `M725_TRACE` is set.
    fn trace(&self, tag: &str, bytes: &[u8]) {
        if std::env::var_os("M725_TRACE").is_some() {
            let hex: String = bytes.iter().map(|b| format!("{b:02X}")).collect();
            eprintln!("{:>8.3} ms {tag} {hex}", self.started.elapsed().as_secs_f64() * 1000.0);
        }
    }
}

impl Transport for HidTransport {
    fn write_report(&mut self, report: &[u8; 64]) -> Result<(), TransportError> {
        self.trace("TX", report);
        // The report already starts with report ID 0x04. Do not trust the
        // returned byte count: hidapi's windows-native backend returns Ok(0)
        // when WriteFile completes synchronously.
        let result = self
            .device
            .write(report)
            .map(|_| ())
            .map_err(|e| TransportError::Io(e.to_string()));
        if let Err(ref e) = result {
            self.trace("TX-ERR", e.to_string().as_bytes());
        }
        result
    }

    fn read_report(&mut self, timeout_ms: i32) -> Result<[u8; 64], TransportError> {
        let mut buf = [0u8; 64];
        let n = self
            .device
            .read_timeout(&mut buf, timeout_ms)
            .map_err(|e| TransportError::Io(e.to_string()))?;
        if n == 0 {
            self.trace("RX-TIMEOUT", &[]);
            return Err(TransportError::Timeout);
        }
        if n != 64 {
            self.trace("RX-SHORT", &buf[..n]);
            return Err(TransportError::Io(format!("short HID input report: {n} of 64 bytes")));
        }
        self.trace("RX", &buf);
        Ok(buf)
    }
}

fn info_candidates(infos: &[&DeviceInfo]) -> Vec<DeviceCandidate> {
    infos
        .iter()
        .map(|d| DeviceCandidate {
            vendor_id: d.vendor_id(),
            product_id: d.product_id(),
            interface_number: d.interface_number(),
            usage_page: d.usage_page(),
            usage: d.usage(),
        })
        .collect()
}

fn open_index(api: &HidApi, infos: &[&DeviceInfo], idx: usize) -> Result<HidTransport, DeviceError> {
    let info = infos[idx];
    let path = info.path().to_string_lossy().into_owned();
    let device = info
        .open_device(api)
        .map_err(|e| DeviceError::Open { path: path.clone(), message: e.to_string() })?;
    Ok(HidTransport { device, path, started: std::time::Instant::now() })
}

/// Choose which config collection index to open for `preference`.
///
/// `Auto` prefers wired when both are present. Explicit `Wired`/`Receiver`
/// never fall back to the other link and return [`DeviceError::NotFound`]
/// when that link is absent.
pub fn select_config_link(
    preference: LinkPreference,
    wired: Option<usize>,
    receiver: Option<usize>,
) -> Result<(usize, LinkKind), DeviceError> {
    match preference {
        LinkPreference::Auto => match (wired, receiver) {
            (Some(i), _) => Ok((i, LinkKind::Wired)),
            (None, Some(i)) => Ok((i, LinkKind::Receiver)),
            (None, None) => Err(DeviceError::NoBatteryLink),
        },
        LinkPreference::Wired => wired
            .map(|i| (i, LinkKind::Wired))
            .ok_or(DeviceError::NotFound { link: "wired", pid: PID_WIRED }),
        LinkPreference::Receiver => receiver
            .map(|i| (i, LinkKind::Receiver))
            .ok_or(DeviceError::NotFound { link: "2.4 GHz receiver", pid: PID_RECEIVER }),
    }
}

/// Open the configuration collection selected by `preference`.
///
/// Read-only until a write recipe is invoked on the returned transport. The
/// returned [`LinkKind`] tells the caller which transfer mode, timeout, and
/// wake handshake the session needs.
pub fn open_config(preference: LinkPreference) -> Result<(HidTransport, LinkKind), DeviceError> {
    let api = HidApi::new().map_err(|e| DeviceError::HidInit(e.to_string()))?;
    let infos: Vec<&DeviceInfo> = api.device_list().collect();
    let candidates = info_candidates(&infos);
    let wired = choose_config_index(&candidates);
    let receiver = choose_receiver_index(&candidates);
    let (idx, kind) = select_config_link(preference, wired, receiver)?;
    Ok((open_index(&api, &infos, idx)?, kind))
}

/// Link preference for configuration and battery commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkPreference {
    /// Wired when its config collection is present, otherwise receiver.
    Auto,
    /// Wired `PID 0x226E` only.
    Wired,
    /// 2.4 GHz receiver `PID 0x226F` only.
    Receiver,
}

/// Open the wired configuration collection only. Kept for wired-only callers;
/// new code should use [`open_config`].
pub fn open_configured() -> Result<HidTransport, DeviceError> {
    open_config(LinkPreference::Wired).map(|(transport, _kind)| transport)
}

/// Open the configuration collection used for a battery read.
///
/// `Auto` prefers the wired collection when both are present, otherwise uses
/// the receiver. The returned [`LinkKind`] tells the caller whether the
/// captured receiver `opAA` handshake must precede the `op1A` poll.
pub fn open_battery(preference: LinkPreference) -> Result<(HidTransport, LinkKind), DeviceError> {
    open_config(preference)
}
