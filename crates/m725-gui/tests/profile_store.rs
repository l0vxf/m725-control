//! TDD tests for named local profiles in the GUI.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use m725_cli::Backup;
use m725_gui::profile_store::{
    copy_profile, default_export_path, delete_profile, export_file_stem, export_profile_json,
    import_profile_file, list_profiles, parse_exported_profile, profile_name_from_text, profile_text,
    profiles_dir_under, read_profile, rename_profile, reset_profile_to_defaults, save_profile,
    validate_profile_name, write_export_file,
};
use m725_protocol::settings::PRESET_COUNT;
use m725_protocol::{Debounce, PollingRate, SleepField};

static NEXT_ID: AtomicU32 = AtomicU32::new(0);

fn temp_dir(label: &str) -> PathBuf {
    let id = NEXT_ID.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("m725-gui-profile-test-{}-{label}-{id}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn baseline() -> Backup {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../captures/live-backup-2026-12-25.txt");
    let text = std::fs::read_to_string(path).expect("baseline backup must exist");
    Backup::from_text(&text).expect("baseline backup must parse")
}

fn at(unix_secs: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(unix_secs)
}

#[test]
fn validate_profile_name_trims_and_rejects_bad_input() {
    assert_eq!(validate_profile_name("  Gaming  "), Ok("Gaming".to_string()));
    assert_eq!(validate_profile_name(&"x".repeat(40)), Ok("x".repeat(40)));
    assert!(validate_profile_name("").is_err());
    assert!(validate_profile_name("   ").is_err());
    assert!(validate_profile_name(&"x".repeat(41)).is_err());
    assert!(validate_profile_name("Bad\nName").is_err());
    assert!(validate_profile_name("Bad\tName").is_err());
    assert_eq!(
        validate_profile_name("Préférence 2"),
        Ok("Préférence 2".to_string())
    );
    // Original app's special-character refusal (names also feed export file names).
    for bad in [
        "Bad<Name", "Bad>Name", "Bad:Name", "Bad\"Name", "Bad/Name", "Bad\\Name", "Bad|Name",
        "Bad?Name", "Bad#Name", "Bad%Name", "Bad&Name", "Bad*Name", "Bad=Name",
    ] {
        let err = validate_profile_name(bad).unwrap_err();
        assert!(err.contains("cannot contain"), "{bad:?}: {err}");
    }
    // Ordinary punctuation and spaces stay allowed.
    assert_eq!(
        validate_profile_name("Work (home) - v2.1!"),
        Ok("Work (home) - v2.1!".to_string())
    );
}

#[test]
fn profile_text_round_trips_and_stores_name_comment() {
    let base = baseline();
    let text = profile_text(&base, "Gaming");
    assert_eq!(text.lines().nth(1), Some("# profile: Gaming"));
    assert_eq!(Backup::from_text(&text).unwrap(), base);
    assert_eq!(profile_name_from_text(&text), Some("Gaming".to_string()));
    assert_eq!(profile_name_from_text(&base.to_text()), None);
}

#[test]
fn save_profile_writes_file_and_lists_newest_first() {
    let dir = temp_dir("order");
    let base = baseline();

    let work = save_profile(&dir, &base, "Work", at(1_700_000_000)).unwrap();
    let gaming = save_profile(&dir, &base, "Gaming", at(1_700_000_100)).unwrap();

    assert_eq!(
        work.path.file_name().unwrap().to_str().unwrap(),
        "profile-20231114-221320Z.txt"
    );
    assert_eq!(
        gaming.path.file_name().unwrap().to_str().unwrap(),
        "profile-20231114-221500Z.txt"
    );
    assert_eq!(work.name, "Work");
    assert_eq!(gaming.name, "Gaming");
    assert!(work.readable && gaming.readable);

    let entries = list_profiles(&dir).unwrap();
    assert_eq!(
        entries.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(),
        vec!["Gaming", "Work"]
    );
    assert_eq!(entries[0].summary, "500 Hz · Dpi3 active · 5/5 stages enabled");
    assert_eq!(entries[0].size_bytes, gaming.size_bytes);
    assert_eq!(entries[0].path, gaming.path);
    assert_eq!(entries[1].path, work.path);

    let (backup, name) = read_profile(&gaming.path).unwrap();
    assert_eq!(backup, base);
    assert_eq!(name, "Gaming");

    let text = std::fs::read_to_string(&work.path).unwrap();
    assert!(text.starts_with("# m725-cli backup v1"));
    assert_eq!(text.lines().nth(1), Some("# profile: Work"));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn save_profile_never_overwrites_same_second_saves() {
    let dir = temp_dir("collision");
    let first_backup = baseline();
    let mut second_backup = baseline();
    second_backup.settings.set_polling(PollingRate::Hz1000);

    let first = save_profile(&dir, &first_backup, "One", at(1_700_000_000)).unwrap();
    let second = save_profile(&dir, &second_backup, "Two", at(1_700_000_000)).unwrap();

    assert_ne!(first.path, second.path);
    assert_eq!(
        first.path.file_name().unwrap().to_str().unwrap(),
        "profile-20231114-221320Z.txt"
    );
    assert_eq!(
        second.path.file_name().unwrap().to_str().unwrap(),
        "profile-20231114-221320Z-1.txt"
    );
    assert!(first.path.exists() && second.path.exists());

    let (stored_first, _) = read_profile(&first.path).unwrap();
    let (stored_second, _) = read_profile(&second.path).unwrap();
    assert_eq!(stored_first.settings.polling(), Some(PollingRate::Hz500));
    assert_eq!(stored_second.settings.polling(), Some(PollingRate::Hz1000));
    assert_eq!(list_profiles(&dir).unwrap().len(), 2);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn save_profile_rejects_duplicate_name_case_insensitively() {
    let dir = temp_dir("duplicate");
    let base = baseline();
    save_profile(&dir, &base, "Gaming", at(1_700_000_000)).unwrap();

    assert!(save_profile(&dir, &base, "gaming", at(1_700_000_100)).is_err());
    assert!(save_profile(&dir, &base, " Gaming ", at(1_700_000_200)).is_err());

    let files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(files, vec!["profile-20231114-221320Z.txt"]);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn list_profiles_flags_unreadable_files() {
    let dir = temp_dir("unreadable");
    let base = baseline();
    let gaming = save_profile(&dir, &base, "Gaming", at(1_700_000_000)).unwrap();
    let broken = dir.join("profile-20231114-221500Z.txt");
    std::fs::write(&broken, "not a profile\n").unwrap();
    let legacy = dir.join("profile-20231114-221000Z.txt");
    std::fs::write(&legacy, base.to_text()).unwrap();

    let entries = list_profiles(&dir).unwrap();
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[0].path, broken);
    assert!(!entries[0].readable);
    assert_eq!(entries[0].name, "profile-20231114-221500Z");
    assert!(
        entries[0].summary.starts_with("Not a valid profile:"),
        "{}",
        entries[0].summary
    );
    assert_eq!(entries[1].path, gaming.path);
    assert!(entries[1].readable);
    assert_eq!(entries[1].name, "Gaming");
    assert_eq!(entries[2].path, legacy);
    assert!(entries[2].readable);
    assert_eq!(entries[2].name, "profile-20231114-221000Z");

    let err = read_profile(&broken).unwrap_err();
    assert!(err.contains("invalid profile"), "{err}");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn delete_profile_removes_only_target() {
    let dir = temp_dir("delete");
    let base = baseline();
    let one = save_profile(&dir, &base, "One", at(1_700_000_000)).unwrap();
    let two = save_profile(&dir, &base, "Two", at(1_700_000_100)).unwrap();

    delete_profile(&one.path).unwrap();
    assert!(!one.path.exists());
    assert!(two.path.exists());
    let entries = list_profiles(&dir).unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].name, "Two");

    let err = delete_profile(&one.path).unwrap_err();
    assert!(err.contains("could not delete profile"), "{err}");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn profiles_dir_under_appends_profiles() {
    assert_eq!(profiles_dir_under(Path::new("data")), Path::new("data").join("profiles"));
}

#[test]
fn rename_profile_rewrites_name_in_place_and_refuses_duplicates() {
    let dir = temp_dir("rename");
    let base = baseline();
    let one = save_profile(&dir, &base, "Gaming", at(1_700_000_000)).unwrap();
    let two = save_profile(&dir, &base, "Work", at(1_700_000_100)).unwrap();

    let (backup, new_name) = rename_profile(&one.path, "  Home  ").unwrap();
    assert_eq!(new_name, "Home");
    assert_eq!(backup, base);
    assert_eq!(one.path.file_name().unwrap().to_str().unwrap(), "profile-20231114-221320Z.txt");
    assert_eq!(
        std::fs::read_to_string(&one.path).unwrap().lines().nth(1),
        Some("# profile: Home")
    );
    assert_eq!(read_profile(&one.path).unwrap(), (base.clone(), "Home".to_string()));
    // The file keeps its timestamp and therefore its list order.
    let entries = list_profiles(&dir).unwrap();
    assert_eq!(
        entries.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(),
        vec!["Work", "Home"]
    );
    assert_eq!(entries[1].path, one.path);

    // Duplicate names (case-insensitive) are refused and leave the file alone.
    let err = rename_profile(&one.path, "work").unwrap_err();
    assert!(err.contains("already exists"), "{err}");
    assert_eq!(read_profile(&one.path).unwrap().1, "Home");

    // Same name is a no-op; a case-only change rewrites the stored name.
    assert_eq!(rename_profile(&one.path, "Home").unwrap(), (base.clone(), "Home".to_string()));
    assert_eq!(rename_profile(&one.path, "HOME").unwrap().1, "HOME");
    assert_eq!(read_profile(&one.path).unwrap().1, "HOME");

    // Invalid names and unreadable files are refused without writing.
    assert!(rename_profile(&one.path, "   ").is_err());
    assert!(rename_profile(&one.path, "Bad/Name").is_err());
    assert!(rename_profile(&one.path, "Bad:Name").is_err());
    assert_eq!(read_profile(&one.path).unwrap().1, "HOME");
    let broken = dir.join("profile-20231114-233000Z.txt");
    std::fs::write(&broken, "not a profile\n").unwrap();
    assert!(rename_profile(&broken, "Fixed").unwrap_err().contains("invalid profile"));
    assert_eq!(std::fs::read_to_string(&broken).unwrap(), "not a profile\n");
    assert_eq!(read_profile(&two.path).unwrap().1, "Work");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn copy_profile_duplicates_contents_under_a_new_name() {
    let dir = temp_dir("copy");
    let mut custom = baseline();
    custom.settings.set_polling(PollingRate::Hz1000);
    let source = save_profile(&dir, &custom, "Gaming", at(1_700_000_000)).unwrap();

    let copy = copy_profile(&dir, &source.path, "Gaming copy", at(1_700_000_100)).unwrap();
    assert_eq!(copy.name, "Gaming copy");
    assert_ne!(copy.path, source.path);
    assert_eq!(copy.summary, source.summary);
    assert_eq!(read_profile(&copy.path).unwrap(), (custom.clone(), "Gaming copy".to_string()));
    assert_eq!(read_profile(&source.path).unwrap(), (custom, "Gaming".to_string()));
    assert_eq!(
        list_profiles(&dir).unwrap().iter().map(|e| e.name.as_str()).collect::<Vec<_>>(),
        vec!["Gaming copy", "Gaming"]
    );

    // Duplicate and invalid names are refused; missing sources are reported.
    assert!(copy_profile(&dir, &source.path, "gaming copy", at(1_700_000_200))
        .unwrap_err()
        .contains("already exists"));
    assert!(copy_profile(&dir, &source.path, "Bad:Name", at(1_700_000_200)).is_err());
    assert!(copy_profile(&dir, &dir.join("missing.txt"), "New", at(1_700_000_200)).is_err());
    assert_eq!(list_profiles(&dir).unwrap().len(), 2);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn reset_profile_to_defaults_rewrites_only_the_target() {
    let dir = temp_dir("reset");
    let mut custom = baseline();
    custom.settings.set_polling(PollingRate::Hz1000);
    custom.settings.set_debounce(Debounce::Ms12);
    custom.settings.set_active_preset(0).unwrap();
    for index in 0..PRESET_COUNT {
        custom.settings.set_preset_enabled(index, false).unwrap();
        custom.settings.set_preset_dpi(index, 1200).unwrap();
        custom.settings.set_preset_rgb(index, [10, 20, 30]).unwrap();
    }
    custom.settings.set_sleep_minutes(SleepField::BtLevel1, 10).unwrap();
    custom.settings.set_sleep_minutes(SleepField::G24Level2, 15).unwrap();
    custom.keymap.set_code(0, 0x30CD00).unwrap();
    custom.keymap.set_code(8, 0x200004).unwrap();
    let target = save_profile(&dir, &custom, "Tweaked", at(1_700_000_000)).unwrap();
    let other = save_profile(&dir, &custom, "Other", at(1_700_000_100)).unwrap();

    let (reset, name) = reset_profile_to_defaults(&target.path).unwrap();
    assert_eq!(name, "Tweaked");
    assert_eq!(reset, m725_gui::model::factory_default_backup(&custom));

    // Explicit factory values.
    let s = &reset.settings;
    assert_eq!(s.active_preset_index(), 2);
    assert_eq!(s.polling(), Some(PollingRate::Hz500));
    assert_eq!(s.debounce(), Some(Debounce::Ms8));
    assert_eq!(s.sleep_minutes(SleepField::BtLevel1), 3);
    assert_eq!(s.sleep_minutes(SleepField::BtLevel2), 10);
    assert_eq!(s.sleep_minutes(SleepField::G24Level1), 3);
    assert_eq!(s.sleep_minutes(SleepField::G24Level2), 10);
    for index in 0..PRESET_COUNT {
        let preset = s.preset(index).unwrap();
        assert_eq!(preset.enabled_raw, 1);
        assert_eq!(preset.dpi, Some(m725_gui::model::DEFAULT_PRESET_DPIS[index]));
        assert_eq!(preset.rgb, m725_gui::model::DEFAULT_PRESET_RGBS[index]);
    }
    assert_eq!(reset.keymap.code(0), Ok(0x100100));
    assert_eq!(reset.keymap.code(8), Ok(0));
    for record in 0..m725_protocol::KEYMAP_RECORDS {
        let expected = m725_gui::model::DEFAULT_KEYMAP_CODES.get(record).copied().unwrap_or(0);
        assert_eq!(reset.keymap.code(record), Ok(expected), "record {record}");
    }

    // Stored on disk under the same path, name and timestamp; summary updates.
    assert_eq!(read_profile(&target.path).unwrap(), (reset.clone(), "Tweaked".to_string()));
    let entries = list_profiles(&dir).unwrap();
    assert_eq!(entries[0].name, "Other");
    assert_eq!(entries[1].path, target.path);
    assert_eq!(entries[1].name, "Tweaked");
    assert_eq!(entries[1].summary, "500 Hz · Dpi3 active · 5/5 stages enabled");
    // The other profile keeps its custom values.
    assert_eq!(read_profile(&other.path).unwrap().0, custom);
    // Unreadable profiles are reported, not overwritten.
    let broken = dir.join("profile-20231114-233000Z.txt");
    std::fs::write(&broken, "not a profile\n").unwrap();
    assert!(reset_profile_to_defaults(&broken).unwrap_err().contains("invalid profile"));
    assert_eq!(std::fs::read_to_string(&broken).unwrap(), "not a profile\n");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn export_json_round_trips_and_import_saves_new_profiles() {
    let dir = temp_dir("export");
    let base = baseline();
    let out = dir.join("nested").join("Gaming.json");
    write_export_file(&out, &base, "Gaming", at(1_700_000_000)).unwrap();
    let text = std::fs::read_to_string(&out).unwrap();
    assert!(text.contains("\"format\": \"m725-control-profile\""), "{text}");
    assert!(text.contains("\"version\": 1"), "{text}");
    assert!(text.contains("\"name\": \"Gaming\""), "{text}");
    assert!(text.contains("\"exported\": \"2023-11-14 22:13:20 UTC\""), "{text}");
    assert!(text.contains("\"summary\": \"500 Hz · Dpi3 active · 5/5 stages enabled\""), "{text}");
    assert!(text.contains("\"backup_v1\": \"# m725-cli backup v1"), "{text}");
    assert_eq!(parse_exported_profile(&text).unwrap(), (base.clone(), "Gaming".to_string()));

    // Existing files are never overwritten.
    let err = write_export_file(&out, &base, "Gaming", at(1_700_000_000)).unwrap_err();
    assert!(err.contains("already exists") && err.contains("Gaming.json"), "{err}");
    assert_eq!(std::fs::read_to_string(&out).unwrap(), text);

    // Import into an empty profiles folder creates a timestamped profile file.
    let profiles = dir.join("profiles");
    let imported = import_profile_file(&profiles, &out, None, at(1_700_000_500)).unwrap();
    assert_eq!(imported.name, "Gaming");
    assert_eq!(imported.summary, "500 Hz · Dpi3 active · 5/5 stages enabled");
    assert_eq!(
        imported.path.file_name().unwrap().to_str().unwrap(),
        "profile-20231114-222140Z.txt"
    );
    assert_eq!(read_profile(&imported.path).unwrap(), (base.clone(), "Gaming".to_string()));

    // Importing the same file again refuses the duplicate name.
    let err = import_profile_file(&profiles, &out, None, at(1_700_000_600)).unwrap_err();
    assert!(err.contains("already exists"), "{err}");

    // "Save as" overrides the name stored in the file.
    let renamed = import_profile_file(&profiles, &out, Some("  Imported  "), at(1_700_000_700)).unwrap();
    assert_eq!(renamed.name, "Imported");
    assert_eq!(read_profile(&renamed.path).unwrap(), (base.clone(), "Imported".to_string()));
    assert!(import_profile_file(&profiles, &out, Some("Bad/Name"), at(1_700_000_800)).is_err());
    assert!(import_profile_file(&profiles, &dir.join("missing.json"), None, at(1_700_000_800))
        .unwrap_err()
        .contains("could not read profile file"));
    assert_eq!(list_profiles(&profiles).unwrap().len(), 2);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn import_accepts_plain_backup_and_profile_text() {
    let dir = temp_dir("import-text");
    let base = baseline();
    let incoming = dir.join("incoming");
    std::fs::create_dir_all(&incoming).unwrap();
    let profiles = dir.join("profiles");

    // A bare v1 backup has no profile-name comment, so "Save as" is required.
    let plain = incoming.join("backup.txt");
    std::fs::write(&plain, base.to_text()).unwrap();
    let err = import_profile_file(&profiles, &plain, None, at(1_700_000_000)).unwrap_err();
    assert!(err.contains("Save as"), "{err}");
    let imported = import_profile_file(&profiles, &plain, Some("From Text"), at(1_700_000_010)).unwrap();
    assert_eq!(imported.name, "From Text");
    assert_eq!(read_profile(&imported.path).unwrap(), (base.clone(), "From Text".to_string()));

    // A .txt profile keeps its "# profile:" name.
    let legacy = incoming.join("legacy.txt");
    std::fs::write(&legacy, profile_text(&base, "Legacy")).unwrap();
    let imported = import_profile_file(&profiles, &legacy, None, at(1_700_000_020)).unwrap();
    assert_eq!(imported.name, "Legacy");
    assert_eq!(list_profiles(&profiles).unwrap().len(), 2);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn export_json_escapes_strings_and_stays_readable_utf8() {
    let base = baseline();
    let name = "Line\nTab\tQuote\"Back\\slash\u{0001}Café";
    let text = export_profile_json(&base, name, at(1_700_000_000));
    assert!(text.contains("\\n"), "{text}");
    assert!(text.contains("\\t"), "{text}");
    assert!(text.contains("\\\""), "{text}");
    assert!(text.contains("\\\\"), "{text}");
    assert!(text.contains("\\u0001"), "{text}");
    assert_eq!(parse_exported_profile(&text).unwrap(), (base.clone(), name.to_string()));

    // Non-ASCII names are written as readable UTF-8.
    let text = export_profile_json(&base, "Préférence 2", at(1_700_000_000));
    assert!(text.contains("\"Préférence 2\""), "{text}");
    assert_eq!(parse_exported_profile(&text).unwrap().1, "Préférence 2");

    // \u escapes (including a surrogate pair) and whitespace variations parse.
    let text = export_profile_json(&base, "x", at(1_700_000_000)).replace(
        "\"name\": \"x\"",
        "\"name\" : \"Caf\\u00e9 \\ud83d\\ude00\"",
    );
    assert_eq!(parse_exported_profile(&text).unwrap().1, "Café 😀");
    let compact = format!(
        "{{\"version\":1,\"format\":\"m725-control-profile\",\"backup_v1\":{}}}",
        {
            let exported = export_profile_json(&base, "x", at(1_700_000_000));
            let lines: Vec<&str> = exported.lines().collect();
            let backup_line = lines.iter().find(|l| l.trim_start().starts_with("\"backup_v1\"")).unwrap();
            backup_line.trim().trim_start_matches("\"backup_v1\": ").trim_end_matches(',').to_string()
        }
    );
    let (backup, name) = parse_exported_profile(&compact).unwrap();
    assert_eq!(backup, base);
    assert_eq!(name, "");
}

#[test]
fn parse_exported_profile_rejects_bad_files() {
    let err = parse_exported_profile("").unwrap_err();
    assert!(err.contains("empty"), "{err}");
    let err = parse_exported_profile("{\"format\":\"other\",\"version\":1}").unwrap_err();
    assert!(err.contains("not an M725 Control profile export"), "{err}");
    let err = parse_exported_profile("{\"format\":\"m725-control-profile\",\"version\":2}").unwrap_err();
    assert!(err.contains("Unsupported profile export version 2"), "{err}");
    let err = parse_exported_profile("{\"format\":\"m725-control-profile\"}").unwrap_err();
    assert!(err.contains("version"), "{err}");
    let err = parse_exported_profile("{\"format\":\"m725-control-profile\",\"version\":1}").unwrap_err();
    assert!(err.contains("backup_v1"), "{err}");
    let err = parse_exported_profile(
        "{\"format\":\"m725-control-profile\",\"version\":1,\"backup_v1\":\"nope\"}",
    )
    .unwrap_err();
    assert!(err.contains("exported backup is not valid"), "{err}");
    let err = parse_exported_profile("{not json").unwrap_err();
    assert!(err.contains("Not valid JSON"), "{err}");
    let err = parse_exported_profile(
        "{\"format\":\"m725-control-profile\",\"version\":1,\"name\":5}",
    )
    .unwrap_err();
    assert!(err.contains("name"), "{err}");
    let err = parse_exported_profile("random text").unwrap_err();
    assert!(err.contains("Not a profile export"), "{err}");
    // No files are created by a failed import.
    let dir = temp_dir("bad-import");
    let bad = dir.join("bad.json");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(&bad, "{\"format\":\"other\"}").unwrap();
    assert!(import_profile_file(&dir.join("profiles"), &bad, None, at(1_700_000_000)).is_err());
    assert!(!dir.join("profiles").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn export_file_stem_and_default_path_are_safe() {
    assert_eq!(export_file_stem("Gaming"), "Gaming");
    assert_eq!(export_file_stem("  My  Profile!! "), "My-Profile");
    assert_eq!(export_file_stem("a/b\\c:d"), "a-b-c-d");
    assert_eq!(export_file_stem("Préférence 2"), "Préférence-2");
    assert_eq!(export_file_stem("???"), "profile");
    assert_eq!(export_file_stem(""), "profile");
    assert_eq!(export_file_stem("-dash-"), "dash");
    assert_eq!(export_file_stem(&"x".repeat(100)).chars().count(), 60);
    assert_eq!(
        default_export_path(Path::new("data/profiles"), "Gaming"),
        Path::new("data").join("exports").join("Gaming.json")
    );
    assert_eq!(
        default_export_path(Path::new("profiles"), "My Profile"),
        Path::new("exports").join("My-Profile.json")
    );
}
