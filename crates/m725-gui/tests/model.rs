//! TDD tests for the GUI's pure draft/review model.

use std::path::PathBuf;

use m725_cli::Backup;
use m725_device::Snapshot;
use m725_gui::model::{
    factory_default_backup, format_thousands, key_action_change_label,
    key_action_change_label_with_library, key_action_display, key_action_display_with_library,
    key_action_support, key_code_display, macro_payload_changed, record_physical_label, rgb_hex,
    ChangeArea, Draft, DEFAULT_ACTIVE_PRESET, DEFAULT_DEBOUNCE, DEFAULT_KEYMAP_CODES,
    DEFAULT_POLLING, DEFAULT_PRESET_DPIS, DEFAULT_PRESET_RGBS, DEFAULT_SLEEP_MINUTES, GUI_DPI_MAX,
};
use m725_protocol::{
    build_macro_payload, encode_key_action, keyboard_key_by_name, Debounce, FixedAction, KeyAction,
    KeyboardKey, KeyboardModifiers, Macro, MacroEvent, MacroRelease, PollingRate, SettingsBlock,
    SleepField, Support, KEYMAP_RECORDS,
};

fn workspace_file(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join(relative)
}

fn baseline_backup() -> Backup {
    let text = std::fs::read_to_string(workspace_file("captures/live-backup-2026-12-25.txt"))
        .expect("baseline backup capture must exist");
    Backup::from_text(&text).expect("baseline backup must parse")
}

fn snapshot_from(backup: &Backup) -> Snapshot {
    Snapshot {
        settings: backup.settings.clone(),
        keymap: backup.keymap.clone(),
        descriptor: backup.descriptor.clone(),
    }
}

fn baseline_snapshot() -> Snapshot {
    snapshot_from(&baseline_backup())
}

fn change_texts(draft: &Draft) -> Vec<String> {
    draft.review().changes.into_iter().map(|c| c.text).collect()
}

fn assert_no_experimental_wording(draft: &Draft) {
    let review = draft.review();
    for change in &review.changes {
        assert!(
            !change.text.contains("experimental") && !change.text.contains("live-tested"),
            "change text must stay plain: {}",
            change.text
        );
    }
    for warning in &review.warnings {
        assert!(
            !warning.to_lowercase().contains("experimental"),
            "warnings must not mention experimental: {warning}"
        );
    }
}

#[test]
fn fresh_draft_has_no_pending_changes() {
    let draft = Draft::new(&baseline_snapshot());
    assert!(!draft.has_pending());
    assert!(!draft.settings_dirty());
    assert!(!draft.keymap_written());
    assert_eq!(draft.polling(), Some(PollingRate::Hz500));
    assert_eq!(draft.base_polling(), Some(PollingRate::Hz500));
    assert_eq!(draft.active_preset_index(), 2);
    assert_eq!(draft.base_active_preset_index(), 2);
    assert_eq!(draft.preset(0).unwrap().dpi, Some(400));
    assert_eq!(draft.preset(4).unwrap().dpi, Some(4050));
    assert_eq!(draft.keymap().code(3).unwrap(), 0x101000);

    let review = draft.review();
    assert!(review.changes.is_empty());
    assert!(!review.settings_changed);
    assert!(!review.keymap_written);
    assert!(review.settings_diffs.is_empty());
    assert!(review.keymap_diffs.is_empty());
    assert!(review.warnings.is_empty());
    assert!(review.restore_from.is_none());
}

#[test]
fn polling_change_is_dirty_and_summarized() {
    let mut draft = Draft::new(&baseline_snapshot());
    draft.set_polling(PollingRate::Hz1000);

    assert!(draft.has_pending());
    assert!(draft.settings_dirty());
    assert!(!draft.keymap_written());
    assert!(draft.settings_target().is_some());
    assert!(!draft.keymap_written());
    assert_eq!(draft.polling(), Some(PollingRate::Hz1000));

    let review = draft.review();
    assert!(review.settings_changed);
    assert!(!review.keymap_written);
    assert_eq!(review.changes.len(), 1);
    assert_eq!(draft.base_polling(), Some(PollingRate::Hz500));
    assert_eq!(draft.base_active_preset_index(), 2);
    assert_eq!(review.changes[0].area, ChangeArea::Settings);
    assert_eq!(review.changes[0].text, "Polling rate: 500 Hz → 1,000 Hz");
    assert_eq!(review.settings_diffs.len(), 1);
    assert_eq!(review.settings_diffs[0].offset, 11);
    assert_eq!(review.settings_diffs[0].old, 0x02);
    assert_eq!(review.settings_diffs[0].new, 0x03);
    assert!(review.keymap_diffs.is_empty());

    draft.discard();
    assert!(!draft.has_pending());
    assert_eq!(draft.polling(), Some(PollingRate::Hz500));
}

#[test]
fn active_preset_enable_and_dpi_changes_are_summarized_together() {
    let mut draft = Draft::new(&baseline_snapshot());
    draft.set_active_preset(3).unwrap();
    draft.set_preset_enabled(3, false).unwrap();
    draft.set_preset_dpi(0, 450).unwrap();

    let review = draft.review();
    let texts = change_texts(&draft);
    assert!(texts.contains(&"Active stage: Dpi3 → Dpi4".to_string()), "{texts:?}");
    assert!(texts.contains(&"Dpi4: enabled → disabled".to_string()), "{texts:?}");
    assert!(texts.contains(&"Dpi1 DPI: 400 → 450".to_string()), "{texts:?}");
    assert_eq!(review.changes.len(), 3);

    let offsets: Vec<usize> = review.settings_diffs.iter().map(|d| d.offset).collect();
    assert_eq!(offsets, vec![12, 16, 17, 41]);
    assert_eq!(draft.active_preset_index(), 3);
    assert!(!draft.preset(3).unwrap().is_enabled());
    assert_eq!(draft.preset(0).unwrap().dpi, Some(450));

    assert!(draft.set_active_preset(5).is_err(), "preset index must stay in 0..=4");
    assert!(draft.set_preset_enabled(5, false).is_err());
    assert!(draft.set_preset_dpi(5, 800).is_err());
}

#[test]
fn dpi_validation_caps_at_10000_and_checks_step() {
    assert_eq!(GUI_DPI_MAX, 10_000);
    let mut draft = Draft::new(&baseline_snapshot());

    let err = draft.set_preset_dpi(0, 425).unwrap_err();
    assert!(err.to_lowercase().contains("multiple of 50"), "{err}");
    assert_eq!(draft.preset(0).unwrap().dpi, Some(400));

    // Below the confirmed range applies directly with a plain label.
    draft.set_preset_dpi(0, 350).unwrap();
    assert_eq!(draft.preset(0).unwrap().dpi, Some(350));
    let review = draft.review();
    assert_eq!(review.changes.len(), 1);
    assert_eq!(review.changes[0].text, "Dpi1 DPI: 400 → 350");
    assert_no_experimental_wording(&draft);

    // The GUI range endpoints are 50 and 10,000.
    draft.set_preset_dpi(0, 50).unwrap();
    assert_eq!(draft.preset(0).unwrap().dpi, Some(50));
    draft.set_preset_dpi(0, 4100).unwrap();
    assert_eq!(draft.preset(0).unwrap().dpi, Some(4100));
    draft.set_preset_dpi(0, 10000).unwrap();
    assert_eq!(draft.preset(0).unwrap().dpi, Some(10000));
    assert!(draft.review().changes[0].text.contains("400 → 10,000"));

    // 10,050 and the protocol formula maximum 12,800 are rejected by the GUI.
    for rejected in [10050, 12800] {
        let err = draft.set_preset_dpi(0, rejected).unwrap_err();
        assert!(
            err.contains("50..=10000") || err.to_lowercase().contains("range"),
            "{err}"
        );
        assert_eq!(draft.preset(0).unwrap().dpi, Some(10000), "{rejected}");
    }

    draft.discard();
    read_only_snapshot_unchanged(&draft);
}

#[test]
fn restore_preset_defaults_loads_factory_presets_as_pending_edits() {
    assert_eq!(DEFAULT_PRESET_DPIS, [400, 800, 1600, 2400, 4000]);
    assert_eq!(
        DEFAULT_PRESET_RGBS,
        [
            [255, 0, 0],
            [0, 0, 255],
            [0, 255, 0],
            [0, 255, 255],
            [255, 0, 255]
        ]
    );
    assert_eq!(DEFAULT_ACTIVE_PRESET, 2);

    let base = baseline_snapshot();
    let mut draft = Draft::new(&base);
    draft.set_active_preset(4).unwrap();
    draft.set_preset_enabled(0, false).unwrap();
    draft.set_preset_dpi(2, 900).unwrap();
    draft.set_preset_rgb(1, [1, 2, 3]).unwrap();

    draft.restore_preset_defaults().unwrap();
    assert_eq!(draft.active_preset_index(), DEFAULT_ACTIVE_PRESET);
    for index in 0..5 {
        let preset = draft.preset(index).unwrap();
        let base_preset = base.settings.preset(index).unwrap();
        assert!(preset.is_enabled(), "Dpi{} must be enabled", index + 1);
        assert_eq!(preset.dpi, Some(DEFAULT_PRESET_DPIS[index]));
        assert_eq!(preset.rgb, DEFAULT_PRESET_RGBS[index]);
        // The unknown second DPI u16 stays exactly as read.
        assert_eq!(preset.second_raw, base_preset.second_raw);
    }

    // Baseline had Dpi2 at 750 and Dpi5 at 4,050: defaults differ there only.
    let texts = change_texts(&draft);
    assert_eq!(
        texts,
        vec![
            "Dpi2 DPI: 750 → 800".to_string(),
            "Dpi5 DPI: 4,050 → 4,000".to_string(),
        ]
    );
    assert!(!draft.keymap_written());

    // Discard returns to the last read state, not to the defaults.
    draft.discard();
    assert!(!draft.has_pending());
    assert_eq!(draft.preset(1).unwrap().dpi, Some(750));
    assert_eq!(draft.preset(4).unwrap().dpi, Some(4050));
}

#[test]
fn restore_performance_defaults_loads_factory_performance_values() {
    assert_eq!(DEFAULT_POLLING, PollingRate::Hz500);
    assert_eq!(DEFAULT_DEBOUNCE, Debounce::Ms8);
    assert_eq!(
        DEFAULT_SLEEP_MINUTES,
        [
            (SleepField::BtLevel1, 3),
            (SleepField::BtLevel2, 10),
            (SleepField::G24Level1, 3),
            (SleepField::G24Level2, 10),
        ]
    );

    let mut draft = Draft::new(&baseline_snapshot());
    draft.set_polling(PollingRate::Hz1000);
    draft.set_debounce(Debounce::Ms12);
    draft.set_sleep_minutes(SleepField::BtLevel1, 15).unwrap();
    draft.set_sleep_minutes(SleepField::BtLevel2, 30).unwrap();
    draft.set_sleep_minutes(SleepField::G24Level1, 10).unwrap();
    draft.set_sleep_minutes(SleepField::G24Level2, 30).unwrap();
    assert!(draft.has_pending());

    draft.restore_performance_defaults().unwrap();
    assert_eq!(draft.polling(), Some(PollingRate::Hz500));
    assert_eq!(draft.debounce(), Some(Debounce::Ms8));
    for (field, minutes) in DEFAULT_SLEEP_MINUTES {
        assert_eq!(draft.sleep_minutes(field), minutes, "{field:?}");
    }
    // The baseline capture already had factory performance values.
    assert!(!draft.has_pending(), "{:?}", change_texts(&draft));

    // On a mouse with non-default performance values, defaults become pending.
    let mut changed = baseline_snapshot();
    changed.settings.set_polling(PollingRate::Hz1000);
    changed.settings.set_debounce(Debounce::Ms12);
    let mut draft = Draft::new(&changed);
    draft.restore_performance_defaults().unwrap();
    assert_eq!(
        change_texts(&draft),
        vec![
            "Polling rate: 1,000 Hz → 500 Hz".to_string(),
            "Debounce: 12 ms → 8 ms".to_string(),
        ]
    );
}

#[test]
fn restore_button_defaults_restores_the_original_map() {
    assert_eq!(
        DEFAULT_KEYMAP_CODES,
        [
            0x100100, 0x100400, 0x100200, 0x101000, 0x100800, 0x130300, 0xA03000, 0xA03100
        ]
    );

    let mut draft = Draft::new(&baseline_snapshot());
    draft.set_key(3, 0x130300).unwrap();
    draft.set_key(0, 0x100400).unwrap();
    draft.set_key(8, 0x100100).unwrap();
    assert!(draft.keymap_written());

    draft.restore_button_defaults().unwrap();
    for (record, code) in DEFAULT_KEYMAP_CODES.into_iter().enumerate() {
        assert_eq!(draft.keymap().code(record).unwrap(), code, "record {record}");
    }
    for record in 8..m725_protocol::KEYMAP_RECORDS {
        assert_eq!(draft.keymap().code(record).unwrap(), 0, "record {record}");
    }
    // The baseline capture already had the original button map.
    assert!(!draft.has_pending(), "{:?}", change_texts(&draft));

    // On a mouse with a remapped button, defaults stage the original code.
    let mut changed = baseline_snapshot();
    changed.keymap.set_code(3, 0x130300).unwrap();
    let mut draft = Draft::new(&changed);
    draft.restore_button_defaults().unwrap();
    assert_eq!(draft.keymap().code(3).unwrap(), 0x101000);
    assert_eq!(
        change_texts(&draft),
        vec!["Button 3 (Forward side button): DPI Cycle → Forward".to_string()]
    );
    assert!(draft.review().warnings.iter().any(|w| w.contains("read-back")));
    draft.discard();
    assert_eq!(draft.keymap().code(3).unwrap(), 0x130300);
}

#[test]
fn restore_all_defaults_covers_every_mouse_setting() {
    let mut draft = Draft::new(&baseline_snapshot());
    draft.set_polling(PollingRate::Hz250);
    draft.set_debounce(Debounce::Ms12);
    draft.set_sleep_minutes(SleepField::BtLevel2, 30).unwrap();
    draft.set_active_preset(0).unwrap();
    draft.set_preset_dpi(0, 350).unwrap();
    draft.set_preset_enabled(4, false).unwrap();
    draft.set_preset_rgb(3, [1, 2, 3]).unwrap();
    draft.set_key(3, 0x130300).unwrap();
    draft.set_key(8, 0x100100).unwrap();

    draft.restore_all_defaults().unwrap();
    assert_eq!(draft.polling(), Some(PollingRate::Hz500));
    assert_eq!(draft.debounce(), Some(Debounce::Ms8));
    assert_eq!(draft.sleep_minutes(SleepField::BtLevel2), 10);
    assert_eq!(draft.active_preset_index(), 2);
    assert_eq!(draft.preset(0).unwrap().dpi, Some(400));
    assert_eq!(draft.preset(3).unwrap().rgb, [0, 255, 255]);
    assert!(draft.preset(4).unwrap().is_enabled());
    assert_eq!(draft.keymap().code(3).unwrap(), 0x101000);
    assert_eq!(draft.keymap().code(8).unwrap(), 0);

    // Relative to the live baseline only Dpi2 and Dpi5 differ from factory.
    let texts = change_texts(&draft);
    assert_eq!(
        texts,
        vec![
            "Dpi2 DPI: 750 → 800".to_string(),
            "Dpi5 DPI: 4,050 → 4,000".to_string(),
        ],
        "{texts:?}"
    );
    assert_no_experimental_wording(&draft);
}

#[test]
fn restoring_defaults_on_a_default_mouse_changes_nothing() {
    let base = baseline_snapshot();
    let mut draft = Draft::new(&base);
    draft.restore_all_defaults().unwrap();
    let default_snapshot = Snapshot {
        settings: draft.settings().clone(),
        keymap: draft.keymap().clone(),
        descriptor: base.descriptor.clone(),
    };
    assert_eq!(default_snapshot.settings.preset(1).unwrap().dpi, Some(800));
    assert_eq!(default_snapshot.settings.preset(4).unwrap().dpi, Some(4000));

    let mut clean = Draft::new(&default_snapshot);
    clean.restore_preset_defaults().unwrap();
    clean.restore_performance_defaults().unwrap();
    clean.restore_button_defaults().unwrap();
    clean.restore_all_defaults().unwrap();
    assert!(!clean.has_pending(), "{:?}", change_texts(&clean));
    assert!(clean.review().changes.is_empty());
}

fn read_only_snapshot_unchanged(draft: &Draft) {
    // The second DPI u16 and every unrelated byte must be preserved.
    let base = baseline_snapshot();
    let preset = draft.preset(0).unwrap();
    let base_preset = base.settings.preset(0).unwrap();
    assert_eq!(preset.second_raw, base_preset.second_raw);
    assert_eq!(preset.rgb, base_preset.rgb);
}

#[test]
fn rgb_applies_directly_and_is_summarized() {
    let mut draft = Draft::new(&baseline_snapshot());
    draft.set_preset_rgb(2, [255, 0, 0]).unwrap();
    assert_eq!(draft.preset(2).unwrap().rgb, [255, 0, 0]);
    assert!(draft.settings_dirty());

    let review = draft.review();
    assert_eq!(review.changes.len(), 1);
    assert_eq!(review.changes[0].area, ChangeArea::Settings);
    assert_eq!(review.changes[0].text, "Dpi3 LED: #00FF00 → #FF0000");
    let offsets: Vec<usize> = review.settings_diffs.iter().map(|d| d.offset).collect();
    assert_eq!(offsets, vec![38, 39]);
    assert_no_experimental_wording(&draft);

    assert!(draft.set_preset_rgb(5, [1, 2, 3]).is_err());
    draft.set_preset_rgb(2, [0, 255, 0]).unwrap();
    assert!(!draft.has_pending());
}

#[test]
fn keymap_edits_allow_known_codes_and_reject_unknown() {
    let mut draft = Draft::new(&baseline_snapshot());
    draft.set_key(3, 0x130300).unwrap();

    assert!(draft.keymap_written());
    assert!(!draft.settings_dirty());
    assert!(draft.keymap_target().is_some());
    assert_eq!(draft.keymap().code(3).unwrap(), 0x130300);

    let review = draft.review();
    assert!(review.keymap_written);
    assert!(!review.settings_changed);
    assert_eq!(review.changes.len(), 1);
    assert_eq!(review.changes[0].area, ChangeArea::Buttons);
    assert_eq!(
        review.changes[0].text,
        "Button 3 (Forward side button): Forward → DPI Cycle"
    );
    // Record 3 is `10 10 00` -> `13 03 00`: bytes 9 and 10 both change.
    assert_eq!(review.keymap_diffs.len(), 2);
    assert_eq!(review.keymap_diffs[0].offset, 9);
    assert_eq!(review.keymap_diffs[0].old, 0x10);
    assert_eq!(review.keymap_diffs[0].new, 0x13);
    assert_eq!(review.keymap_diffs[1].offset, 10);
    assert_eq!(review.keymap_diffs[1].old, 0x10);
    assert_eq!(review.keymap_diffs[1].new, 0x03);
    assert!(
        review.warnings.iter().any(|w| w.to_lowercase().contains("read-back")),
        "key-map writes must carry a stale-read-back warning: {:?}",
        review.warnings
    );

    // Previously live-tested and extended codes now apply directly with plain labels.
    draft.set_key(3, 0x100200).unwrap();
    assert_eq!(
        draft.review().changes[0].text,
        "Button 3 (Forward side button): Forward → Right click"
    );
    draft.set_key(3, 0x100800).unwrap();
    assert_eq!(
        draft.review().changes[0].text,
        "Button 3 (Forward side button): Forward → Back"
    );
    assert_no_experimental_wording(&draft);

    let err = draft.set_key(1, 0x123456).unwrap_err();
    assert!(err.to_lowercase().contains("unknown"), "{err}");
    assert_eq!(draft.keymap().code(1).unwrap(), 0x100400);

    let err = draft.set_key(42, 0x130300).unwrap_err();
    assert!(err.to_lowercase().contains("record"), "{err}");

    // Returning to the original code clears the pending key-map write.
    draft.set_key(3, 0x101000).unwrap();
    assert!(!draft.keymap_written());
    assert!(!draft.has_pending());
}

#[test]
fn changing_primary_left_click_warns() {
    let mut draft = Draft::new(&baseline_snapshot());
    draft.set_key(0, 0x130300).unwrap();
    let review = draft.review();
    assert!(
        review
            .warnings
            .iter()
            .any(|w| w.contains("Record 0") && w.to_lowercase().contains("left click")),
        "{:?}",
        review.warnings
    );
}

#[test]
fn restore_backup_always_rewrites_keymap_even_when_equal() {
    let base = baseline_snapshot();
    let backup = baseline_backup();
    let draft = Draft::from_backup(&base, &backup, "captures/live-backup-2026-12-25.txt".into());

    assert!(draft.has_pending());
    assert!(!draft.settings_dirty());
    assert!(draft.keymap_written());
    let review = draft.review();
    assert!(review.keymap_written);
    assert!(!review.settings_changed);
    assert_eq!(review.restore_from.as_deref(), Some("captures/live-backup-2026-12-25.txt"));
    assert!(review.settings_diffs.is_empty());
    assert!(review.keymap_diffs.is_empty());
    assert!(
        review.changes.iter().any(|c| c.text.to_lowercase().contains("rewrite")),
        "restore must explain the forced key-map rewrite: {:?}",
        review.changes
    );
    assert!(review.warnings.iter().any(|w| w.to_lowercase().contains("read-back")));

    // A backup with different settings reports settings differences too.
    let mut changed = backup.clone();
    let mut settings = changed.settings.as_bytes().to_vec();
    settings[12] = 3; // active Dpi4
    changed.settings = SettingsBlock::from_bytes(settings.try_into().unwrap());
    let draft = Draft::from_backup(&base, &changed, "changed.txt".into());
    let review = draft.review();
    assert!(review.settings_changed);
    assert!(review.keymap_written);
    assert_eq!(review.settings_diffs.len(), 1);
    assert_eq!(review.settings_diffs[0].offset, 12);
    assert!(review.changes.iter().any(|c| c.text == "Active stage: Dpi3 → Dpi4"));

    // The target key map points at the backup block; previous stays the read-back block.
    assert_eq!(draft.keymap().as_bytes(), changed.keymap.as_bytes());
    assert_eq!(draft.previous_keymap().as_bytes(), base.keymap.as_bytes());
}

#[test]
fn pure_label_and_format_helpers() {
    assert_eq!(format_thousands(400), "400");
    assert_eq!(format_thousands(1000), "1,000");
    assert_eq!(format_thousands(4050), "4,050");
    assert_eq!(format_thousands(12800), "12,800");

    assert_eq!(key_code_display(0x100100), "Left click");
    assert_eq!(key_code_display(0x100400), "Middle click");
    assert_eq!(key_code_display(0x100200), "Right click");
    assert_eq!(key_code_display(0x101000), "Forward");
    assert_eq!(key_code_display(0x100800), "Back");
    assert_eq!(key_code_display(0x130300), "DPI Cycle");
    assert_eq!(key_code_display(0xA03000), "Unknown");

    assert_eq!(record_physical_label(0), "Left click");
    assert_eq!(record_physical_label(3), "Forward side button");
    assert_eq!(record_physical_label(4), "Back side button");
    assert_eq!(record_physical_label(5), "DPI cycle button");
    assert_eq!(record_physical_label(6), "Record 6");
    assert_eq!(record_physical_label(9), "Record 9");

    assert_eq!(rgb_hex([0, 255, 0]), "#00FF00");
    assert_eq!(rgb_hex([255, 128, 0]), "#FF8000");
}

#[test]
fn fresh_draft_reads_debounce_and_sleep_fields() {
    let draft = Draft::new(&baseline_snapshot());

    assert_eq!(draft.debounce(), Some(Debounce::Ms8));
    assert_eq!(draft.base_debounce(), Some(Debounce::Ms8));
    for (field, expected) in [
        (SleepField::BtLevel1, 3),
        (SleepField::BtLevel2, 10),
        (SleepField::G24Level1, 3),
        (SleepField::G24Level2, 10),
    ] {
        assert_eq!(draft.sleep_minutes(field), expected, "{field:?}");
        assert_eq!(draft.base_sleep_minutes(field), expected, "{field:?}");
    }

    let review = draft.review();
    assert!(review.changes.is_empty());
    assert!(!review.settings_changed);
    assert!(review.settings_diffs.is_empty());
}

#[test]
fn debounce_and_sleep_changes_are_summarized_without_opt_in() {
    let mut draft = Draft::new(&baseline_snapshot());
    draft.set_debounce(Debounce::Ms12);
    draft.set_sleep_minutes(SleepField::BtLevel2, 30).unwrap();
    draft.set_sleep_minutes(SleepField::G24Level2, 15).unwrap();

    assert_eq!(draft.debounce(), Some(Debounce::Ms12));
    assert_eq!(draft.base_debounce(), Some(Debounce::Ms8));
    assert_eq!(draft.sleep_minutes(SleepField::BtLevel2), 30);
    assert_eq!(draft.base_sleep_minutes(SleepField::BtLevel2), 10);
    assert_eq!(draft.sleep_minutes(SleepField::G24Level2), 15);
    assert_eq!(draft.base_sleep_minutes(SleepField::G24Level2), 10);
    assert!(draft.has_pending());
    assert!(draft.settings_dirty());
    assert!(!draft.keymap_written());

    let review = draft.review();
    assert!(review.settings_changed);
    assert!(!review.keymap_written);
    assert!(review.warnings.is_empty(), "{:?}", review.warnings);
    let texts = change_texts(&draft);
    assert_eq!(
        texts,
        vec![
            "Debounce: 8 ms → 12 ms".to_string(),
            "Sleep Bluetooth Level 2: 10 min → 30 min".to_string(),
            "Sleep 2.4G Level 2: 10 min → 15 min".to_string(),
        ]
    );
    assert!(review.changes.iter().all(|c| c.area == ChangeArea::Settings));
    let diffs: Vec<(usize, u8, u8)> = review
        .settings_diffs
        .iter()
        .map(|d| (d.offset, d.old, d.new))
        .collect();
    assert_eq!(diffs, vec![(78, 10, 30), (80, 10, 15), (81, 0x01, 0x02)]);
    assert!(review.keymap_diffs.is_empty());
    assert_no_experimental_wording(&draft);

    draft.discard();
    assert!(!draft.has_pending());
    assert_eq!(draft.debounce(), Some(Debounce::Ms8));
    assert_eq!(draft.sleep_minutes(SleepField::BtLevel2), 10);
    assert_eq!(draft.sleep_minutes(SleepField::G24Level2), 10);
}

#[test]
fn uncaptured_sleep_options_apply_directly_and_preserve_raw_values() {
    let mut draft = Draft::new(&baseline_snapshot());
    let base_settings = draft.settings().as_bytes().to_vec();

    // Options the original app lists but that were never captured on the wire
    // apply on a fresh draft with no opt-in and a plain label.
    draft.set_sleep_minutes(SleepField::G24Level1, 15).unwrap();
    assert_eq!(draft.sleep_minutes(SleepField::G24Level1), 15);
    assert_eq!(draft.base_sleep_minutes(SleepField::G24Level1), 3);
    let review = draft.review();
    assert_eq!(review.changes.len(), 1);
    assert_eq!(review.changes[0].area, ChangeArea::Settings);
    assert_eq!(
        review.changes[0].text,
        "Sleep 2.4G Level 1: 3 min → 15 min"
    );
    assert_eq!(review.settings_diffs.len(), 1);
    assert_eq!(review.settings_diffs[0].offset, 79);
    assert_eq!(review.settings_diffs[0].old, 3);
    assert_eq!(review.settings_diffs[0].new, 15);
    assert_no_experimental_wording(&draft);

    // Other uncaptured options across fields also apply directly.
    draft.set_sleep_minutes(SleepField::G24Level1, 3).unwrap();
    assert!(!draft.has_pending());
    draft.set_sleep_minutes(SleepField::BtLevel1, 1).unwrap();
    assert_eq!(draft.sleep_minutes(SleepField::BtLevel1), 1);
    let texts = change_texts(&draft);
    assert_eq!(texts, vec!["Sleep Bluetooth Level 1: 3 min → 1 min".to_string()]);
    draft.set_sleep_minutes(SleepField::BtLevel1, 3).unwrap();
    assert!(!draft.has_pending());
    draft.set_sleep_minutes(SleepField::G24Level2, 30).unwrap();
    assert_eq!(draft.sleep_minutes(SleepField::G24Level2), 30);
    draft.set_sleep_minutes(SleepField::G24Level2, 10).unwrap();
    assert_eq!(draft.settings().as_bytes().as_slice(), base_settings.as_slice());

    // Values outside the original option list stay rejected on a fresh draft.
    let err = draft.set_sleep_minutes(SleepField::G24Level1, 7).unwrap_err();
    assert!(err.contains("not an option for 2.4G Level 1"), "{err}");
    assert!(err.contains("options are"), "{err}");
    assert_eq!(draft.sleep_minutes(SleepField::G24Level1), 3);
    assert!(!draft.has_pending());

    // A manually crafted block carrying raw 7 keeps it verbatim through unrelated edits.
    let mut snapshot = baseline_snapshot();
    let mut bytes = *snapshot.settings.as_bytes();
    bytes[SleepField::G24Level1.offset()] = 7;
    snapshot.settings = SettingsBlock::from_bytes(bytes);
    let mut raw_draft = Draft::new(&snapshot);
    assert_eq!(raw_draft.sleep_minutes(SleepField::G24Level1), 7);
    assert_eq!(raw_draft.base_sleep_minutes(SleepField::G24Level1), 7);
    raw_draft.set_polling(PollingRate::Hz1000);
    raw_draft.set_debounce(Debounce::Ms6);
    assert_eq!(raw_draft.settings().as_bytes()[SleepField::G24Level1.offset()], 7);
    let texts = change_texts(&raw_draft);
    assert!(texts.iter().all(|t| !t.contains("Sleep")), "{texts:?}");
    let review = raw_draft.review();
    assert!(
        review.settings_diffs.iter().all(|d| d.offset != 79),
        "{:?}",
        review.settings_diffs
    );

    // Changing the raw value to a listed option labels the base as unlisted/preserved.
    raw_draft.set_sleep_minutes(SleepField::G24Level1, 3).unwrap();
    let review = raw_draft.review();
    let sleep_line = review
        .changes
        .iter()
        .find(|c| c.text.starts_with("Sleep 2.4G Level 1"))
        .expect("sleep edit must be summarized");
    assert_eq!(
        sleep_line.text,
        "Sleep 2.4G Level 1: 7 min (unlisted, preserved) → 3 min"
    );
    assert_no_experimental_wording(&raw_draft);
}

#[test]
fn restore_draft_with_unlisted_sleep_target_is_plain_preserved() {
    let base = baseline_snapshot();
    let mut backup = baseline_backup();
    let mut bytes = *backup.settings.as_bytes();
    bytes[SleepField::G24Level1.offset()] = 7;
    backup.settings = SettingsBlock::from_bytes(bytes);

    let draft = Draft::from_backup(&base, &backup, "unlisted-sleep.txt".into());
    let review = draft.review();
    let line = review
        .changes
        .iter()
        .find(|c| c.text.starts_with("Sleep 2.4G Level 1"))
        .expect("sleep change from unlisted backup target");
    assert_eq!(
        line.text,
        "Sleep 2.4G Level 1: 3 min → 7 min (unlisted, preserved)"
    );
    assert_no_experimental_wording(&draft);

    // No-change case: the same unlisted raw value in base and backup is not reported.
    let mut base_with_raw = base;
    let mut base_bytes = *base_with_raw.settings.as_bytes();
    base_bytes[SleepField::G24Level1.offset()] = 7;
    base_with_raw.settings = SettingsBlock::from_bytes(base_bytes);
    let same = Draft::from_backup(&base_with_raw, &backup, "same.txt".into());
    let same_review = same.review();
    assert!(
        same_review.changes.iter().all(|c| !c.text.contains("Sleep")),
        "{:?}",
        same_review.changes
    );
}

#[test]
fn typed_actions_set_fixed_fire_keyboard_and_new_fixed_codes() {
    let baseline = baseline_snapshot();
    let key_a = keyboard_key_by_name("a").unwrap();
    let key_b = keyboard_key_by_name("b").unwrap();

    // Every fixed action writes on a fresh draft with no opt-in.
    for fixed in FixedAction::ALL.iter().copied() {
        let mut draft = Draft::new(&baseline);
        let before = draft.keymap().as_bytes().to_vec();
        draft.set_action(3, KeyAction::Fixed(fixed)).unwrap();
        assert_eq!(draft.keymap().code(3).unwrap(), fixed.code());
        if fixed == FixedAction::Forward {
            // Baseline record 3 is already Forward: reassigning it is a no-op.
            assert!(!draft.has_pending());
            assert_eq!(draft.keymap().as_bytes().as_slice(), before.as_slice());
            assert!(draft.review().changes.is_empty());
        } else {
            assert!(draft.keymap_written());
            let review = draft.review();
            assert_eq!(
                review.changes[0].text,
                format!("Button 3 (Forward side button): Forward → {}", fixed.display())
            );
            assert!(!review.keymap_diffs.is_empty());
            assert_no_experimental_wording(&draft);
        }
    }

    // New fixed codes also work through the legacy code-based setter.
    let mut draft = Draft::new(&baseline);
    draft.set_key(3, FixedAction::PlayPause.code()).unwrap();
    assert_eq!(draft.keymap().code(3).unwrap(), 0x30CD00);
    assert_eq!(
        draft.review().changes[0].text,
        "Button 3 (Forward side button): Forward → Play/Pause"
    );

    // Captured and custom Fire pairs write directly.
    for (interval_ms, count, label) in [
        (50, 2, "Fire 50 ms / 2 keys"),
        (10, 3, "Fire 10 ms / 3 keys"),
        (25, 4, "Fire 25 ms / 4 keys"),
        (100, 5, "Fire 100 ms / 5 keys"),
    ] {
        let mut draft = Draft::new(&baseline);
        draft.set_fire(3, interval_ms, count).unwrap();
        let expected = encode_key_action(KeyAction::Fire { interval_ms, count }).unwrap();
        assert_eq!(draft.keymap().code(3).unwrap(), expected);
        let review = draft.review();
        assert_eq!(
            review.changes[0].text,
            format!("Button 3 (Forward side button): Forward → {label}")
        );
        assert_no_experimental_wording(&draft);
    }

    // Captured and extended keyboard actions write directly.
    let key_q = keyboard_key_by_name("q").unwrap();
    for (mods, key, label) in [
        (KeyboardModifiers::from_bits(0x00).unwrap(), key_a, "Keyboard A"),
        (KeyboardModifiers::CTRL, key_b, "Keyboard Ctrl + B"),
        (KeyboardModifiers::SHIFT, key_b, "Keyboard Shift + B"),
        (KeyboardModifiers::ALT, key_b, "Keyboard Alt + B"),
        (KeyboardModifiers::from_bits(0x00).unwrap(), key_q, "Keyboard Q"),
        (
            KeyboardModifiers::CTRL.union(KeyboardModifiers::SHIFT),
            key_b,
            "Keyboard Ctrl + Shift + B",
        ),
        (KeyboardModifiers::WIN, key_b, "Keyboard Win + B"),
    ] {
        let mut draft = Draft::new(&baseline);
        draft.set_keyboard(3, mods, key).unwrap();
        let expected = encode_key_action(KeyAction::Keyboard { modifiers: mods, key }).unwrap();
        assert_eq!(draft.keymap().code(3).unwrap(), expected);
        let review = draft.review();
        assert_eq!(
            review.changes[0].text,
            format!("Button 3 (Forward side button): Forward → {label}")
        );
        assert_no_experimental_wording(&draft);
    }

    // Setting the same action again is a no-op.
    let mut draft = Draft::new(&baseline);
    draft.set_fire(3, 50, 2).unwrap();
    let once = draft.keymap().as_bytes().to_vec();
    draft.set_fire(3, 50, 2).unwrap();
    assert_eq!(draft.keymap().as_bytes().as_slice(), once.as_slice());
    assert_eq!(draft.review().changes.len(), 1);

    // Unsupported, unknown, macro and zero codes are rejected without touching bytes.
    let target_before = draft.keymap().as_bytes().to_vec();
    for bad in [
        0u32, 0x123456, 0xA03000, 0xA03100, 0x140000, 0x143200, 0x140032, 0x200000, 0x200066,
    ] {
        let err = draft.set_key(3, bad).unwrap_err();
        assert!(err.to_lowercase().contains("unknown"), "0x{bad:06X}: {err}");
        assert_eq!(
            draft.keymap().as_bytes().as_slice(),
            target_before.as_slice(),
            "0x{bad:06X} must not write"
        );
    }

    let err = draft.set_fire(3, 0, 2).unwrap_err();
    assert!(err.to_lowercase().contains("interval") && err.to_lowercase().contains("zero"), "{err}");
    let err = draft.set_fire(3, 50, 0).unwrap_err();
    assert!(err.to_lowercase().contains("count") && err.to_lowercase().contains("zero"), "{err}");
    let bad_key = KeyboardKey {
        usage: 0x66,
        name: "unsupported",
        label: "Unsupported",
    };
    let err = draft.set_keyboard(3, KeyboardModifiers::CTRL, bad_key).unwrap_err();
    assert!(err.to_lowercase().contains("usage"), "{err}");
    assert_eq!(draft.keymap().as_bytes().as_slice(), target_before.as_slice());
}

#[test]
fn review_labels_and_warnings_use_plain_names() {
    let baseline = baseline_snapshot();

    // Fixed actions are labeled exactly from previously empty records.
    let mut draft = Draft::new(&baseline);
    let fixed_cases = [
        (8, FixedAction::PlayPause, "Play/Pause"),
        (9, FixedAction::VolumePlus, "Volume +"),
        (10, FixedAction::Sleep, "Sleep"),
        (11, FixedAction::WakeUp, "Wake Up"),
        (12, FixedAction::Power, "Power"),
        (13, FixedAction::Copy, "Copy"),
        (14, FixedAction::Undo, "Undo"),
    ];
    for (record, action, label) in fixed_cases {
        draft.set_action(record, KeyAction::Fixed(action)).unwrap();
        assert_eq!(key_action_display(action.code()), label);
    }
    let texts = change_texts(&draft);
    assert_eq!(
        texts,
        vec![
            "Button 8 (Record 8): Empty → Play/Pause",
            "Button 9 (Record 9): Empty → Volume +",
            "Button 10 (Record 10): Empty → Sleep",
            "Button 11 (Record 11): Empty → Wake Up",
            "Button 12 (Record 12): Empty → Power",
            "Button 13 (Record 13): Empty → Copy",
            "Button 14 (Record 14): Empty → Undo",
        ]
    );
    assert_no_experimental_wording(&draft);

    // Fire and keyboard actions.
    let mut draft = Draft::new(&baseline);
    draft.set_fire(3, 50, 2).unwrap();
    draft
        .set_keyboard(5, KeyboardModifiers::CTRL, keyboard_key_by_name("b").unwrap())
        .unwrap();
    let review = draft.review();
    assert_eq!(
        review.changes[0].text,
        "Button 3 (Forward side button): Forward → Fire 50 ms / 2 keys"
    );
    assert_eq!(
        review.changes[1].text,
        "Button 5 (DPI cycle button): DPI Cycle → Keyboard Ctrl + B"
    );

    // Mouse mappings that used to be flagged as live-tested use plain names.
    let mut draft = Draft::new(&baseline);
    draft.set_action(3, KeyAction::Fixed(FixedAction::Back)).unwrap();
    draft.set_action(4, KeyAction::Fixed(FixedAction::RightClick)).unwrap();
    draft.set_action(5, KeyAction::Fixed(FixedAction::MiddleClick)).unwrap();
    let review = draft.review();
    let texts: Vec<&str> = review.changes.iter().map(|c| c.text.as_str()).collect();
    assert_eq!(
        texts,
        vec![
            "Button 3 (Forward side button): Forward → Back",
            "Button 4 (Back side button): Back → Right click",
            "Button 5 (DPI cycle button): DPI Cycle → Middle click",
        ]
    );
    assert_no_experimental_wording(&draft);

    // Extended choices carry no suffix and add no experimental warning.
    let mut draft = Draft::new(&baseline);
    draft.set_fire(3, 100, 5).unwrap();
    draft
        .set_keyboard(4, KeyboardModifiers::WIN, keyboard_key_by_name("b").unwrap())
        .unwrap();
    draft.set_sleep_minutes(SleepField::G24Level1, 15).unwrap();
    let review = draft.review();
    let texts: Vec<&str> = review.changes.iter().map(|c| c.text.as_str()).collect();
    assert!(
        texts.contains(&"Sleep 2.4G Level 1: 3 min → 15 min"),
        "{texts:?}"
    );
    assert!(
        texts.contains(&"Button 3 (Forward side button): Forward → Fire 100 ms / 5 keys"),
        "{texts:?}"
    );
    assert!(
        texts.contains(&"Button 4 (Back side button): Back → Keyboard Win + B"),
        "{texts:?}"
    );
    assert_no_experimental_wording(&draft);
    assert!(
        review.warnings.iter().all(|w| w.to_lowercase().contains("read-back")),
        "only the stale read-back warning applies here: {:?}",
        review.warnings
    );

    // Undecodable non-zero targets from a backup stay plain "(unknown)".
    let mut backup = baseline_backup();
    backup.keymap.set_code(3, 0x123456).unwrap();
    let draft = Draft::from_backup(&baseline, &backup, "unknown-target.txt".into());
    let review = draft.review();
    let line = review
        .changes
        .iter()
        .find(|c| c.text.starts_with("Button 3"))
        .expect("record 3 change");
    assert_eq!(
        line.text,
        "Button 3 (Forward side button): Forward → 0x123456 (unknown)"
    );
    assert_no_experimental_wording(&draft);

    let mut macro_backup = baseline_backup();
    macro_backup.keymap.set_code(3, 0xA03000).unwrap();
    let draft = Draft::from_backup(&baseline, &macro_backup, "macro-target.txt".into());
    let review = draft.review();
    assert_eq!(
        review.changes[0].text,
        "Button 3 (Forward side button): Forward → 0xA03000 (unknown)"
    );

    // Stale read-back and left-click warnings keep their existing meaning.
    let mut draft = Draft::new(&baseline);
    draft.set_key(0, FixedAction::DpiCycle.code()).unwrap();
    let review = draft.review();
    assert!(
        review.warnings.iter().any(|w| w
            == "Button-map read-back is unreliable on this mouse: after a write the mapping takes effect \
                and persists, but the mouse keeps returning the previous block. Read-back cannot confirm \
                the new mapping — verify by pressing the button."),
        "{:?}",
        review.warnings
    );
    assert!(
        review.warnings.iter().any(|w| w
            == "Record 0 is normally Left click. Changing it may leave no button mapped to left click; \
                make sure another button is assigned Left click before applying."),
        "{:?}",
        review.warnings
    );
    assert_eq!(review.warnings.len(), 2, "{:?}", review.warnings);
    assert_no_experimental_wording(&draft);
}

#[test]
fn format_helpers_label_new_actions_and_protocol_support_metadata() {
    let key_a = keyboard_key_by_name("a").unwrap();
    let key_b = keyboard_key_by_name("b").unwrap();
    let key_q = keyboard_key_by_name("q").unwrap();
    let no_mods = KeyboardModifiers::from_bits(0x00).unwrap();
    let ctrl_b = encode_key_action(KeyAction::Keyboard {
        modifiers: KeyboardModifiers::CTRL,
        key: key_b,
    })
    .unwrap();
    let none_a = encode_key_action(KeyAction::Keyboard {
        modifiers: no_mods,
        key: key_a,
    })
    .unwrap();
    let shift_b = encode_key_action(KeyAction::Keyboard {
        modifiers: KeyboardModifiers::SHIFT,
        key: key_b,
    })
    .unwrap();
    let alt_b = encode_key_action(KeyAction::Keyboard {
        modifiers: KeyboardModifiers::ALT,
        key: key_b,
    })
    .unwrap();
    let q_plain = encode_key_action(KeyAction::Keyboard {
        modifiers: no_mods,
        key: key_q,
    })
    .unwrap();
    let win_b = encode_key_action(KeyAction::Keyboard {
        modifiers: KeyboardModifiers::WIN,
        key: key_b,
    })
    .unwrap();
    let all_mods_b = encode_key_action(KeyAction::Keyboard {
        modifiers: KeyboardModifiers::CTRL
            .union(KeyboardModifiers::SHIFT)
            .union(KeyboardModifiers::ALT)
            .union(KeyboardModifiers::WIN),
        key: key_b,
    })
    .unwrap();
    let fire_captured = encode_key_action(KeyAction::Fire {
        interval_ms: 50,
        count: 2,
    })
    .unwrap();
    let fire_custom = encode_key_action(KeyAction::Fire {
        interval_ms: 100,
        count: 3,
    })
    .unwrap();

    // Zero.
    assert_eq!(key_action_display(0), "Unassigned");
    assert_eq!(key_action_support(0), None);
    assert_eq!(key_action_change_label(0), "Empty");
    assert_eq!(key_code_display(0), "Unknown");

    // Fixed actions, including the new captured ones and the fixed-only legacy helper.
    // Evidence-level metadata stays in the protocol even though the GUI no
    // longer labels or gates on it.
    for (code, label, support) in [
        (0x100100, "Left click", Support::Confirmed),
        (0x100400, "Middle click", Support::LiveTested),
        (0x100200, "Right click", Support::LiveTested),
        (0x100800, "Back", Support::LiveTested),
        (0x101000, "Forward", Support::Confirmed),
        (0x130300, "DPI Cycle", Support::Confirmed),
        (0x30CD00, "Play/Pause", Support::Confirmed),
        (0x30E900, "Volume +", Support::Confirmed),
        (0x400100, "Sleep", Support::Confirmed),
        (0x400200, "Wake Up", Support::Confirmed),
        (0x400400, "Power", Support::Confirmed),
        (0x201012, "Open", Support::Experimental),
        (0x201011, "New", Support::Experimental),
        (0x20101D, "Undo", Support::Confirmed),
        (0x201016, "Save", Support::Experimental),
        (0x201006, "Copy", Support::Confirmed),
        (0x20101B, "Cut", Support::Experimental),
        (0x201019, "Paste", Support::Experimental),
        (0x201009, "Find", Support::Experimental),
        (0x201004, "Select All", Support::Experimental),
        (0x20102D, "Zoom Out", Support::Experimental),
        (0x20102E, "Zoom In", Support::Experimental),
    ] {
        assert_eq!(key_action_display(code), label, "0x{code:06X}");
        assert_eq!(key_action_support(code), Some(support), "0x{code:06X}");
        assert_eq!(key_action_change_label(code), label, "0x{code:06X}");
        assert_eq!(key_code_display(code), label, "0x{code:06X}");
    }

    // Fire and keyboard shapes.
    assert_eq!(key_action_display(fire_captured), "Fire 50 ms / 2 keys");
    assert_eq!(key_action_support(fire_captured), Some(Support::Confirmed));
    assert_eq!(key_action_change_label(fire_captured), "Fire 50 ms / 2 keys");
    assert_eq!(key_code_display(fire_captured), "Unknown");

    assert_eq!(key_action_display(fire_custom), "Fire 100 ms / 3 keys");
    assert_eq!(key_action_support(fire_custom), Some(Support::Experimental));
    assert_eq!(key_action_change_label(fire_custom), "Fire 100 ms / 3 keys");
    assert_eq!(key_code_display(fire_custom), "Unknown");

    for (code, label, support) in [
        (none_a, "Keyboard A", Support::Confirmed),
        (ctrl_b, "Keyboard Ctrl + B", Support::Confirmed),
        (shift_b, "Keyboard Shift + B", Support::Confirmed),
        (alt_b, "Keyboard Alt + B", Support::Confirmed),
        (q_plain, "Keyboard Q", Support::Experimental),
        (win_b, "Keyboard Win + B", Support::Experimental),
        (all_mods_b, "Keyboard Ctrl + Shift + Alt + Win + B", Support::Experimental),
    ] {
        assert_eq!(key_action_display(code), label, "0x{code:06X}");
        assert_eq!(key_action_support(code), Some(support), "0x{code:06X}");
        assert_eq!(key_action_change_label(code), label, "0x{code:06X}");
        assert_eq!(key_code_display(code), "Unknown", "0x{code:06X}");
    }

    // Unknown codes and macros stay preserved as raw hex labels.
    for code in [0x123456u32, 0xA03000, 0xA03100, 0x140000, 0x200000, 0x200066] {
        assert_eq!(key_action_display(code), "Unknown", "0x{code:06X}");
        assert_eq!(key_action_support(code), None, "0x{code:06X}");
        assert_eq!(
            key_action_change_label(code),
            format!("0x{code:06X} (unknown)"),
            "0x{code:06X}"
        );
        assert_eq!(key_code_display(code), "Unknown", "0x{code:06X}");
    }
}

#[test]
fn typed_action_validation_preserves_unknown_keys_and_backup_bytes() {
    let snapshot = baseline_snapshot();
    let baseline_settings = snapshot.settings.as_bytes().to_vec();
    let baseline_keymap = snapshot.keymap.as_bytes().to_vec();
    let backup = baseline_backup();
    assert_eq!(&backup.keymap.as_bytes()[18..24], &[0xA0, 0x30, 0x00, 0xA0, 0x31, 0x00]);

    let mut draft = Draft::new(&snapshot);
    assert_eq!(draft.keymap().code(6).unwrap(), 0xA03000);
    assert_eq!(draft.keymap().code(7).unwrap(), 0xA03100);
    assert_eq!(&draft.keymap().as_bytes()[18..21], &[0xA0, 0x30, 0x00]);
    assert_eq!(&draft.keymap().as_bytes()[21..24], &[0xA0, 0x31, 0x00]);

    draft.set_polling(PollingRate::Hz1000);
    draft.set_debounce(Debounce::Ms6);
    draft.set_sleep_minutes(SleepField::BtLevel1, 15).unwrap();
    draft
        .set_action(3, KeyAction::Fixed(FixedAction::PlayPause))
        .unwrap();
    draft.set_fire(4, 50, 2).unwrap();
    draft
        .set_keyboard(5, KeyboardModifiers::CTRL, keyboard_key_by_name("b").unwrap())
        .unwrap();
    draft.set_key(9, 0x130300).unwrap();

    assert_eq!(&draft.keymap().as_bytes()[18..21], &[0xA0, 0x30, 0x00]);
    assert_eq!(&draft.keymap().as_bytes()[21..24], &[0xA0, 0x31, 0x00]);
    assert_eq!(draft.keymap().code(6).unwrap(), 0xA03000);
    assert_eq!(draft.keymap().code(7).unwrap(), 0xA03100);
    let review = draft.review();
    assert!(
        review.keymap_diffs.iter().all(|d| !(18..24).contains(&d.offset)),
        "{:?}",
        review.keymap_diffs
    );
    assert_no_experimental_wording(&draft);

    // Unknown and macro codes can never be written.
    let before = draft.keymap().as_bytes().to_vec();
    for bad in [0x123456, 0xA03001, 0xA031FF] {
        let err = draft.set_key(6, bad).unwrap_err();
        assert!(err.contains("unknown"), "0x{bad:06X}: {err}");
        assert_eq!(draft.keymap().as_bytes().as_slice(), before.as_slice());
    }

    // Invalid record indices are rejected by every typed setter.
    for index in [42usize, 43, 99] {
        let err = draft
            .set_action(index, KeyAction::Fixed(FixedAction::Copy))
            .unwrap_err();
        assert!(err.contains("record"), "{err}");
        let err = draft.set_key(index, FixedAction::Copy.code()).unwrap_err();
        assert!(err.contains("record"), "{err}");
        let err = draft.set_fire(index, 50, 2).unwrap_err();
        assert!(err.contains("record"), "{err}");
        let err = draft
            .set_keyboard(index, KeyboardModifiers::CTRL, keyboard_key_by_name("b").unwrap())
            .unwrap_err();
        assert!(err.contains("record"), "{err}");
    }

    draft.discard();
    assert!(!draft.has_pending());
    assert!(!draft.settings_dirty());
    assert!(!draft.keymap_dirty());
    assert!(!draft.keymap_written());
    assert_eq!(draft.settings().as_bytes().as_slice(), baseline_settings.as_slice());
    assert_eq!(draft.keymap().as_bytes().as_slice(), baseline_keymap.as_slice());
    let review = draft.review();
    assert!(review.changes.is_empty());
    assert!(review.settings_diffs.is_empty());
    assert!(review.keymap_diffs.is_empty());
    assert!(review.warnings.is_empty(), "{:?}", review.warnings);
}

#[test]
fn factory_default_backup_matches_draft_restore_all_defaults() {
    // Start from a fully customised copy of the baseline backup.
    let mut custom = baseline_backup();
    custom.settings.set_polling(PollingRate::Hz1000);
    custom.settings.set_debounce(Debounce::Ms12);
    custom.settings.set_active_preset(0).unwrap();
    for index in 0..m725_protocol::settings::PRESET_COUNT {
        custom.settings.set_preset_enabled(index, false).unwrap();
        custom.settings.set_preset_dpi(index, 1200).unwrap();
        custom.settings.set_preset_rgb(index, [9, 8, 7]).unwrap();
    }
    custom.settings.set_sleep_minutes(SleepField::G24Level1, 5).unwrap();
    custom.keymap.set_code(0, 0x30CD00).unwrap();
    custom.keymap.set_code(8, 0x200004).unwrap();

    let mut draft = Draft::new(&snapshot_from(&custom));
    draft.restore_all_defaults().unwrap();
    let expected = Backup {
        settings: draft.settings().clone(),
        keymap: draft.keymap().clone(),
        descriptor: custom.descriptor.clone(),
    };
    let reset = factory_default_backup(&custom);
    assert_eq!(reset, expected);
    assert_eq!(reset.descriptor, custom.descriptor);
    assert_eq!(reset.settings.polling(), Some(DEFAULT_POLLING));
    assert_eq!(reset.settings.debounce(), Some(DEFAULT_DEBOUNCE));
    assert_eq!(reset.settings.active_preset_index(), DEFAULT_ACTIVE_PRESET);
    for (index, (dpi, rgb)) in DEFAULT_PRESET_DPIS
        .into_iter()
        .zip(DEFAULT_PRESET_RGBS)
        .enumerate()
    {
        let preset = reset.settings.preset(index).unwrap();
        assert!(preset.is_enabled());
        assert_eq!(preset.dpi, Some(dpi));
        assert_eq!(preset.rgb, rgb);
    }
    for (field, minutes) in DEFAULT_SLEEP_MINUTES {
        assert_eq!(reset.settings.sleep_minutes(field), minutes);
    }
    for record in 0..m725_protocol::KEYMAP_RECORDS {
        let code = DEFAULT_KEYMAP_CODES.get(record).copied().unwrap_or(0);
        assert_eq!(reset.keymap.code(record), Ok(code), "record {record}");
    }

    // A backup that is already factory-default is unchanged.
    let factory = factory_default_backup(&custom);
    assert_eq!(factory_default_backup(&factory), factory);
}

// ---- macro assignments, upload planning and library-aware labels ----------

fn micro(name: &str) -> Macro {
    Macro {
        guid: format!("guid_{name}"),
        name: name.into(),
        events: vec![
            MacroEvent::key(100, 0x04, true),
            MacroEvent::key(0, 0x04, false),
        ],
    }
}

fn macro_library() -> Vec<Macro> {
    let mut second = micro("macro_2");
    second.events = vec![
        MacroEvent::key(250, 0x05, true),
        MacroEvent::key(30, 0x05, false),
    ];
    vec![micro("macro_1"), second]
}

#[test]
fn set_macro_assignment_encodes_every_release_mode_and_only_touches_target() {
    let mut draft = Draft::new(&baseline_snapshot());
    assert!(!draft.has_macro_refs_in_target());
    draft.set_macro_assignment(3, 0, MacroRelease::Regular).unwrap();
    assert_eq!(draft.keymap().code(3), Ok(0x70_0000));
    assert!(draft.keymap_dirty());
    assert!(!draft.settings_dirty());
    assert!(draft.has_macro_refs_in_target());
    assert_eq!(draft.macro_usage(0), vec![(3, MacroRelease::Regular)]);
    assert!(draft.macro_usage(1).is_empty());

    for (release, code) in [
        (MacroRelease::ReleaseStop, 0x70_0001),
        (MacroRelease::PressDown, 0x70_0002),
        (MacroRelease::ReleaseImmediately, 0x70_0003),
        (MacroRelease::Repeat(255), 0x71_00FF),
    ] {
        draft.set_macro_assignment(3, 0, release).unwrap();
        assert_eq!(draft.keymap().code(3), Ok(code));
        assert_eq!(draft.macro_usage(0), vec![(3, release)]);
    }
    draft.set_macro_assignment(4, 1, MacroRelease::Repeat(7)).unwrap();
    assert_eq!(draft.keymap().code(4), Ok(0x71_0107));
    assert_eq!(
        draft.macro_usage(1),
        vec![(4, MacroRelease::Repeat(7))]
    );

    // Invalid arguments are refused without touching the draft.
    assert!(draft.set_macro_assignment(KEYMAP_RECORDS, 0, MacroRelease::Regular).is_err());
    assert!(draft.set_macro_assignment(3, 0, MacroRelease::Repeat(0)).is_err());
    assert_eq!(draft.keymap().code(3), Ok(0x71_00FF));

    // The generic code paths never produce macro codes.
    assert!(draft.set_key(3, 0x70_0000).is_err());
    // Assigning the factory default back clears the pending key-map change.
    draft.set_macro_assignment(3, 0, MacroRelease::Regular).unwrap();
    draft.set_macro_assignment(4, 1, MacroRelease::Regular).unwrap();
    draft.set_key(3, DEFAULT_KEYMAP_CODES[3]).unwrap();
    draft.set_key(4, DEFAULT_KEYMAP_CODES[4]).unwrap();
    assert!(!draft.keymap_dirty());
    assert!(!draft.has_macro_refs_in_target());
}

#[test]
fn apply_macro_deleted_resets_matching_records_and_shifts_higher_indices() {
    // Unsupported `70`/`71` shapes and unknown codes are preserved as read.
    let mut snapshot = baseline_snapshot();
    snapshot.keymap.set_code(7, 0x70_0004).unwrap();
    snapshot.keymap.set_code(9, 0xAB_1234).unwrap();
    let mut draft = Draft::new(&snapshot);
    draft.set_macro_assignment(3, 10, MacroRelease::Regular).unwrap();
    draft.set_macro_assignment(4, 2, MacroRelease::Repeat(5)).unwrap();
    draft.set_macro_assignment(5, 1, MacroRelease::ReleaseStop).unwrap();
    draft.set_macro_assignment(6, 0, MacroRelease::PressDown).unwrap();
    draft.set_macro_assignment(8, 2, MacroRelease::ReleaseImmediately).unwrap();
    draft.set_macro_assignment(35, 3, MacroRelease::PressDown).unwrap();
    draft.set_macro_assignment(40, 12, MacroRelease::Regular).unwrap();

    let reset = draft.apply_macro_deleted(2);
    assert_eq!(reset, 2);
    // Records that used the deleted macro fall back to their factory default.
    assert_eq!(draft.keymap().code(4), Ok(DEFAULT_KEYMAP_CODES[4]));
    assert_eq!(draft.keymap().code(8), Ok(0));
    // Higher indices shift down by one, keeping their release mode.
    assert_eq!(draft.keymap().code(3), Ok(0x70_0900));
    assert_eq!(draft.keymap().code(35), Ok(0x70_0202));
    assert_eq!(draft.keymap().code(40), Ok(0x70_0B00));
    // Lower indices, unsupported shapes and unknown codes are untouched.
    assert_eq!(draft.keymap().code(5), Ok(0x70_0101));
    assert_eq!(draft.keymap().code(6), Ok(0x70_0002));
    assert_eq!(draft.keymap().code(7), Ok(0x70_0004));
    assert_eq!(draft.keymap().code(9), Ok(0xAB_1234));
    assert_eq!(draft.macro_usage(9), vec![(3, MacroRelease::Regular)]);
    assert_eq!(draft.macro_usage(2), vec![(35, MacroRelease::PressDown)]);
    assert!(draft.macro_usage(12).is_empty());

    // Deleting index 0 resets the matching record to its factory default,
    // including the unknown factory code held by record 6.
    let mut draft = Draft::new(&baseline_snapshot());
    draft.set_macro_assignment(6, 0, MacroRelease::Regular).unwrap();
    draft.set_macro_assignment(8, 0, MacroRelease::Regular).unwrap();
    draft.set_macro_assignment(3, 1, MacroRelease::Regular).unwrap();
    let reset = draft.apply_macro_deleted(0);
    assert_eq!(reset, 2);
    assert_eq!(draft.keymap().code(6), Ok(DEFAULT_KEYMAP_CODES[6]));
    assert_eq!(draft.keymap().code(8), Ok(0));
    assert_eq!(draft.keymap().code(3), Ok(0x70_0000));
}

#[test]
fn macro_upload_pending_requires_both_a_payload_change_and_a_valid_reference() {
    let lib_a = macro_library();
    let mut renamed = lib_a.clone();
    renamed[0].name = "renamed".into();
    let mut edited = lib_a.clone();
    edited[1].events.push(MacroEvent::mouse(5, 1, true));
    let mut reordered = lib_a.clone();
    reordered.reverse();

    let mut draft = Draft::new(&baseline_snapshot());
    // Unassigned library edits are never pending.
    assert!(!draft.macro_upload_pending(&edited, &lib_a));
    draft.set_macro_assignment(3, 0, MacroRelease::Regular).unwrap();
    // Renaming does not change the wire payload; editing or reordering does.
    assert!(!draft.macro_upload_pending(&renamed, &lib_a));
    assert!(draft.macro_upload_pending(&edited, &lib_a));
    assert!(draft.macro_upload_pending(&reordered, &lib_a));
    assert!(!draft.macro_upload_pending(&lib_a, &lib_a));
    // Removing the last assignment drops the pending upload.
    draft.set_key(3, DEFAULT_KEYMAP_CODES[3]).unwrap();
    assert!(!draft.has_macro_refs_in_target());
    assert!(!draft.macro_upload_pending(&edited, &lib_a));
}

#[test]
fn plan_macro_upload_follows_the_apply_rules() {
    let lib_a = macro_library();
    let mut lib_b = lib_a.clone();
    lib_b.push(micro("macro_3"));

    // No key-map write, no pending upload -> nothing.
    let mut clean = Draft::new(&baseline_snapshot());
    assert_eq!(clean.plan_macro_upload(&lib_a, &lib_a), Ok(None));
    assert_eq!(clean.plan_macro_upload(&lib_b, &lib_a), Ok(None));

    // Assigning a macro writes the key map, so the whole library is attached
    // even when it did not change.
    clean.set_macro_assignment(3, 1, MacroRelease::ReleaseStop).unwrap();
    assert_eq!(
        clean.plan_macro_upload(&lib_a, &lib_a),
        Ok(Some(build_macro_payload(&lib_a).unwrap()))
    );
    assert_eq!(
        clean.plan_macro_upload(&lib_b, &lib_a),
        Ok(Some(build_macro_payload(&lib_b).unwrap()))
    );

    // Removing the last macro assignment writes only the key map.
    clean.set_key(3, DEFAULT_KEYMAP_CODES[3]).unwrap();
    assert_eq!(clean.plan_macro_upload(&lib_b, &lib_a), Ok(None));

    // A reference to a missing macro refuses the apply and names the record.
    clean.set_macro_assignment(3, 2, MacroRelease::Regular).unwrap();
    let err = clean.plan_macro_upload(&lib_a, &lib_a).unwrap_err();
    assert!(err.contains("Button 3 (Forward side button)"), "{err}");
    assert!(err.contains("macro #2"), "{err}");
    assert!(err.contains("not in the local macro library"), "{err}");
    assert_eq!(
        clean.plan_macro_upload(&lib_b, &lib_a),
        Ok(Some(build_macro_payload(&lib_b).unwrap()))
    );

    // A library that cannot be uploaded (empty, or over the 512-byte cap)
    // refuses an apply that needs it, and does not offer a pending upload.
    let mut only = Draft::new(&baseline_snapshot());
    only.set_macro_assignment(3, 0, MacroRelease::Regular).unwrap();
    let err = only.plan_macro_upload(&[], &lib_a).unwrap_err();
    assert!(err.contains("Button 3 (Forward side button)"), "{err}");
    assert!(err.contains("macro #0"), "{err}");
    assert!(err.contains("not in the local macro library"), "{err}");
    // A pure pending upload with an empty or oversized library is refused
    // with the payload size error instead (key map is not being written).
    let mut assigned = baseline_snapshot();
    assigned.keymap.set_code(3, 0x70_0000).unwrap();
    let pending_only = Draft::new(&assigned);
    let err = pending_only.plan_macro_upload(&[], &lib_a).unwrap_err();
    assert!(err.contains("Cannot upload the macro list"), "{err}");
    let mut big = lib_a.clone();
    for i in 0..40 {
        big.push(Macro {
            guid: format!("g{i}"),
            name: format!("big{i}"),
            events: vec![MacroEvent::key(100, 0x04, true); 2],
        });
    }
    let err = only.plan_macro_upload(&big, &lib_a).unwrap_err();
    assert!(err.contains("512"), "{err}");
    let err = pending_only.plan_macro_upload(&big, &lib_a).unwrap_err();
    assert!(err.contains("Cannot upload the macro list"), "{err}");
    assert!(err.contains("512"), "{err}");
    assert!(only.macro_upload_pending(&big, &lib_a));
    assert!(only.macro_upload_pending(&[], &lib_a));

    // Unsupported `70`/`71` shapes are preserved on read but refuse an apply
    // that writes the key map; untouched when only a macro upload is pending.
    let mut snapshot = baseline_snapshot();
    snapshot.keymap.set_code(3, 0x70_0000).unwrap();
    let mut base_draft = Draft::new(&snapshot);
    assert_eq!(
        base_draft.plan_macro_upload(&lib_a, &lib_a),
        Ok(None),
        "no key-map write and no pending upload -> no upload, no refusal"
    );
    base_draft.set_macro_assignment(5, 1, MacroRelease::Regular).unwrap();
    assert_eq!(
        base_draft.plan_macro_upload(&lib_b, &lib_a),
        Ok(Some(build_macro_payload(&lib_b).unwrap()))
    );
    // Only a pending upload (library changed, key map untouched): uses the
    // current library, no key-map write.
    assert!(base_draft.macro_upload_pending(&lib_b, &lib_a));
    let mut pending_snapshot = baseline_snapshot();
    pending_snapshot.keymap.set_code(3, 0x70_0000).unwrap();
    let pending = Draft::new(&pending_snapshot);
    assert!(!pending.keymap_written());
    assert_eq!(
        pending.plan_macro_upload(&lib_b, &lib_a),
        Ok(Some(build_macro_payload(&lib_b).unwrap()))
    );
    assert_eq!(pending.plan_macro_upload(&lib_a, &lib_a), Ok(None));

    // Writing the key map for any other reason with an unsupported macro
    // shape present refuses and names the record and code.
    let mut bad_snapshot = baseline_snapshot();
    bad_snapshot.keymap.set_code(3, 0x70_0004).unwrap();
    let mut bad = Draft::new(&bad_snapshot);
    bad.set_key(5, 0x13_0100).unwrap();
    let err = bad.plan_macro_upload(&lib_a, &lib_a).unwrap_err();
    assert!(err.contains("Button 3 (Forward side button)"), "{err}");
    assert!(err.contains("0x700004"), "{err}");
    assert!(err.contains("unsupported macro code"), "{err}");

    // A pending library change alone is blocked when the draft holds an
    // unresolved reference? Only when the key map is written: for a pure
    // pending upload with a missing ref in the untouched base, the upload
    // still carries the library; the missing ref only matters on key-map write.
    let mut missing_snapshot = baseline_snapshot();
    missing_snapshot.keymap.set_code(3, 0x70_0500).unwrap();
    let mut missing = Draft::new(&missing_snapshot);
    assert_eq!(
        missing.plan_macro_upload(&lib_b, &lib_a),
        Ok(Some(build_macro_payload(&lib_b).unwrap()))
    );
    missing.set_key(5, 0x13_0100).unwrap();
    let err = missing.plan_macro_upload(&lib_b, &lib_a).unwrap_err();
    assert!(err.contains("Button 3 (Forward side button)"), "{err}");
    assert!(err.contains("macro #5"), "{err}");
}

#[test]
fn review_and_labels_resolve_macro_references_against_the_library() {
    let lib = macro_library();

    // Non-library helpers keep their old behaviour for old call sites.
    assert_eq!(key_action_display(0x70_0000), "Unknown");
    assert_eq!(key_action_change_label(0x70_0000), "0x700000 (unknown)");

    // Library-aware display labels.
    assert_eq!(key_action_display_with_library(0, &lib), "Unassigned");
    assert_eq!(
        key_action_display_with_library(0x70_0000, &lib),
        "Macro macro_1 · Regular"
    );
    assert_eq!(
        key_action_display_with_library(0x70_0101, &lib),
        "Macro macro_2 · Release Stop"
    );
    assert_eq!(
        key_action_display_with_library(0x70_0002, &lib),
        "Macro macro_1 · Press Down"
    );
    assert_eq!(
        key_action_display_with_library(0x70_0003, &lib),
        "Macro macro_1 · Release Immediately"
    );
    assert_eq!(
        key_action_display_with_library(0x71_0005, &lib),
        "Macro macro_1 · 5 times"
    );
    assert_eq!(
        key_action_display_with_library(0x70_0900, &lib),
        "Macro #9 Regular (not in library)"
    );
    assert_eq!(key_action_display_with_library(0x70_0004, &lib), "Unknown");
    assert_eq!(key_action_display_with_library(0x101000, &lib), "Forward");
    assert_eq!(key_action_change_label_with_library(0, &lib), "Empty");
    assert_eq!(
        key_action_change_label_with_library(0x70_0001, &lib),
        "Macro macro_1 · Release Stop"
    );
    assert_eq!(
        key_action_change_label_with_library(0x70_0900, &lib),
        "Macro #9 Regular (not in library)"
    );
    assert_eq!(
        key_action_change_label_with_library(0x70_0004, &lib),
        "0x700004 (unknown)"
    );
    assert_eq!(
        key_action_change_label_with_library(0x101000, &lib),
        "Forward"
    );

    // Review lines use the library-aware labels; the library-less review
    // still reports the same change with `(not in library)`.
    let mut draft = Draft::new(&baseline_snapshot());
    draft.set_macro_assignment(3, 0, MacroRelease::Regular).unwrap();
    draft.set_macro_assignment(5, 1, MacroRelease::Repeat(3)).unwrap();
    let review = draft.review_with_library(&lib);
    let texts: Vec<String> = review.changes.iter().map(|c| c.text.clone()).collect();
    assert_eq!(texts.len(), 2, "{texts:?}");
    assert!(
        texts[0].contains("Forward → Macro macro_1 · Regular"),
        "{}",
        texts[0]
    );
    assert!(
        texts[1].contains("→ Macro macro_2 · 3 times"),
        "{}",
        texts[1]
    );
    assert!(texts.iter().all(|t| !t.contains("experimental") && !t.contains("live-tested")));
    let plain = draft.review();
    let plain_texts: Vec<String> = plain.changes.iter().map(|c| c.text.clone()).collect();
    assert!(
        plain_texts[0].contains("Macro #0 Regular (not in library)"),
        "{}",
        plain_texts[0]
    );
    // Renaming changes only local data and never shows up as a key-map change.
    let mut renamed = lib.clone();
    renamed[0].name = "renamed".into();
    let after_rename = draft.review_with_library(&renamed);
    assert!(after_rename.changes[0].text.contains("Macro renamed · Regular"));
}

#[test]
fn macro_payload_changed_compares_wire_payloads_not_names() {
    let lib = macro_library();
    let mut renamed = lib.clone();
    renamed[0].name = "completely_different".into();
    renamed[1].guid = "other_guid".into();
    assert!(!macro_payload_changed(&renamed, &lib));

    let mut edited = lib.clone();
    edited[0].events[0].delay_ms += 1;
    assert!(macro_payload_changed(&edited, &lib));

    let mut reordered = lib.clone();
    reordered.reverse();
    assert!(macro_payload_changed(&reordered, &lib));

    let mut fewer = lib.clone();
    fewer.pop();
    assert!(macro_payload_changed(&fewer, &lib));
    assert!(macro_payload_changed(&[], &lib));
    assert!(!macro_payload_changed(&[], &[]));
    assert!(!macro_payload_changed(&lib, &lib.clone()));
    assert!(!macro_payload_changed(&lib, &lib));
}
