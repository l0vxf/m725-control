//! Developer-only in-memory device source (`M725_GUI_DEMO=1`).
//!
//! Used for screenshots, visual checks, and trying the edit/apply flow
//! without touching real hardware. It reproduces the captured baseline and
//! the real mouse's stale key-map read-back (`op07` keeps returning the old
//! block after an `op09` write).

use std::sync::{Arc, Mutex};

use m725_cli::Backup;
use m725_device::{LinkKind, SessionError, Snapshot};
use m725_protocol::{BatteryReading, KeyMapBlock, PowerState, SettingsBlock};

use crate::worker::{DeviceSession, SessionSource};

const BASELINE_TEXT: &str = include_str!("../tests/fixtures/live-backup-2026-12-25.txt");

struct DemoState {
    snapshot: Snapshot,
    /// Mimic the real firmware: `op09` writes take effect but `op07` keeps
    /// returning the previous key-map block.
    stale_keymap_readback: bool,
    fail_connect: Option<String>,
    writes: Vec<&'static str>,
    /// Size of the last simulated `0x15` payload, for demo tests.
    last_macro_payload: Option<usize>,
}

/// In-memory wired mouse that persists writes across "reconnects".
pub struct DemoSource {
    state: Arc<Mutex<DemoState>>,
}

impl DemoSource {
    pub fn new() -> Self {
        let backup = Backup::from_text(BASELINE_TEXT).expect("embedded baseline backup must parse");
        Self {
            state: Arc::new(Mutex::new(DemoState {
                snapshot: Snapshot {
                    settings: backup.settings,
                    keymap: backup.keymap,
                    descriptor: backup.descriptor,
                },
                stale_keymap_readback: true,
                fail_connect: None,
                writes: Vec::new(),
            last_macro_payload: None,
            })),
        }
    }

    /// A source that fails to connect, for exercising the disconnected state.
    pub fn missing() -> Self {
        let source = Self::new();
        source.state.lock().unwrap().fail_connect = Some(
            "no Redragon M725-LIT config collection found: plug in the 2.4 GHz receiver \
             (PID 0x226F) or the USB cable (PID 0x226E), and close the original Redragon \
             app if it is holding the device"
                .into(),
        );
        source
    }
}

impl Default for DemoSource {
    fn default() -> Self {
        Self::new()
    }
}

pub struct DemoSession {
    state: Arc<Mutex<DemoState>>,
}

impl DeviceSession for DemoSession {
    fn kind(&self) -> LinkKind {
        LinkKind::Wired
    }

    fn wake(&mut self) -> Result<(), SessionError> {
        Ok(())
    }

    fn read_all(&mut self) -> Result<Snapshot, SessionError> {
        Ok(self.state.lock().unwrap().snapshot.clone())
    }

    fn write_settings(&mut self, block: &SettingsBlock) -> Result<(), SessionError> {
        let mut state = self.state.lock().unwrap();
        state.writes.push("write_settings");
        state.snapshot.settings = block.clone();
        Ok(())
    }

    fn write_keymap(&mut self, _block: &KeyMapBlock) -> Result<(), SessionError> {
        let mut state = self.state.lock().unwrap();
        state.writes.push("write_keymap");
        if !state.stale_keymap_readback {
            state.snapshot.keymap = _block.clone();
        }
        Ok(())
    }

    fn upload_macros(&mut self, payload: &[u8]) -> Result<(), SessionError> {
        let mut state = self.state.lock().unwrap();
        state.writes.push("upload_macros");
        state.last_macro_payload = Some(payload.len());
        Ok(())
    }

    fn read_settings(&mut self) -> Result<SettingsBlock, SessionError> {
        Ok(self.state.lock().unwrap().snapshot.settings.clone())
    }

    fn read_keymap(&mut self) -> Result<KeyMapBlock, SessionError> {
        Ok(self.state.lock().unwrap().snapshot.keymap.clone())
    }

    fn read_battery(&mut self) -> Result<BatteryReading, SessionError> {
        // Captured baseline `op1A` value: 0x61 -> 97%, not charging.
        Ok(BatteryReading {
            percent: 97,
            power: PowerState::NotCharging,
        })
    }
}

impl SessionSource for DemoSource {
    type Session = DemoSession;

    fn connect(&mut self) -> Result<Self::Session, String> {
        let state = self.state.lock().unwrap();
        if let Some(message) = &state.fail_connect {
            return Err(message.clone());
        }
        Ok(DemoSession {
            state: Arc::clone(&self.state),
        })
    }
}
