//! Device layer for the Redragon M725-LIT (wired and 2.4 GHz receiver).
//!
//! - [`session`] is OS-independent: a [`Transport`] trait plus [`Link`], which
//!   runs the captured transaction recipes for the selected [`LinkKind`] with
//!   reply validation and retries.
//! - [`hid`] is the only OS/HID-specific module: it talks to `hidapi`.

pub mod hid;
pub mod session;

pub use hid::{
    list_devices, open_battery, open_config, open_configured, DeviceError, DeviceSummary, HidTransport,
    LinkPreference,
};
pub use session::{
    is_wake_retryable, retry_while_waking, Link, LinkKind, SessionError, Snapshot, Transport, TransportError,
    DEFAULT_MAX_ATTEMPTS, DEFAULT_TIMEOUT_MS, DEFAULT_WAKE_TIMEOUT_SECS, RECEIVER_TIMEOUT_MS, WAKE_RETRY_PAUSE,
};
