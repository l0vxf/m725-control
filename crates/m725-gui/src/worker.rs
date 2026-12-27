//! Headless device worker for the GUI.
//!
//! The UI thread never touches HID. It sends [`Command`]s over a channel to a
//! worker thread that owns a [`SessionSource`] and receives [`Event`]s back.
//! All decision logic lives in [`run_command`] / [`process_command`], which
//! are generic over the session and therefore unit-testable without hardware.

use std::sync::mpsc::{Receiver, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use m725_cli::{
    classify_keymap_readback, format_diff, verify_settings_readback, KeymapReadbackVerdict, ReadbackVerdict,
};
use m725_device::{
    open_config, retry_while_waking, HidTransport, Link, LinkKind, LinkPreference, SessionError, Snapshot,
    DEFAULT_WAKE_TIMEOUT_SECS, WAKE_RETRY_PAUSE,
};
use m725_protocol::{BatteryReading, KeyMapBlock, SettingsBlock};

/// The subset of the device session the worker needs.
pub trait DeviceSession {
    fn kind(&self) -> LinkKind;
    /// Wake a sleeping 2.4 GHz receiver (`opAA`); wired sessions send nothing.
    fn wake(&mut self) -> Result<(), SessionError>;
    fn read_all(&mut self) -> Result<Snapshot, SessionError>;
    fn write_settings(&mut self, block: &SettingsBlock) -> Result<(), SessionError>;
    fn write_keymap(&mut self, block: &KeyMapBlock) -> Result<(), SessionError>;
    /// Upload the whole macro list (`op15`, PROTOCOL.md 5.5). There is no
    /// macro read-back, so success only means every packet was echoed.
    fn upload_macros(&mut self, payload: &[u8]) -> Result<(), SessionError>;
    fn read_settings(&mut self) -> Result<SettingsBlock, SessionError>;
    fn read_keymap(&mut self) -> Result<KeyMapBlock, SessionError>;
    /// One read-only `op1A` battery poll (receiver: after the `opAA` handshake).
    fn read_battery(&mut self) -> Result<BatteryReading, SessionError>;
}

/// Opens a fresh session for each command. Opening per command means an
/// unplug/replug between operations never leaves a stale HID handle behind.
pub trait SessionSource {
    type Session: DeviceSession;
    fn connect(&mut self) -> Result<Self::Session, String>;
}

/// Real mouse source. Each connect auto-selects the wired config collection
/// when present, otherwise the 2.4 GHz receiver config collection.
pub struct HidSource;

/// Real session over the captured config collection for the selected link.
pub struct HidSession {
    link: Link<HidTransport>,
}

impl DeviceSession for HidSession {
    fn kind(&self) -> LinkKind {
        self.link.kind()
    }

    fn wake(&mut self) -> Result<(), SessionError> {
        if self.link.kind().requires_handshake() {
            self.link.handshake()
        } else {
            Ok(())
        }
    }

    fn read_all(&mut self) -> Result<Snapshot, SessionError> {
        self.link.read_all()
    }

    fn write_settings(&mut self, block: &SettingsBlock) -> Result<(), SessionError> {
        self.link.write_settings(block)
    }

    fn write_keymap(&mut self, block: &KeyMapBlock) -> Result<(), SessionError> {
        self.link.write_keymap(block)
    }

    fn upload_macros(&mut self, payload: &[u8]) -> Result<(), SessionError> {
        self.link.upload_macros(payload)
    }

    fn read_settings(&mut self) -> Result<SettingsBlock, SessionError> {
        self.link.read_settings()
    }

    fn read_keymap(&mut self) -> Result<KeyMapBlock, SessionError> {
        self.link.read_keymap()
    }

    fn read_battery(&mut self) -> Result<BatteryReading, SessionError> {
        let kind = self.link.kind();
        self.link.read_battery_once(kind)
    }
}

impl SessionSource for HidSource {
    type Session = HidSession;

    fn connect(&mut self) -> Result<Self::Session, String> {
        let (transport, kind) = open_config(LinkPreference::Auto).map_err(|e| e.to_string())?;
        Ok(HidSession {
            link: Link::for_link(transport, kind),
        })
    }
}

/// A write the user requested by clicking Apply (or Restore/Load).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApplyRequest {
    /// Settings target, or `None` when settings are unchanged.
    pub settings: Option<SettingsBlock>,
    /// Key-map target, or `None` when the key map should not be written.
    pub keymap: Option<KeyMapBlock>,
    /// The key-map block displayed before this write, used to recognize the
    /// known stale-read-back behaviour.
    pub previous_keymap: KeyMapBlock,
    /// Whole macro-list `op15` payload, uploaded before settings and key map
    /// in the same session. `None` when no macro upload is needed.
    pub macro_upload: Option<Vec<u8>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Refresh,
    Apply(ApplyRequest),
}

/// Result of a successful apply, including honest read-back reporting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApplyReport {
    /// Payload size in bytes when a macro-list upload succeeded this apply.
    /// No read-back exists, so only "packets echoed" is claimed.
    pub macro_uploaded: Option<usize>,
    pub settings_applied: bool,
    pub keymap_applied: bool,
    pub settings_verdict: Option<ReadbackVerdict>,
    pub keymap_verdict: Option<KeymapReadbackVerdict>,
    /// Refreshed device view, with the key map replaced by what was written
    /// when a key-map write occurred (stale `op07` read-back must not undo it).
    /// `None` when the writes succeeded but the final refresh failed.
    pub snapshot: Option<Snapshot>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Busy(String),
    /// Which link the freshly opened session is using (`Wired` or `Receiver`).
    Link(LinkKind),
    /// Battery poll result; `Err` carries the reason the chip shows as unavailable.
    Battery(Result<BatteryReading, String>),
    Refreshed(Result<Snapshot, String>),
    Applied(Result<ApplyReport, String>),
}

/// Run one command and stream every event to `emit` as it happens (so the UI
/// sees the link and wake-retry busy updates before the command finishes).
pub fn run_command<S: SessionSource>(source: &mut S, command: Command, emit: &mut dyn FnMut(Event)) {
    match command {
        Command::Refresh => {
            emit(Event::Busy("Reading from mouse...".into()));
            let mut session = match source.connect() {
                Ok(session) => session,
                Err(message) => {
                    emit(Event::Refreshed(Err(message)));
                    return;
                }
            };
            let kind = session.kind();
            emit(Event::Link(kind));
            let deadline = Instant::now() + Duration::from_secs(DEFAULT_WAKE_TIMEOUT_SECS);
            let mut retries: u32 = 0;
            let result = retry_while_waking(
                kind,
                deadline,
                WAKE_RETRY_PAUSE,
                |err| {
                    retries += 1;
                    if retries == 1 || retries % 10 == 0 {
                        emit(Event::Busy(format!(
                            "Waiting for the wireless mouse to wake ({err}); retrying for up to {DEFAULT_WAKE_TIMEOUT_SECS}s..."
                        )));
                    }
                },
                || session.read_all(),
            );
            let succeeded = result.is_ok();
            emit(Event::Refreshed(result.map_err(|e| e.to_string())));
            if succeeded {
                // One battery attempt per read, after the snapshot is already
                // delivered so a slow failing poll (up to 3 x 5 s on the
                // receiver) never delays the settings view; failure only marks
                // the battery as unavailable.
                emit(Event::Battery(session.read_battery().map_err(|e| e.to_string())));
            }
        }
        Command::Apply(request) => {
            emit(Event::Busy("Applying changes...".into()));
            apply(source, &request, emit);
        }
    }
}

/// Run one command synchronously and return the events it published.
pub fn process_command<S: SessionSource>(source: &mut S, command: Command) -> Vec<Event> {
    let mut events = Vec::new();
    run_command(source, command, &mut |event| events.push(event));
    events
}

fn apply<S: SessionSource>(source: &mut S, request: &ApplyRequest, emit: &mut dyn FnMut(Event)) {
    match apply_inner(source, request, emit) {
        Ok((report, mut session)) => {
            emit(Event::Applied(Ok(report)));
            // Poll after the result is delivered so a slow failing poll never
            // delays the Applied toast or the refreshed snapshot.
            emit(Event::Battery(session.read_battery().map_err(|e| e.to_string())));
        }
        Err(message) => emit(Event::Applied(Err(message))),
    }
}

fn apply_inner<S: SessionSource>(
    source: &mut S,
    request: &ApplyRequest,
    emit: &mut dyn FnMut(Event),
) -> Result<(ApplyReport, S::Session), String> {
    if request.settings.is_none() && request.keymap.is_none() && request.macro_upload.is_none() {
        return Err("no changes to apply".into());
    }
    let mut session = source.connect()?;
    let kind = session.kind();
    emit(Event::Link(kind));
    let deadline = Instant::now() + Duration::from_secs(DEFAULT_WAKE_TIMEOUT_SECS);
    let mut retries: u32 = 0;
    retry_while_waking(
        kind,
        deadline,
        WAKE_RETRY_PAUSE,
        |err| {
            retries += 1;
            if retries == 1 || retries % 10 == 0 {
                emit(Event::Busy(format!(
                    "Waiting for the wireless mouse to wake ({err}); retrying for up to {DEFAULT_WAKE_TIMEOUT_SECS}s..."
                )));
            }
        },
        || session.wake(),
    )
    .map_err(|e| e.to_string())?;

    let mut macro_uploaded = None;
    let mut settings_applied = false;
    let mut keymap_applied = false;
    let mut settings_verdict = None;
    let mut keymap_verdict = None;
    let mut warnings = Vec::new();

    // Order (design 5.5): macro list upload -> settings -> key map. A failed
    // step aborts the rest; nothing after it is written.
    if let Some(payload) = &request.macro_upload {
        session
            .upload_macros(payload)
            .map_err(|e| format!("Macro upload failed: {e}"))?;
        macro_uploaded = Some(payload.len());
    }

    if let Some(target) = &request.settings {
        session
            .write_settings(target)
            .map_err(|e| format!("Settings write failed: {e}"))?;
        settings_applied = true;
        let read_back = session.read_settings().map_err(|e| {
            format!("The settings write was sent, but reading it back failed ({e}). Read from mouse to check the device state.")
        })?;
        let sent = target.write_bytes();
        match verify_settings_readback(&sent, read_back.as_bytes()) {
            ReadbackVerdict::Exact => {
                settings_verdict = Some(ReadbackVerdict::Exact);
            }
            ReadbackVerdict::OnlyWriteTemplateDiffers(diffs) => {
                settings_verdict = Some(ReadbackVerdict::OnlyWriteTemplateDiffers(diffs));
                warnings.push(
                    "Settings read back as written. The four write-template bytes read back as 0x00, as expected."
                        .into(),
                );
            }
            ReadbackVerdict::Mismatch(diffs) => {
                return Err(format!(
                    "Settings read-back verification failed: {} byte(s) differ from what was written:\n{}",
                    diffs.len(),
                    format_diff(&sent, read_back.as_bytes())
                ));
            }
        }
    }

    if let Some(target) = &request.keymap {
        session
            .write_keymap(target)
            .map_err(|e| format!("Button-map write failed: {e}"))?;
        keymap_applied = true;
        let read_back = session.read_keymap().map_err(|e| {
            format!("The button-map write was sent, but reading it back failed ({e}). Read from mouse to check the device state.")
        })?;
        match classify_keymap_readback(
            request.previous_keymap.as_bytes(),
            target.as_bytes(),
            read_back.as_bytes(),
        ) {
            KeymapReadbackVerdict::Exact => {
                keymap_verdict = Some(KeymapReadbackVerdict::Exact);
            }
            KeymapReadbackVerdict::StaleEqualsPrevious => {
                keymap_verdict = Some(KeymapReadbackVerdict::StaleEqualsPrevious);
                warnings.push(
                    "Button map written and echoed by the mouse, but its read-back still shows the previous block \
                     (known firmware quirk). Read-back cannot confirm the new mapping — verify by pressing the button."
                        .into(),
                );
            }
            KeymapReadbackVerdict::Mismatch(diffs) => {
                return Err(format!(
                    "Button-map read-back verification failed: read-back is neither the written block nor the \
                     previous block; {} byte(s) differ from what was written:\n{}",
                    diffs.len(),
                    format_diff(target.as_bytes(), read_back.as_bytes())
                ));
            }
        }
    }

    let snapshot = match session.read_all() {
        Ok(mut snapshot) => {
            if keymap_applied {
                if let Some(target) = &request.keymap {
                    // op07 can keep returning the stale block even right after
                    // the write; show what was actually written this session.
                    snapshot.keymap = target.clone();
                }
            }
            Some(snapshot)
        }
        Err(e) => {
            warnings.push(format!(
                "Changes were written, but refreshing the device view failed ({e}). Click Read from mouse to reload."
            ));
            None
        }
    };

    Ok((
        ApplyReport {
            macro_uploaded,
            settings_applied,
            keymap_applied,
            settings_verdict,
            keymap_verdict,
            snapshot,
            warnings,
        },
        session,
    ))
}

/// View to adopt after a successful apply: the refreshed snapshot when
/// available, otherwise the previous snapshot with the acknowledged targets
/// applied. Pure so the fallback is testable.
pub fn snapshot_after_apply(old: &Snapshot, request: &ApplyRequest, report: &ApplyReport) -> Snapshot {
    if let Some(snapshot) = &report.snapshot {
        return snapshot.clone();
    }
    let mut out = old.clone();
    if report.settings_applied {
        if let Some(settings) = &request.settings {
            out.settings = settings.clone();
        }
    }
    if report.keymap_applied {
        if let Some(keymap) = &request.keymap {
            out.keymap = keymap.clone();
        }
    }
    out
}

/// Spawn the worker thread. It exits when the command channel is dropped.
pub fn spawn_worker<S: SessionSource + Send + 'static>(
    mut source: S,
    commands: Receiver<Command>,
    events: Sender<Event>,
) -> JoinHandle<()> {
    std::thread::spawn(move || {
        for command in commands {
            let mut disconnected = false;
            run_command(&mut source, command, &mut |event| {
                if events.send(event).is_err() {
                    disconnected = true;
                }
            });
            if disconnected {
                return;
            }
        }
    })
}
