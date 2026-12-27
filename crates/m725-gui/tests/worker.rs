//! TDD tests for the headless device worker, using a fake SessionSource.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use m725_cli::{Backup, KeymapReadbackVerdict, ReadbackVerdict};
use m725_device::{LinkKind, SessionError, Snapshot};
use m725_gui::worker::{
    process_command, snapshot_after_apply, spawn_worker, ApplyReport, ApplyRequest, Command, DeviceSession,
    Event, SessionSource,
};
use m725_protocol::{BatteryReading, KeyMapBlock, PollingRate, PowerState, SettingsBlock};

fn baseline_snapshot() -> Snapshot {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/live-backup-2026-12-25.txt");
    let text = std::fs::read_to_string(path).expect("baseline backup must exist");
    let backup = Backup::from_text(&text).expect("baseline backup must parse");
    Snapshot {
        settings: backup.settings,
        keymap: backup.keymap,
        descriptor: backup.descriptor,
    }
}

fn settings_with_polling(rate: PollingRate) -> SettingsBlock {
    let mut settings = baseline_snapshot().settings;
    settings.set_polling(rate);
    settings
}

fn keymap_with_record3(code: u32) -> KeyMapBlock {
    let mut keymap = baseline_snapshot().keymap;
    keymap.set_code(3, code).unwrap();
    keymap
}

struct FakeState {
    snapshot: Snapshot,
    link: LinkKind,
    stale_keymap_readback: bool,
    keymap_readback_override: Option<KeyMapBlock>,
    corrupt_settings_readback: bool,
    fail_connect: Option<String>,
    fail_read_all_after_write: bool,
    fail_macro_upload: Option<SessionError>,
    macro_uploads: Vec<Vec<u8>>,
    read_all_failures: VecDeque<SessionError>,
    wake_results: VecDeque<Result<(), SessionError>>,
    battery: BatteryReading,
    battery_failure: Option<SessionError>,
    battery_calls: usize,
    read_all_calls: usize,
    wake_calls: usize,
    writes: Vec<&'static str>,
}

impl FakeState {
    fn new(snapshot: Snapshot) -> Self {
        Self {
            snapshot,
            link: LinkKind::Wired,
            stale_keymap_readback: false,
            keymap_readback_override: None,
            corrupt_settings_readback: false,
            fail_connect: None,
            fail_read_all_after_write: false,
            fail_macro_upload: None,
            macro_uploads: Vec::new(),
            read_all_failures: VecDeque::new(),
            wake_results: VecDeque::new(),
            battery: BatteryReading {
                percent: 98,
                power: PowerState::NotCharging,
            },
            battery_failure: None,
            battery_calls: 0,
            read_all_calls: 0,
            wake_calls: 0,
            writes: Vec::new(),
        }
    }

    fn writes(&self) -> &[&'static str] {
        &self.writes
    }
}

struct FakeSession {
    state: Arc<Mutex<FakeState>>,
}

impl DeviceSession for FakeSession {
    fn kind(&self) -> LinkKind {
        self.state.lock().unwrap().link
    }

    fn wake(&mut self) -> Result<(), SessionError> {
        let mut state = self.state.lock().unwrap();
        state.wake_calls += 1;
        state.wake_results.pop_front().unwrap_or(Ok(()))
    }

    fn read_all(&mut self) -> Result<Snapshot, SessionError> {
        let mut state = self.state.lock().unwrap();
        state.read_all_calls += 1;
        if state.fail_read_all_after_write && !state.writes.is_empty() {
            return Err(SessionError::TransportIo(
                "device disconnected during refresh".into(),
            ));
        }
        if let Some(err) = state.read_all_failures.pop_front() {
            return Err(err);
        }
        Ok(state.snapshot.clone())
    }

    fn write_settings(&mut self, block: &SettingsBlock) -> Result<(), SessionError> {
        let mut state = self.state.lock().unwrap();
        state.writes.push("write_settings");
        state.snapshot.settings = block.clone();
        if state.corrupt_settings_readback {
            let mut bytes = *block.as_bytes();
            bytes[12] ^= 0x01;
            state.snapshot.settings = SettingsBlock::from_bytes(bytes);
        }
        Ok(())
    }

    fn write_keymap(&mut self, block: &KeyMapBlock) -> Result<(), SessionError> {
        let mut state = self.state.lock().unwrap();
        state.writes.push("write_keymap");
        if !state.stale_keymap_readback {
            state.snapshot.keymap = block.clone();
        }
        Ok(())
    }

    fn upload_macros(&mut self, payload: &[u8]) -> Result<(), SessionError> {
        let mut state = self.state.lock().unwrap();
        state.writes.push("upload_macros");
        if let Some(err) = state.fail_macro_upload.clone() {
            return Err(err);
        }
        state.macro_uploads.push(payload.to_vec());
        Ok(())
    }

    fn read_settings(&mut self) -> Result<SettingsBlock, SessionError> {
        Ok(self.state.lock().unwrap().snapshot.settings.clone())
    }

    fn read_keymap(&mut self) -> Result<KeyMapBlock, SessionError> {
        let state = self.state.lock().unwrap();
        if let Some(block) = &state.keymap_readback_override {
            return Ok(block.clone());
        }
        Ok(state.snapshot.keymap.clone())
    }

    fn read_battery(&mut self) -> Result<BatteryReading, SessionError> {
        let mut state = self.state.lock().unwrap();
        state.battery_calls += 1;
        if let Some(err) = state.battery_failure.clone() {
            return Err(err);
        }
        Ok(state.battery)
    }
}

struct FakeSource {
    state: Arc<Mutex<FakeState>>,
}

impl FakeSource {
    fn new(state: FakeState) -> Self {
        Self {
            state: Arc::new(Mutex::new(state)),
        }
    }

    fn state(&self) -> Arc<Mutex<FakeState>> {
        Arc::clone(&self.state)
    }
}

impl SessionSource for FakeSource {
    type Session = FakeSession;

    fn connect(&mut self) -> Result<Self::Session, String> {
        let state = self.state.lock().unwrap();
        if let Some(message) = &state.fail_connect {
            return Err(message.clone());
        }
        Ok(FakeSession {
            state: Arc::clone(&self.state),
        })
    }
}

fn applied(report: Result<ApplyReport, String>) -> ApplyReport {
    report.expect("apply should succeed")
}

fn wake_busy_text(event: &Event) -> Option<String> {
    match event {
        Event::Busy(text) if text.to_lowercase().contains("wireless mouse to wake") => Some(text.clone()),
        _ => None,
    }
}

#[test]
fn refresh_reads_snapshot_and_emits_busy_then_result() {
    let baseline = baseline_snapshot();
    let mut source = FakeSource::new(FakeState::new(baseline.clone()));

    let events = process_command(&mut source, Command::Refresh);
    assert_eq!(
        events,
        vec![
            Event::Busy("Reading from mouse...".into()),
            Event::Link(LinkKind::Wired),
            Event::Refreshed(Ok(baseline)),
            Event::Battery(Ok(BatteryReading {
                percent: 98,
                power: PowerState::NotCharging,
            }))
        ]
    );
    assert!(source.state().lock().unwrap().writes().is_empty());
    assert_eq!(source.state().lock().unwrap().battery_calls, 1);
}

#[test]
fn refresh_reports_connection_errors() {
    let mut state = FakeState::new(baseline_snapshot());
    state.fail_connect = Some("no wired Redragon M725-LIT config collection found".into());
    let mut source = FakeSource::new(state);

    let events = process_command(&mut source, Command::Refresh);
    assert_eq!(events.len(), 2, "{events:?}");
    assert_eq!(events[0], Event::Busy("Reading from mouse...".into()));
    match &events[1] {
        Event::Refreshed(Err(message)) => assert!(message.contains("no wired Redragon")),
        other => panic!("expected Refreshed(Err), got {other:?}"),
    }
    assert!(!events.iter().any(|e| matches!(e, Event::Link(_))), "{events:?}");
}

#[test]
fn refresh_reports_receiver_link() {
    let baseline = baseline_snapshot();
    let mut state = FakeState::new(baseline.clone());
    state.link = LinkKind::Receiver;
    let mut source = FakeSource::new(state);

    let events = process_command(&mut source, Command::Refresh);
    assert_eq!(
        events,
        vec![
            Event::Busy("Reading from mouse...".into()),
            Event::Link(LinkKind::Receiver),
            Event::Refreshed(Ok(baseline)),
            Event::Battery(Ok(BatteryReading {
                percent: 98,
                power: PowerState::NotCharging,
            }))
        ]
    );
    assert_eq!(source.state().lock().unwrap().battery_calls, 1);
}

#[test]
fn refresh_retries_sleeping_receiver_and_emits_wake_busy() {
    let baseline = baseline_snapshot();
    let mut state = FakeState::new(baseline.clone());
    state.link = LinkKind::Receiver;
    state
        .read_all_failures
        .push_back(SessionError::HandshakeRejected { reply: 0 });
    let mut source = FakeSource::new(state);

    let events = process_command(&mut source, Command::Refresh);
    assert_eq!(events[0], Event::Busy("Reading from mouse...".into()));
    assert_eq!(events[1], Event::Link(LinkKind::Receiver));
    let wake_index = events
        .iter()
        .position(|e| wake_busy_text(e).is_some())
        .unwrap_or_else(|| panic!("expected wake Busy event, got {events:?}"));
    assert!(wake_index > 1, "{events:?}");
    assert!(
        events
            .iter()
            .any(|event| matches!(event, Event::Refreshed(Ok(snapshot)) if *snapshot == baseline)),
        "{events:?}"
    );
    assert!(matches!(events.last(), Some(Event::Battery(Ok(_)))), "{events:?}");
    assert!(wake_index + 1 < events.len(), "{events:?}");
    let state = source.state();
    let state = state.lock().unwrap();
    assert_eq!(state.read_all_calls, 2);
    assert_eq!(state.battery_calls, 1);
    assert_eq!(state.writes, Vec::<&'static str>::new());
}

#[test]
fn refresh_emits_battery_even_when_the_battery_poll_fails() {
    let baseline = baseline_snapshot();
    let mut state = FakeState::new(baseline.clone());
    state.battery_failure = Some(SessionError::Timeout);
    let mut source = FakeSource::new(state);

    let events = process_command(&mut source, Command::Refresh);
    assert_eq!(events.len(), 4, "{events:?}");
    assert_eq!(events[0], Event::Busy("Reading from mouse...".into()));
    assert_eq!(events[1], Event::Link(LinkKind::Wired));
    assert_eq!(events[2], Event::Refreshed(Ok(baseline)));
    match &events[3] {
        Event::Battery(Err(message)) => assert!(message.contains("timed out"), "{message}"),
        other => panic!("expected Battery(Err), got {other:?}"),
    }
    let state = source.state();
    let state = state.lock().unwrap();
    assert_eq!(state.battery_calls, 1);
    assert!(state.writes().is_empty());
}

#[test]
fn battery_failure_after_a_successful_read_replaces_the_reading_with_an_error() {
    let baseline = baseline_snapshot();
    let mut source = FakeSource::new(FakeState::new(baseline.clone()));

    let first = process_command(&mut source, Command::Refresh);
    assert!(
        matches!(first.get(3), Some(Event::Battery(Ok(reading))) if reading.percent == 98),
        "{first:?}"
    );

    let charging = BatteryReading {
        percent: 41,
        power: PowerState::Charging,
    };
    source.state().lock().unwrap().battery = charging;
    let second = process_command(&mut source, Command::Refresh);
    assert_eq!(second.get(3), Some(&Event::Battery(Ok(charging))), "{second:?}");

    source.state().lock().unwrap().battery_failure = Some(SessionError::Timeout);
    let third = process_command(&mut source, Command::Refresh);
    assert!(matches!(third.get(3), Some(Event::Battery(Err(_)))), "{third:?}");
    assert_eq!(third.get(2), Some(&Event::Refreshed(Ok(baseline))));
}

#[test]
fn refresh_over_receiver_emits_battery_after_the_wake_retry() {
    let baseline = baseline_snapshot();
    let mut state = FakeState::new(baseline);
    state.link = LinkKind::Receiver;
    state
        .read_all_failures
        .push_back(SessionError::HandshakeRejected { reply: 0 });
    state.battery = BatteryReading {
        percent: 0,
        power: PowerState::FullyCharged,
    };
    let mut source = FakeSource::new(state);

    let events = process_command(&mut source, Command::Refresh);
    let battery_events: Vec<&Event> = events
        .iter()
        .filter(|event| matches!(event, Event::Battery(_)))
        .collect();
    assert_eq!(battery_events.len(), 1, "{events:?}");
    assert_eq!(
        battery_events[0],
        &Event::Battery(Ok(BatteryReading {
            percent: 0,
            power: PowerState::FullyCharged,
        }))
    );
    let refreshed_index = events
        .iter()
        .position(|event| matches!(event, Event::Refreshed(Ok(_))))
        .unwrap_or_else(|| panic!("expected Refreshed(Ok), got {events:?}"));
    let battery_index = events
        .iter()
        .position(|event| matches!(event, Event::Battery(_)))
        .unwrap();
    assert_eq!(refreshed_index + 1, battery_index, "{events:?}");
    assert_eq!(battery_index, events.len() - 1, "{events:?}");
    let state = source.state();
    let state = state.lock().unwrap();
    assert_eq!(state.battery_calls, 1);
    assert!(state.writes().is_empty());
}

#[test]
fn wired_refresh_does_not_retry_wake_errors() {
    let mut state = FakeState::new(baseline_snapshot());
    state.link = LinkKind::Wired;
    state
        .read_all_failures
        .push_back(SessionError::HandshakeRejected { reply: 0 });
    let mut source = FakeSource::new(state);

    let events = process_command(&mut source, Command::Refresh);
    assert_eq!(events.len(), 3, "{events:?}");
    assert_eq!(events[0], Event::Busy("Reading from mouse...".into()));
    assert_eq!(events[1], Event::Link(LinkKind::Wired));
    match &events[2] {
        Event::Refreshed(Err(message)) => assert!(message.contains("wake handshake"), "{message}"),
        other => panic!("expected Refreshed(Err), got {other:?}"),
    }
    assert!(events.iter().all(|e| wake_busy_text(e).is_none()), "{events:?}");
    assert_eq!(source.state().lock().unwrap().read_all_calls, 1);
}

#[test]
fn refresh_after_link_change_reports_new_link() {
    let baseline = baseline_snapshot();
    let mut source = FakeSource::new(FakeState::new(baseline));
    let events = process_command(&mut source, Command::Refresh);
    assert_eq!(events[1], Event::Link(LinkKind::Wired));

    source.state().lock().unwrap().link = LinkKind::Receiver;
    let events = process_command(&mut source, Command::Refresh);
    assert_eq!(events[1], Event::Link(LinkKind::Receiver));
}

#[test]
fn apply_writes_settings_and_keymap_and_reports_exact_readback() {
    let baseline = baseline_snapshot();
    let mut source = FakeSource::new(FakeState::new(baseline.clone()));
    let request = ApplyRequest {
        settings: Some(settings_with_polling(PollingRate::Hz1000)),
        keymap: Some(keymap_with_record3(0x130300)),
        previous_keymap: baseline.keymap.clone(),
        macro_upload: None,
    };

    let events = process_command(&mut source, Command::Apply(request.clone()));
    assert_eq!(events.len(), 4, "{events:?}");
    assert_eq!(events[0], Event::Busy("Applying changes...".into()));
    assert_eq!(events[1], Event::Link(LinkKind::Wired));
    let report = match &events[2] {
        Event::Applied(Ok(report)) => report.clone(),
        other => panic!("expected Applied(Ok), got {other:?}"),
    };
    assert_eq!(
        events[3],
        Event::Battery(Ok(BatteryReading {
            percent: 98,
            power: PowerState::NotCharging,
        }))
    );

    assert!(report.settings_applied);
    assert!(report.keymap_applied);
    assert_eq!(report.settings_verdict, Some(ReadbackVerdict::Exact));
    assert_eq!(report.keymap_verdict, Some(KeymapReadbackVerdict::Exact));
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    let snapshot = report.snapshot.expect("refresh after apply succeeded");
    assert_eq!(snapshot.settings.polling(), Some(PollingRate::Hz1000));
    assert_eq!(snapshot.keymap.code(3).unwrap(), 0x130300);
    assert_eq!(snapshot.descriptor, baseline.descriptor);

    let state = source.state();
    let state = state.lock().unwrap();
    assert_eq!(state.writes(), &["write_settings", "write_keymap"]);
    assert_eq!(state.battery_calls, 1);
}

#[test]
fn apply_over_receiver_wakes_reports_link_and_applies_both_blocks() {
    let baseline = baseline_snapshot();
    let mut state = FakeState::new(baseline.clone());
    state.link = LinkKind::Receiver;
    let mut source = FakeSource::new(state);
    let request = ApplyRequest {
        settings: Some(settings_with_polling(PollingRate::Hz1000)),
        keymap: Some(keymap_with_record3(0x130300)),
        previous_keymap: baseline.keymap.clone(),
        macro_upload: None,
    };

    let events = process_command(&mut source, Command::Apply(request));
    assert_eq!(events.len(), 4, "{events:?}");
    assert_eq!(events[0], Event::Busy("Applying changes...".into()));
    assert_eq!(events[1], Event::Link(LinkKind::Receiver));
    let report = match &events[2] {
        Event::Applied(Ok(report)) => report.clone(),
        other => panic!("expected Applied(Ok), got {other:?}"),
    };
    assert_eq!(
        events[3],
        Event::Battery(Ok(BatteryReading {
            percent: 98,
            power: PowerState::NotCharging,
        }))
    );
    assert!(report.settings_applied);
    assert!(report.keymap_applied);
    assert_eq!(report.settings_verdict, Some(ReadbackVerdict::Exact));
    assert_eq!(report.keymap_verdict, Some(KeymapReadbackVerdict::Exact));
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    let snapshot = report.snapshot.expect("refresh after apply succeeded");
    assert_eq!(snapshot.settings.polling(), Some(PollingRate::Hz1000));
    assert_eq!(snapshot.keymap.code(3).unwrap(), 0x130300);

    let state = source.state();
    let state = state.lock().unwrap();
    assert_eq!(state.writes(), &["write_settings", "write_keymap"]);
    assert_eq!(state.battery_calls, 1);
    assert_eq!(state.wake_calls, 1);
}

#[test]
fn apply_reports_battery_failure_but_still_applies() {
    let baseline = baseline_snapshot();
    let mut state = FakeState::new(baseline.clone());
    state.battery_failure = Some(SessionError::Timeout);
    let mut source = FakeSource::new(state);
    let request = ApplyRequest {
        settings: Some(settings_with_polling(PollingRate::Hz1000)),
        keymap: None,
        previous_keymap: baseline.keymap.clone(),
        macro_upload: None,
    };

    let events = process_command(&mut source, Command::Apply(request));
    match events.get(2) {
        Some(Event::Applied(Ok(report))) => {
            assert!(report.settings_applied);
            assert_eq!(report.settings_verdict, Some(ReadbackVerdict::Exact));
        }
        other => panic!("expected Applied(Ok), got {other:?}"),
    }
    assert!(
        matches!(events.get(3), Some(Event::Battery(Err(message))) if message.contains("timed out")),
        "{events:?}"
    );
    assert_eq!(events.len(), 4, "{events:?}");
    let state = source.state();
    let state = state.lock().unwrap();
    assert_eq!(state.battery_calls, 1);
    assert_eq!(state.writes(), &["write_settings"]);
}

#[test]
fn apply_retries_sleeping_receiver_wake_then_writes() {
    let baseline = baseline_snapshot();
    let mut state = FakeState::new(baseline.clone());
    state.link = LinkKind::Receiver;
    state
        .wake_results
        .push_back(Err(SessionError::HandshakeRejected { reply: 0 }));
    state.wake_results.push_back(Ok(()));
    let mut source = FakeSource::new(state);
    let request = ApplyRequest {
        settings: Some(settings_with_polling(PollingRate::Hz1000)),
        keymap: None,
        previous_keymap: baseline.keymap.clone(),
        macro_upload: None,
    };

    let events = process_command(&mut source, Command::Apply(request));
    assert_eq!(events[0], Event::Busy("Applying changes...".into()));
    assert_eq!(events[1], Event::Link(LinkKind::Receiver));
    let wake_index = events
        .iter()
        .position(|e| wake_busy_text(e).is_some())
        .unwrap_or_else(|| panic!("expected wake Busy event, got {events:?}"));
    assert!(wake_index > 1, "{events:?}");
    let report = match events
        .iter()
        .find(|event| matches!(event, Event::Applied(_)))
        .unwrap_or_else(|| panic!("expected Applied, got {events:?}"))
    {
        Event::Applied(Ok(report)) => report.clone(),
        other => panic!("expected Applied(Ok), got {other:?}"),
    };
    assert!(report.settings_applied);
    assert!(!report.keymap_applied);
    assert_eq!(report.settings_verdict, Some(ReadbackVerdict::Exact));
    assert_eq!(report.snapshot.unwrap().settings.polling(), Some(PollingRate::Hz1000));
    assert!(matches!(events.last(), Some(Event::Battery(Ok(_)))), "{events:?}");

    let state = source.state();
    let state = state.lock().unwrap();
    assert_eq!(state.wake_calls, 2);
    assert_eq!(state.writes(), &["write_settings"]);
}

#[test]
fn apply_on_receiver_with_stale_keymap_readback_warns() {
    let baseline = baseline_snapshot();
    let mut state = FakeState::new(baseline.clone());
    state.link = LinkKind::Receiver;
    state.stale_keymap_readback = true;
    let mut source = FakeSource::new(state);
    let request = ApplyRequest {
        settings: None,
        keymap: Some(keymap_with_record3(0x130300)),
        previous_keymap: baseline.keymap.clone(),
        macro_upload: None,
    };

    let events = process_command(&mut source, Command::Apply(request));
    assert_eq!(events[0], Event::Busy("Applying changes...".into()));
    assert_eq!(events[1], Event::Link(LinkKind::Receiver));
    let report = match events
        .iter()
        .find(|event| matches!(event, Event::Applied(_)))
        .unwrap_or_else(|| panic!("expected Applied, got {events:?}"))
    {
        Event::Applied(Ok(report)) => report.clone(),
        other => panic!("expected Applied(Ok), got {other:?}"),
    };
    assert!(!report.settings_applied);
    assert!(report.keymap_applied);
    assert_eq!(report.settings_verdict, None);
    assert_eq!(report.keymap_verdict, Some(KeymapReadbackVerdict::StaleEqualsPrevious));
    assert!(
        report.warnings.iter().any(|w| w.to_lowercase().contains("read-back")),
        "{:?}",
        report.warnings
    );
    let snapshot = report.snapshot.expect("refresh after apply succeeded");
    assert_eq!(snapshot.keymap.code(3).unwrap(), 0x130300);
    assert_eq!(source.state().lock().unwrap().writes(), &["write_keymap"]);
}

#[test]
fn apply_handles_stale_keymap_readback_as_acknowledged_write() {
    let baseline = baseline_snapshot();
    let mut state = FakeState::new(baseline.clone());
    state.stale_keymap_readback = true;
    let mut source = FakeSource::new(state);
    let request = ApplyRequest {
        settings: None,
        keymap: Some(keymap_with_record3(0x130300)),
        previous_keymap: baseline.keymap.clone(),
        macro_upload: None,
    };

    let events = process_command(&mut source, Command::Apply(request));
    let report = applied(
        events
            .iter()
            .find_map(|event| match event {
                Event::Applied(result) => Some(result.clone()),
                _ => None,
            })
            .unwrap_or_else(|| panic!("expected Applied, got {events:?}")),
    );

    assert!(!report.settings_applied);
    assert!(report.keymap_applied);
    assert_eq!(report.settings_verdict, None);
    assert_eq!(report.keymap_verdict, Some(KeymapReadbackVerdict::StaleEqualsPrevious));
    assert!(
        report.warnings.iter().any(|w| w.to_lowercase().contains("read-back")),
        "{:?}",
        report.warnings
    );
    // The report shows what was written even though op07 kept returning old bytes.
    let snapshot = report.snapshot.expect("refresh after apply succeeded");
    assert_eq!(snapshot.keymap.code(3).unwrap(), 0x130300);
    assert_eq!(source.state().lock().unwrap().writes(), &["write_keymap"]);
}

#[test]
fn apply_reports_settings_readback_mismatch_and_skips_keymap() {
    let baseline = baseline_snapshot();
    let mut state = FakeState::new(baseline.clone());
    state.corrupt_settings_readback = true;
    let mut source = FakeSource::new(state);
    let request = ApplyRequest {
        settings: Some(settings_with_polling(PollingRate::Hz1000)),
        keymap: Some(keymap_with_record3(0x130300)),
        previous_keymap: baseline.keymap.clone(),
        macro_upload: None,
    };

    let events = process_command(&mut source, Command::Apply(request));
    match events.last().unwrap() {
        Event::Applied(Err(message)) => {
            assert!(message.contains("Settings read-back verification failed"), "{message}");
        }
        other => panic!("expected Applied(Err), got {other:?}"),
    }
    // A failed settings write aborts before the key map is touched.
    assert_eq!(source.state().lock().unwrap().writes(), &["write_settings"]);
}

#[test]
fn apply_reports_unexpected_keymap_readback_mismatch() {
    let baseline = baseline_snapshot();
    let mut state = FakeState::new(baseline.clone());
    state.keymap_readback_override = Some(keymap_with_record3(0x100200)); // neither old nor new
    let mut source = FakeSource::new(state);
    let request = ApplyRequest {
        settings: None,
        keymap: Some(keymap_with_record3(0x130300)),
        previous_keymap: baseline.keymap.clone(),
        macro_upload: None,
    };

    let events = process_command(&mut source, Command::Apply(request));
    match events.last().unwrap() {
        Event::Applied(Err(message)) => {
            assert!(message.contains("Button-map read-back verification failed"), "{message}");
        }
        other => panic!("expected Applied(Err), got {other:?}"),
    }
    assert_eq!(source.state().lock().unwrap().writes(), &["write_keymap"]);
}

#[test]
fn apply_with_nothing_to_do_is_an_error() {
    let baseline = baseline_snapshot();
    let mut source = FakeSource::new(FakeState::new(baseline.clone()));
    let request = ApplyRequest {
        settings: None,
        keymap: None,
        previous_keymap: baseline.keymap,
        macro_upload: None,
    };
    let events = process_command(&mut source, Command::Apply(request));
    match events.last().unwrap() {
        Event::Applied(Err(message)) => assert!(message.to_lowercase().contains("no changes")),
        other => panic!("expected Applied(Err), got {other:?}"),
    }
    assert!(source.state().lock().unwrap().writes().is_empty());
}

#[test]
fn apply_survives_final_refresh_failure_and_fallback_snapshot_uses_targets() {
    let baseline = baseline_snapshot();
    let mut state = FakeState::new(baseline.clone());
    state.fail_read_all_after_write = true;
    let mut source = FakeSource::new(state);
    let request = ApplyRequest {
        settings: Some(settings_with_polling(PollingRate::Hz1000)),
        keymap: Some(keymap_with_record3(0x130300)),
        previous_keymap: baseline.keymap.clone(),
        macro_upload: None,
    };

    let events = process_command(&mut source, Command::Apply(request.clone()));
    let report = applied(
        events
            .iter()
            .find_map(|event| match event {
                Event::Applied(result) => Some(result.clone()),
                _ => None,
            })
            .unwrap_or_else(|| panic!("expected Applied, got {events:?}")),
    );
    assert!(report.settings_applied);
    assert!(report.keymap_applied);
    assert!(report.snapshot.is_none());
    assert!(
        report.warnings.iter().any(|w| w.contains("refreshing")),
        "{:?}",
        report.warnings
    );

    let fallback = snapshot_after_apply(&baseline, &request, &report);
    assert_eq!(fallback.settings.polling(), Some(PollingRate::Hz1000));
    assert_eq!(fallback.keymap.code(3).unwrap(), 0x130300);
    assert_eq!(fallback.descriptor, baseline.descriptor);

    // If a report already carries a refreshed snapshot, that one wins.
    let refreshed = baseline.clone();
    let mut with_snapshot = report.clone();
    with_snapshot.snapshot = Some(refreshed.clone());
    assert_eq!(snapshot_after_apply(&baseline, &request, &with_snapshot), refreshed);
}

#[test]
fn spawn_worker_processes_commands_over_channels() {
    let baseline = baseline_snapshot();
    let source = FakeSource::new(FakeState::new(baseline.clone()));
    let (cmd_tx, cmd_rx) = std::sync::mpsc::channel();
    let (evt_tx, evt_rx) = std::sync::mpsc::channel();

    let handle = spawn_worker(source, cmd_rx, evt_tx);
    cmd_tx.send(Command::Refresh).unwrap();
    assert!(matches!(evt_rx.recv().unwrap(), Event::Busy(_)));
    assert_eq!(evt_rx.recv().unwrap(), Event::Link(LinkKind::Wired));
    match evt_rx.recv().unwrap() {
        Event::Refreshed(Ok(snapshot)) => assert_eq!(snapshot, baseline),
        other => panic!("expected Refreshed(Ok), got {other:?}"),
    }
    match evt_rx.recv().unwrap() {
        Event::Battery(Ok(reading)) => assert_eq!(reading.percent, 98),
        other => panic!("expected Battery(Ok), got {other:?}"),
    }
    drop(cmd_tx);
    handle.join().unwrap();
}

#[test]
fn apply_uploads_macros_before_settings_and_keymap() {
    let baseline = baseline_snapshot();
    let mut source = FakeSource::new(FakeState::new(baseline.clone()));
    let payload = vec![0x15u8; 30];
    let request = ApplyRequest {
        settings: Some(settings_with_polling(PollingRate::Hz1000)),
        keymap: Some(keymap_with_record3(0x700000)),
        previous_keymap: baseline.keymap.clone(),
        macro_upload: Some(payload.clone()),
    };

    let events = process_command(&mut source, Command::Apply(request));
    let report = applied(
        events
            .iter()
            .find_map(|event| match event {
                Event::Applied(result) => Some(result.clone()),
                _ => None,
            })
            .unwrap_or_else(|| panic!("expected Applied, got {events:?}")),
    );
    assert_eq!(report.macro_uploaded, Some(payload.len()));
    assert!(report.settings_applied);
    assert!(report.keymap_applied);
    assert_eq!(report.keymap_verdict, Some(KeymapReadbackVerdict::Exact));

    let state = source.state();
    let state = state.lock().unwrap();
    assert_eq!(
        state.writes(),
        &["upload_macros", "write_settings", "write_keymap"]
    );
    assert_eq!(state.macro_uploads, vec![payload]);
}

#[test]
fn apply_with_only_a_macro_upload_is_allowed() {
    let baseline = baseline_snapshot();
    let mut source = FakeSource::new(FakeState::new(baseline.clone()));
    let payload = vec![0xAAu8; 24];
    let request = ApplyRequest {
        settings: None,
        keymap: None,
        previous_keymap: baseline.keymap.clone(),
        macro_upload: Some(payload.clone()),
    };

    let events = process_command(&mut source, Command::Apply(request));
    let report = applied(
        events
            .iter()
            .find_map(|event| match event {
                Event::Applied(result) => Some(result.clone()),
                _ => None,
            })
            .unwrap_or_else(|| panic!("expected Applied, got {events:?}")),
    );
    assert_eq!(report.macro_uploaded, Some(payload.len()));
    assert!(!report.settings_applied);
    assert!(!report.keymap_applied);
    assert!(report.settings_verdict.is_none());
    assert!(report.keymap_verdict.is_none());
    assert_eq!(report.snapshot, Some(baseline));

    let state = source.state();
    let state = state.lock().unwrap();
    assert_eq!(state.writes(), &["upload_macros"]);
    assert_eq!(state.macro_uploads, vec![payload]);
}

#[test]
fn macro_upload_failure_aborts_before_settings_and_keymap() {
    let baseline = baseline_snapshot();
    let mut state = FakeState::new(baseline.clone());
    state.fail_macro_upload = Some(SessionError::Timeout);
    let mut source = FakeSource::new(state);
    let request = ApplyRequest {
        settings: Some(settings_with_polling(PollingRate::Hz1000)),
        keymap: Some(keymap_with_record3(0x700000)),
        previous_keymap: baseline.keymap.clone(),
        macro_upload: Some(vec![0x42u8; 30]),
    };

    let events = process_command(&mut source, Command::Apply(request));
    match events.get(2) {
        Some(Event::Applied(Err(message))) => {
            assert!(message.starts_with("Macro upload failed:"), "{message}");
        }
        other => panic!("expected Applied(Err), got {other:?}"),
    }
    let state = source.state();
    let state = state.lock().unwrap();
    assert_eq!(state.writes(), &["upload_macros"]);
    assert!(state.macro_uploads.is_empty());
}

#[test]
fn apply_with_no_targets_is_refused_before_connecting() {
    let baseline = baseline_snapshot();
    let mut state = FakeState::new(baseline.clone());
    state.fail_connect = Some("must not connect".into());
    let mut source = FakeSource::new(state);
    let request = ApplyRequest {
        settings: None,
        keymap: None,
        previous_keymap: baseline.keymap.clone(),
        macro_upload: None,
    };
    let events = process_command(&mut source, Command::Apply(request));
    assert_eq!(
        events,
        vec![
            Event::Busy("Applying changes...".into()),
            Event::Applied(Err("no changes to apply".into())),
        ]
    );
}
