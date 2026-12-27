//! The developer demo source must mirror the real mouse's stale key-map read-back.

use m725_cli::KeymapReadbackVerdict;
use m725_device::LinkKind;
use m725_gui::demo::DemoSource;
use m725_gui::worker::{process_command, ApplyRequest, Command, Event};
use m725_protocol::{BatteryReading, PollingRate, PowerState, SettingsBlock};

#[test]
fn demo_source_reads_baseline_and_reports_stale_keymap_after_write() {
    let mut source = DemoSource::new();
    let events = process_command(&mut source, Command::Refresh);
    assert!(events.contains(&Event::Link(LinkKind::Wired)), "{events:?}");
    let baseline = events
        .iter()
        .find_map(|event| match event {
            Event::Refreshed(Ok(snapshot)) => Some(snapshot.clone()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("expected refresh, got {events:?}"));
    assert_eq!(baseline.settings.polling(), Some(PollingRate::Hz500));
    assert_eq!(baseline.keymap.code(3).unwrap(), 0x101000);

    let mut settings: SettingsBlock = baseline.settings.clone();
    settings.set_polling(PollingRate::Hz1000);
    let mut keymap = baseline.keymap.clone();
    keymap.set_code(3, 0x130300).unwrap();

    let apply_events = process_command(
        &mut source,
        Command::Apply(ApplyRequest {
            settings: Some(settings),
            keymap: Some(keymap.clone()),
            previous_keymap: baseline.keymap.clone(),
            macro_upload: None,
        }),
    );
    assert!(apply_events.contains(&Event::Link(LinkKind::Wired)), "{apply_events:?}");
    let report = apply_events
        .iter()
        .find_map(|event| match event {
            Event::Applied(Ok(report)) => Some(report.clone()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("expected applied, got {apply_events:?}"));

    assert_eq!(report.settings_verdict, Some(m725_cli::ReadbackVerdict::Exact));
    assert_eq!(report.keymap_verdict, Some(KeymapReadbackVerdict::StaleEqualsPrevious));
    assert!(report.warnings.iter().any(|w| w.contains("read-back")));

    // The report's snapshot carries what was written …
    let shown = report.snapshot.expect("apply returns a refreshed snapshot");
    assert_eq!(shown.keymap.code(3).unwrap(), 0x130300);

    // … while a fresh read still returns the stale block, like the hardware.
    let reread_events = process_command(&mut source, Command::Refresh);
    let reread = reread_events
        .iter()
        .find_map(|event| match event {
            Event::Refreshed(Ok(snapshot)) => Some(snapshot.clone()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("expected refresh, got {reread_events:?}"));
    assert_eq!(reread.keymap.code(3).unwrap(), 0x101000);
    assert_eq!(reread.settings.polling(), Some(PollingRate::Hz1000));
}

#[test]
fn demo_source_reports_battery_on_refresh_and_apply() {
    let mut source = DemoSource::new();
    let expected = Event::Battery(Ok(BatteryReading {
        percent: 97,
        power: PowerState::NotCharging,
    }));
    let events = process_command(&mut source, Command::Refresh);
    assert!(events.contains(&expected), "{events:?}");
    let snapshot = events
        .iter()
        .find_map(|event| match event {
            Event::Refreshed(Ok(snapshot)) => Some(snapshot.clone()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("expected refresh, got {events:?}"));
    assert_eq!(events.last(), Some(&expected), "{events:?}");
    let mut settings = snapshot.settings.clone();
    settings.set_polling(PollingRate::Hz1000);
    let apply_events = process_command(
        &mut source,
        Command::Apply(ApplyRequest {
            settings: Some(settings),
            keymap: None,
            previous_keymap: snapshot.keymap.clone(),
            macro_upload: None,
        }),
    );
    assert!(apply_events.contains(&expected), "{apply_events:?}");
    assert!(
        apply_events
            .iter()
            .any(|event| matches!(event, Event::Applied(Ok(_)))),
        "{apply_events:?}"
    );
    assert_eq!(apply_events.last(), Some(&expected), "{apply_events:?}");
}

#[test]
fn demo_missing_source_reports_connection_error() {
    let mut source = DemoSource::missing();
    let events = process_command(&mut source, Command::Refresh);
    match events.last() {
        Some(Event::Refreshed(Err(message))) => {
            assert!(message.contains("no Redragon"), "{message}");
            assert!(message.contains("2.4 GHz receiver"), "{message}");
        }
        other => panic!("expected error, got {other:?}"),
    }
}
