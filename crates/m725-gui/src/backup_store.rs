//! Backup files for the GUI: same v1 text format as `m725-cli backup`.
//!
//! Backups are small text files in a per-user data directory. Every filename
//! carries a UTC timestamp so the newest-first list is deterministic even when
//! files are copied around. Nothing here talks to the mouse.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use m725_cli::Backup;
use m725_protocol::settings::PRESET_COUNT;

use crate::model::format_thousands;

/// One row in the backups list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupEntry {
    pub path: PathBuf,
    pub file_name: String,
    /// `YYYYMMDDHHMMSS` parsed from the filename, used for newest-first order.
    pub stamp_key: Option<u64>,
    pub size_bytes: u64,
    pub readable: bool,
    /// Short settings summary, or a parse error for unreadable files.
    pub summary: String,
}

pub(crate) fn split_utc(unix_secs: u64) -> (i64, u32, u32, u32, u32, u32) {
    let days = (unix_secs / 86_400) as i64;
    let rem = unix_secs % 86_400;
    let hour = (rem / 3_600) as u32;
    let minute = ((rem % 3_600) / 60) as u32;
    let second = (rem % 60) as u32;

    // Howard Hinnant's civil_from_days, with day 0 = 1970-01-01.
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    let year = if month <= 2 { y + 1 } else { y };
    (year, month, day, hour, minute, second)
}

/// Compact UTC stamp for filenames: `YYYYMMDD-HHMMSSZ`.
pub fn format_utc_stamp(unix_secs: u64) -> String {
    let (y, m, d, hh, mm, ss) = split_utc(unix_secs);
    format!("{y:04}{m:02}{d:02}-{hh:02}{mm:02}{ss:02}Z")
}

/// Human-readable UTC time: `YYYY-MM-DD HH:MM:SS UTC`.
pub fn format_utc_display(unix_secs: u64) -> String {
    let (y, m, d, hh, mm, ss) = split_utc(unix_secs);
    format!("{y:04}-{m:02}-{d:02} {hh:02}:{mm:02}:{ss:02} UTC")
}

fn unix_secs(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Short description of the settings stored in a backup.
pub fn summarize_backup(backup: &Backup) -> String {
    let polling = match backup.settings.polling() {
        Some(rate) => format!("{} Hz", format_thousands(rate.hz() as u32)),
        None => format!("Polling 0x{:02X}", backup.settings.polling_raw()),
    };
    let active = backup.settings.active_preset_index();
    let active = if (active as usize) < PRESET_COUNT {
        format!("Dpi{} active", active + 1)
    } else {
        format!("Active preset {active} invalid")
    };
    let enabled = (0..PRESET_COUNT)
        .filter(|i| backup.settings.preset(*i).map(|p| p.is_enabled()).unwrap_or(false))
        .count();
    format!("{polling} · {active} · {enabled}/{PRESET_COUNT} stages enabled")
}

/// Write a backup under `dir` with a timestamped, collision-free filename.
/// The file is created with `create_new`, so an existing backup is never
/// overwritten. Backups are only ever created on demand.
pub fn save_backup(dir: &Path, backup: &Backup, now: SystemTime) -> Result<PathBuf, String> {
    fs::create_dir_all(dir).map_err(|e| format!("could not create backup folder {dir:?}: {e}"))?;
    let stamp = format_utc_stamp(unix_secs(now));
    let text = backup.to_text();

    for n in 0..1000u32 {
        let file_name = if n == 0 {
            format!("backup-{stamp}.txt")
        } else {
            format!("backup-{stamp}-{n}.txt")
        };
        let path = dir.join(&file_name);
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => {
                file.write_all(text.as_bytes())
                    .map_err(|e| format!("could not write backup {path:?}: {e}"))?;
                return Ok(path);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("could not create backup {path:?}: {e}")),
        }
    }
    Err(format!(
        "could not find a free backup filename in {dir:?} (1000 files with the same timestamp)"
    ))
}

/// Read and parse one backup file.
pub fn read_backup(path: &Path) -> Result<Backup, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("could not read backup {path:?}: {e}"))?;
    Backup::from_text(&text).map_err(|e| format!("invalid backup {path:?}: {e}"))
}

/// Remove one backup file. Never touches any other file or the mouse.
pub fn delete_backup(path: &Path) -> Result<(), String> {
    fs::remove_file(path).map_err(|e| format!("could not delete backup {path:?}: {e}"))
}

/// Parse `YYYYMMDD-HHMMSSZ` out of a backup filename for sorting.
pub(crate) fn parse_stamp_key(file_name: &str) -> Option<u64> {
    let bytes = file_name.as_bytes();
    if bytes.len() < 16 {
        return None;
    }
    for start in 0..=bytes.len() - 16 {
        let window = &bytes[start..start + 16];
        let shape_ok = window[..8].iter().all(u8::is_ascii_digit)
            && window[8] == b'-'
            && window[9..15].iter().all(u8::is_ascii_digit)
            && window[15] == b'Z';
        if !shape_ok {
            continue;
        }
        let mut key: u64 = 0;
        for &b in window[..8].iter().chain(window[9..15].iter()) {
            key = key * 10 + u64::from(b - b'0');
        }
        return Some(key);
    }
    None
}

/// List `.txt` files in `dir`, newest filename timestamp first. Unreadable
/// files are still listed (so the user can see them) with `readable = false`.
/// A missing directory is an empty list, not an error.
pub fn list_backups(dir: &Path) -> Result<Vec<BackupEntry>, String> {
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let read_dir = fs::read_dir(dir).map_err(|e| format!("could not list backup folder {dir:?}: {e}"))?;
    let mut entries = Vec::new();
    for entry in read_dir.flatten() {
        let path = entry.path();
        if !path.is_file() || path.extension().and_then(|e| e.to_str()) != Some("txt") {
            continue;
        }
        let file_name = entry.file_name().to_string_lossy().into_owned();
        let size_bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
        let stamp_key = parse_stamp_key(&file_name);
        let (readable, summary) = match read_backup(&path) {
            Ok(backup) => (true, summarize_backup(&backup)),
            Err(e) => (false, format!("Not a valid backup: {e}")),
        };
        entries.push(BackupEntry {
            path,
            file_name,
            stamp_key,
            size_bytes,
            readable,
            summary,
        });
    }
    entries.sort_by(|a, b| {
        b.stamp_key
            .cmp(&a.stamp_key)
            .then_with(|| b.file_name.cmp(&a.file_name))
            .then_with(|| b.path.cmp(&a.path))
    });
    Ok(entries)
}

/// Per-user data folder for the GUI. Windows: `%LOCALAPPDATA%\M725Control`;
/// Linux/macOS: `$XDG_DATA_HOME/m725-control` or `~/.local/share/m725-control`.
pub fn data_dir() -> PathBuf {
    if cfg!(target_os = "windows") {
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            return PathBuf::from(local).join("M725Control");
        }
    }
    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
        return PathBuf::from(xdg).join("m725-control");
    }
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home).join(".local").join("share").join("m725-control");
    }
    std::env::temp_dir().join("m725-control")
}

/// Default backup folder used by the app.
///
/// `M725_GUI_DATA_DIR` overrides the per-user data folder; it exists for
/// demo runs and visual checks so they never touch the real backup list.
pub fn backups_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("M725_GUI_DATA_DIR") {
        return PathBuf::from(dir).join("backups");
    }
    data_dir().join("backups")
}

/// Human-readable time from a filename stamp key (`YYYYMMDDHHMMSS`).
pub fn format_stamp_key_display(key: u64) -> Option<String> {
    if !(10_000_000_000_000..=99_999_999_999_999).contains(&key) {
        return None;
    }
    let s = format!("{key:014}");
    Some(format!(
        "{}-{}-{} {}:{}:{} UTC",
        &s[0..4],
        &s[4..6],
        &s[6..8],
        &s[8..10],
        &s[10..12],
        &s[12..14]
    ))
}

/// Where a backup file came from, read from its filename prefix. Legacy
/// `pre-apply-` files written by older builds are listed as plain backups.
pub fn entry_kind(file_name: &str) -> &'static str {
    if file_name.starts_with("backup-") {
        "Manual"
    } else {
        "Backup"
    }
}

/// Compact file size: `980 B`, `1.5 KB`, `2.0 MB`.
pub fn format_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}
