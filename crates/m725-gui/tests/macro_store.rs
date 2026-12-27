//! TDD tests for the GUI's local macro library (`macro_store`).

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use m725_gui::macro_store::{
    default_export_path, exports_dir, fresh_guid, import_macro, import_macro_file, library_path,
    load_library, macro_export_file_stem, macros_dir_under, new_guid, save_library, step_count_label,
    suggest_macro_name, total_events, unique_import_name, validate_library, validate_macro_name,
    write_export_file, MACRO_MAX_COUNT, MACRO_MAX_NAME_CHARS,
};
use m725_protocol::{
    build_macro_payload, format_mac_file, parse_mac_object, Macro, MacroEvent,
};

static NEXT_ID: AtomicU32 = AtomicU32::new(0);

fn temp_dir(label: &str) -> PathBuf {
    let id = NEXT_ID.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("m725-gui-macro-test-{}-{label}-{id}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn at(unix_secs: u64, millis: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(unix_secs) + Duration::from_millis(millis)
}

fn mac(name: &str, events: Vec<MacroEvent>) -> Macro {
    Macro { guid: format!("guid_{name}"), name: name.into(), events }
}

fn abc_macro(name: &str) -> Macro {
    mac(
        name,
        vec![
            MacroEvent::key(453, 0x04, true),
            MacroEvent::key(0, 0x04, false),
            MacroEvent::key(125, 0x05, true),
            MacroEvent::key(1031, 0x05, false),
        ],
    )
}

#[test]
fn layout_helpers_point_at_our_own_folders() {
    let base = PathBuf::from("data-root");
    let dir = macros_dir_under(&base);
    assert_eq!(dir, base.join("macros"));
    assert_eq!(library_path(&dir), base.join("macros").join("macros.json"));
    assert_eq!(exports_dir(&dir), base.join("exports").join("macros"));
    assert_eq!(
        default_export_path(&dir, "macro_1"),
        base.join("exports").join("macros").join("macro_1.mac")
    );
}

#[test]
fn missing_file_is_an_empty_library_and_save_round_trips_atomically() {
    let base = temp_dir("roundtrip");
    let dir = macros_dir_under(&base);
    assert_eq!(load_library(&dir), Ok(None));

    let lib = vec![abc_macro("macro_1"), mac("clicks", vec![MacroEvent::mouse(109, 1, true), MacroEvent::mouse(0, 2, false)])];
    save_library(&dir, &lib).unwrap();
    assert_eq!(load_library(&dir), Ok(Some(lib.clone())));
    // The file sits at <dir>/macros.json and is the documented format.
    let text = std::fs::read_to_string(library_path(&dir)).unwrap();
    assert!(text.contains("\"Format\": \"m725-control-macros\""));
    assert!(text.contains("\"Version\": 1"));
    assert!(text.contains("\"MacroName\": \"macro_1\""));
    // No temp file is left behind.
    let leftovers: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n != "macros.json")
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");

    // Overwriting an existing library replaces it atomically.
    let smaller = vec![abc_macro("renamed")];
    save_library(&dir, &smaller).unwrap();
    assert_eq!(load_library(&dir), Ok(Some(smaller)));

    // Saving an empty library is valid (deleting the last macro persists []).
    save_library(&dir, &[]).unwrap();
    assert_eq!(load_library(&dir), Ok(Some(Vec::new())));
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn corrupt_or_unsupported_library_is_reported_and_never_rewritten() {
    let base = temp_dir("corrupt");
    let dir = macros_dir_under(&base);
    std::fs::create_dir_all(&dir).unwrap();
    let path = library_path(&dir);

    for (content, needle) in [
        ("not json at all".to_string(), "not valid"),
        (r#"{"Format":"other","Version":1,"Macros":[]}"#.to_string(), "format"),
        (r#"{"Format":"m725-control-macros","Version":9,"Macros":[]}"#.to_string(), "version 9"),
        (r#"{"Format":"m725-control-macros","Version":1,"Macros":[{"Guid":"g","MacroName":"has spaces ","Events":[{"Action":"down","Button":4,"Delay":"0","Type":10}]}]}"#.to_string(), "leading or trailing spaces"),
        (r#"{"Format":"m725-control-macros","Version":1,"Macros":[{"Guid":"g","MacroName":"this_name_is_too_long","Events":[{"Action":"down","Button":4,"Delay":"0","Type":10}]}]}"#.to_string(), "longer than 10"),
        (r#"{"Format":"m725-control-macros","Version":1,"Macros":[{"Guid":"g","MacroName":"same","Events":[{"Action":"down","Button":4,"Delay":"0","Type":10}]},{"Guid":"h","MacroName":"SAME","Events":[{"Action":"down","Button":4,"Delay":"0","Type":10}]}]}"#.to_string(), "unique"),
        (r#"{"Format":"m725-control-macros","Version":1,"Macros":[{"Guid":"g","MacroName":"","Events":[{"Action":"down","Button":4,"Delay":"0","Type":10}]}]}"#.to_string(), "empty"),
        (r#"{"Format":"m725-control-macros","Version":1,"Macros":[{"Guid":"g","MacroName":"x","Events":[]}]}"#.to_string(), "no steps"),
    ] {
        std::fs::write(&path, &content).unwrap();
        let err = load_library(&dir).unwrap_err();
        assert!(err.contains(needle), "{content} -> {err}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), content, "load must not rewrite the file");
    }

    // Saving invalid in-memory data is refused and leaves the corrupt file untouched.
    let bad_lib = vec![mac("has spaces ", vec![MacroEvent::key(0, 4, true)])];
    assert!(save_library(&dir, &bad_lib).unwrap_err().contains("Could not save"));
    assert_eq!(std::fs::read_to_string(&path).unwrap().contains("not"), false);

    // Duplicate names (case-insensitive), empty step lists and >255 macros are refused by validate_library.
    let dup = vec![mac("Same", vec![MacroEvent::key(0, 4, true)]), mac("SAME", vec![MacroEvent::key(0, 4, true)])];
    assert!(validate_library(&dup).unwrap_err().contains("unique"));
    let empty_steps = vec![mac("ok", vec![])];
    assert!(validate_library(&empty_steps).unwrap_err().contains("no steps"));
    let too_many: Vec<Macro> = (0..=MACRO_MAX_COUNT)
        .map(|i| mac(&format!("m{i}"), vec![MacroEvent::key(0, 4, true)]))
        .collect();
    assert!(validate_library(&too_many).unwrap_err().contains("at most 255"));
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn name_rules_follow_the_original_ten_character_limit() {
    let lib = vec![
        mac("macro_1", vec![MacroEvent::key(0, 4, true)]),
        mac("Gaming", vec![MacroEvent::key(0, 4, true)]),
    ];
    assert_eq!(validate_macro_name("  macro_2  ", &lib, None), Ok("macro_2".into()));
    assert_eq!(validate_macro_name("x", &lib, None), Ok("x".into()));
    assert_eq!(validate_macro_name("1234567890", &lib, None), Ok("1234567890".into()));
    assert!(validate_macro_name("", &lib, None).unwrap_err().contains("Enter"));
    assert!(validate_macro_name("   ", &lib, None).unwrap_err().contains("Enter"));
    assert!(validate_macro_name("12345678901", &lib, None).unwrap_err().contains("10 characters"));
    assert!(validate_macro_name("a\tb", &lib, None).unwrap_err().contains("control"));
    assert!(validate_macro_name("a\u{7f}b", &lib, None).unwrap_err().contains("control"));
    // Case-insensitive duplicate; renaming the same macro is allowed.
    assert!(validate_macro_name("MACRO_1", &lib, None).unwrap_err().contains("already exists"));
    assert!(validate_macro_name("gaming", &lib, None).unwrap_err().contains("already exists"));
    assert_eq!(validate_macro_name("gaming", &lib, Some(1)), Ok("gaming".into()));
    assert!(validate_macro_name("macro_1", &lib, Some(1)).unwrap_err().contains("already exists"));
    // Ten-character names count scalar values, not bytes.
    assert_eq!(validate_macro_name("éééééééééé", &lib, None), Ok("éééééééééé".into()));
    assert!(validate_macro_name("ééééééééééé", &lib, None).is_err());
    assert_eq!(MACRO_MAX_NAME_CHARS, 10);
}

#[test]
fn suggested_and_import_names_pick_the_smallest_free_name() {
    assert_eq!(suggest_macro_name(&[]), "macro_1");
    assert_eq!(suggest_macro_name(&[mac("macro_1", vec![MacroEvent::key(0, 4, true)])]), "macro_2");
    let lib = vec![
        mac("macro_1", vec![MacroEvent::key(0, 4, true)]),
        mac("MACRO_2", vec![MacroEvent::key(0, 4, true)]),
    ];
    assert_eq!(suggest_macro_name(&lib), "macro_3");

    // unique_import_name: free name kept, collision gets _2/_3, 10-char cap kept.
    let lib = vec![
        mac("macro_1", vec![MacroEvent::key(0, 4, true)]),
        mac("macro_1_2", vec![MacroEvent::key(0, 4, true)]),
        mac("LongName10", vec![MacroEvent::key(0, 4, true)]),
    ];
    assert_eq!(unique_import_name("fresh", &lib), "fresh");
    assert_eq!(unique_import_name("  fresh  ", &lib), "fresh");
    assert_eq!(unique_import_name("macro_1", &lib), "macro_1_3");
    assert_eq!(unique_import_name("LongName10", &lib), "LongName_2");
    assert_eq!(unique_import_name("", &lib), "macro_2");
    assert_eq!(unique_import_name("bad\tname", &lib), "badname");
    let long = unique_import_name("abcdefghij", &[mac("abcdefghij", vec![MacroEvent::key(0, 4, true)])]);
    assert_eq!(long, "abcdefgh_2");
    assert_eq!(long.chars().count(), 10);
}

#[test]
fn guids_follow_the_timestamp_shape_and_avoid_collisions() {
    // 2026-12-27 17:22:58.250 UTC
    let secs = 1_798_392_178u64;
    assert_eq!(new_guid(at(secs, 250)), "2026_12_27_17_22_58_250");
    let now = at(secs, 250);
    let lib = vec![Macro { guid: new_guid(now), name: "a".into(), events: vec![MacroEvent::key(0, 4, true)] }];
    let next = fresh_guid(&lib, now);
    assert_ne!(next, lib[0].guid);
    assert_eq!(next, "2026_12_27_17_22_58_251");
    assert_eq!(fresh_guid(&[], now), "2026_12_27_17_22_58_250");
}

#[test]
fn import_adds_a_macro_from_original_mac_json_with_unique_name_and_guid() {
    let now = at(1_798_392_178, 250);
    let observed = "{\r\n  \"Events\": [\r\n    {\r\n      \"Action\": \"down\",\r\n      \"Button\": 4,\r\n      \"Delay\": \"453\",\r\n      \"Type\": 10\r\n    },\r\n    {\r\n      \"Action\": \"up\",\r\n      \"Button\": 4,\r\n      \"Delay\": \"0\",\r\n      \"Type\": 10\r\n    }\r\n  ],\r\n  \"Guid\": \"2026_12_27_17_22_58_250\",\r\n  \"MacroName\": \"macro_1\",\r\n  \"Version\": 64\r\n}";
    let mut lib: Vec<Macro> = Vec::new();
    let idx = import_macro(&mut lib, observed, now).unwrap();
    assert_eq!(idx, 0);
    assert_eq!(lib[0].name, "macro_1");
    assert_eq!(lib[0].guid, "2026_12_27_17_22_58_250");
    assert_eq!(lib[0].events, vec![MacroEvent::key(453, 4, true), MacroEvent::key(0, 4, false)]);

    // Importing the same file again collides on both name and Guid.
    let idx = import_macro(&mut lib, observed, now).unwrap();
    assert_eq!(idx, 1);
    assert_eq!(lib[1].name, "macro_1_2");
    assert_ne!(lib[1].guid, lib[0].guid);
    assert_eq!(lib[1].guid, "2026_12_27_17_22_58_251");
    assert_eq!(lib[1].events, lib[0].events);

    // A file with no name gets the next suggested name; no Guid gets a fresh one.
    let idx = import_macro(&mut lib, r#"{"Events":[{"Action":"down","Button":1,"Delay":7,"Type":1}]}"#, now).unwrap();
    assert_eq!(lib[idx].name, "macro_2");
    assert!(!lib[idx].guid.is_empty());
    assert_ne!(lib[idx].guid, lib[0].guid);

    // Invalid files are refused without touching the library, and the cap holds.
    let before = lib.clone();
    for bad in ["", "[]", r#"{"Events":[]}"#, r#"{"Events":[{"Action":"down","Button":9,"Delay":"0","Type":1}]}"#] {
        assert!(import_macro(&mut lib, bad, now).is_err(), "{bad}");
        assert_eq!(lib, before);
    }
    let mut full: Vec<Macro> = (0..MACRO_MAX_COUNT)
        .map(|i| mac(&format!("m{i}"), vec![MacroEvent::key(0, 4, true)]))
        .collect();
    assert!(import_macro(&mut full, observed, now).unwrap_err().contains("255"));
}

#[test]
fn export_writes_the_observed_mac_layout_and_import_file_round_trips() {
    let base = temp_dir("export");
    let dir = macros_dir_under(&base);
    let m = Macro {
        guid: "2026_12_27_17_22_58_250".into(),
        name: "macro_1".into(),
        events: vec![MacroEvent::key(453, 4, true), MacroEvent::key(0, 4, false)],
    };
    let path = default_export_path(&dir, &m.name);
    write_export_file(&path, &m).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert_eq!(text, format_mac_file(&m));
    assert!(text.contains("\"Guid\": \"2026_12_27_17_22_58_250\""));
    assert!(text.contains("\"MacroName\": \"macro_1\""));
    assert!(text.contains("\"Version\": 64"));
    assert_eq!(parse_mac_object(&text).unwrap(), m);
    // Never overwrites.
    let err = write_export_file(&path, &m).unwrap_err();
    assert!(err.contains("already exists"), "{err}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text);

    // Import from the exported file into a fresh library.
    let mut lib = Vec::new();
    let (idx, imported) = import_macro_file(&mut lib, &path, at(1_798_392_178, 250)).unwrap();
    assert_eq!(idx, 0);
    assert_eq!(imported.name, "macro_1");
    assert_eq!(imported.events, m.events);
    assert_eq!(lib, vec![imported]);
    assert!(import_macro_file(&mut lib, &base.join("missing.mac"), at(1, 0)).unwrap_err().contains("Could not read"));

    // Export stems sanitize unsafe characters and fall back to "macro".
    assert_eq!(macro_export_file_stem("my macro"), "my-macro");
    assert_eq!(macro_export_file_stem("a/b:c*d"), "a-b-c-d");
    assert_eq!(macro_export_file_stem("   "), "macro");
    assert_eq!(macro_export_file_stem("日本語"), "日本語");
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn library_round_trip_keeps_wire_payload_and_summary_helpers_agree() {
    let base = temp_dir("payload");
    let dir = macros_dir_under(&base);
    let lib = vec![abc_macro("macro_1"), abc_macro("second")];
    save_library(&dir, &lib).unwrap();
    let loaded = load_library(&dir).unwrap().unwrap();
    assert_eq!(build_macro_payload(&loaded).unwrap(), build_macro_payload(&lib).unwrap());
    assert_eq!(total_events(&loaded), 8);
    assert_eq!(step_count_label(&loaded[0]), "4 steps");
    assert_eq!(step_count_label(&mac("one", vec![MacroEvent::mouse(0, 1, true)])), "1 step");
    let _ = std::fs::remove_dir_all(&base);
}
