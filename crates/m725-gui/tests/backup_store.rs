//! TDD tests for backup files in the GUI.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use m725_cli::Backup;
use m725_gui::backup_store::{
    delete_backup, entry_kind, format_size, format_stamp_key_display, format_utc_display,
    format_utc_stamp, list_backups, read_backup, save_backup, summarize_backup,
};

static NEXT_ID: AtomicU32 = AtomicU32::new(0);

fn temp_dir(label: &str) -> PathBuf {
    let id = NEXT_ID.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("m725-gui-test-{}-{label}-{id}", std::process::id()));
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
fn utc_stamp_and_display_are_correct() {
    assert_eq!(format_utc_stamp(0), "19700101-000000Z");
    assert_eq!(format_utc_display(0), "1970-01-01 00:00:00 UTC");
    // 2023-11-14 22:13:20 UTC
    assert_eq!(format_utc_stamp(1_700_000_000), "20231114-221320Z");
    assert_eq!(format_utc_display(1_700_000_000), "2023-11-14 22:13:20 UTC");
    // 2000-02-29 00:00:00 UTC (leap day in a century leap year)
    assert_eq!(format_utc_display(951_782_400), "2000-02-29 00:00:00 UTC");
}

#[test]
fn display_helpers_for_entry_metadata() {
    assert_eq!(
        format_stamp_key_display(20231114221320),
        Some("2023-11-14 22:13:20 UTC".to_string())
    );
    assert_eq!(format_stamp_key_display(123), None);
    // Legacy pre-apply files are ordinary backups now.
    assert_eq!(entry_kind("pre-apply-20231114-221340Z.txt"), "Backup");
    assert_eq!(entry_kind("backup-20231114-221320Z.txt"), "Manual");
    assert_eq!(entry_kind("other.txt"), "Backup");
    assert_eq!(format_size(980), "980 B");
    assert_eq!(format_size(1536), "1.5 KB");
    assert_eq!(format_size(2 * 1024 * 1024), "2.0 MB");
}

#[test]
fn summary_reads_the_settings_block() {
    assert_eq!(
        summarize_backup(&baseline()),
        "500 Hz · Dpi3 active · 5/5 stages enabled"
    );
}

#[test]
fn save_backup_uses_unique_manual_names_and_round_trips() {
    let dir = temp_dir("save");
    let backup = baseline();

    let first = save_backup(&dir, &backup, at(1_700_000_000)).unwrap();
    let second = save_backup(&dir, &backup, at(1_700_000_000)).unwrap();
    let third = save_backup(&dir, &backup, at(1_700_000_000)).unwrap();

    assert_eq!(first.file_name().unwrap().to_str().unwrap(), "backup-20231114-221320Z.txt");
    assert_eq!(second.file_name().unwrap().to_str().unwrap(), "backup-20231114-221320Z-1.txt");
    assert_eq!(third.file_name().unwrap().to_str().unwrap(), "backup-20231114-221320Z-2.txt");
    assert!(first.exists() && second.exists() && third.exists());
    for path in [&first, &second, &third] {
        assert_eq!(entry_kind(path.file_name().unwrap().to_str().unwrap()), "Manual");
    }

    // Backup text stays CLI-compatible and round-trips byte for byte.
    let text = std::fs::read_to_string(&first).unwrap();
    assert!(text.starts_with("# m725-cli backup v1"));
    assert_eq!(read_backup(&first).unwrap(), backup);
    assert_eq!(read_backup(&second).unwrap(), backup);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn list_backups_sorts_newest_first_and_flags_unreadable_files() {
    let dir = temp_dir("list");
    let backup = baseline();
    let manual = save_backup(&dir, &backup, at(1_700_000_000)).unwrap();
    // A legacy automatic pre-apply file from an older build stays listed as a
    // normal backup.
    let legacy = dir.join("pre-apply-20231114-221500Z.txt");
    std::fs::write(&legacy, backup.to_text()).unwrap();
    std::fs::write(dir.join("broken.txt"), "not a backup").unwrap();
    std::fs::write(dir.join("ignore.md"), "not a backup").unwrap();

    let entries = list_backups(&dir).unwrap();
    assert_eq!(entries.len(), 3, "only .txt files are listed: {entries:?}");
    assert_eq!(entries[0].file_name, "pre-apply-20231114-221500Z.txt");
    assert_eq!(entry_kind(&entries[0].file_name), "Backup");
    assert!(entries[0].readable);
    assert_eq!(entries[0].summary, "500 Hz · Dpi3 active · 5/5 stages enabled");
    assert_eq!(entries[1].file_name, "backup-20231114-221320Z.txt");
    assert_eq!(entry_kind(&entries[1].file_name), "Manual");
    assert!(entries[1].readable);
    assert_eq!(entries[2].file_name, "broken.txt");
    assert!(!entries[2].readable);
    assert!(entries[2].summary.starts_with("Not a valid backup:"), "{}", entries[2].summary);
    assert_eq!(entries[0].path, legacy);
    assert_eq!(entries[1].path, manual);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn delete_backup_removes_only_the_chosen_file() {
    let dir = temp_dir("delete");
    let backup = baseline();
    let first = save_backup(&dir, &backup, at(1_700_000_000)).unwrap();
    let second = save_backup(&dir, &backup, at(1_700_000_100)).unwrap();
    let unrelated = dir.join("broken.txt");
    std::fs::write(&unrelated, "not a backup").unwrap();

    delete_backup(&first).unwrap();
    assert!(!first.exists());
    assert!(second.exists());
    assert!(unrelated.exists());
    assert_eq!(read_backup(&second).unwrap(), backup);

    let entries = list_backups(&dir).unwrap();
    assert_eq!(entries.len(), 2);
    assert!(entries.iter().all(|entry| entry.path != first));

    // Deleting a missing or already-deleted file is a clear error.
    let err = delete_backup(&first).unwrap_err();
    assert!(err.contains("could not delete backup"), "{err}");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn missing_directory_lists_empty_and_bad_reads_error() {
    let dir = temp_dir("missing");
    assert!(list_backups(&dir).unwrap().is_empty());

    let missing = dir.join("nope.txt");
    let err = read_backup(&missing).unwrap_err();
    assert!(err.contains("could not read backup"), "{err}");

    let bad = dir.join("bad.txt");
    let _ = std::fs::create_dir_all(&dir);
    std::fs::write(&bad, "settings=zz").unwrap();
    let err = read_backup(&bad).unwrap_err();
    assert!(err.contains("invalid backup"), "{err}");

    let _ = std::fs::remove_dir_all(&dir);
}
