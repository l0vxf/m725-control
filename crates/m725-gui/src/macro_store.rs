//! Local macro library for the GUI.
//!
//! Location: `<data_dir>/macros/macros.json` (Windows
//! `%LOCALAPPDATA%\M725Control\macros\macros.json`); `M725_GUI_DATA_DIR`
//! overrides the base folder exactly like backups and profiles. The file
//! format is the versioned `m725-control-macros` v1 JSON defined in
//! `m725_protocol::macro_file`; list order is the macro index order sent to
//! the mouse. Nothing here talks to the mouse: the library is bound to no
//! hardware and is only uploaded when the user clicks Apply in the GUI.
//!
//! - Missing file = empty library.
//! - Corrupt/unsupported file = an error; the file is never rewritten, so the
//!   Macros page can refuse edits without losing data.
//! - Save is atomic (temp file in the same folder, then replace).
//! - Per-macro export writes the original app's single-macro `.mac` layout to
//!   `<data_dir>/exports/macros/<name>.mac`; existing files are never
//!   overwritten. Import reads that layout (ours or the original app's).

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use m725_protocol::{
    format_mac_file, format_macro_library, parse_mac_object, parse_macro_library, validate_macro_library,
    Macro,
};

use crate::backup_store;

/// Maximum macro name length in Unicode scalar values (original name edit
/// `maxchar="10"`).
pub const MACRO_MAX_NAME_CHARS: usize = 10;
/// At most this many macros: key-map references carry a one-byte index.
pub const MACRO_MAX_COUNT: usize = 255;
/// Default export filename stem when a name has no usable characters.
pub const MACRO_EXPORT_FALLBACK: &str = "macro";

/// Macro folder inside a GUI data folder.
pub fn macros_dir_under(data_dir: &Path) -> PathBuf {
    data_dir.join("macros")
}

/// Default macro library folder used by the app.
///
/// `M725_GUI_DATA_DIR` overrides the per-user data folder, mirroring
/// `backup_store::backups_dir` and `profile_store::profiles_dir`.
pub fn macros_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("M725_GUI_DATA_DIR") {
        return macros_dir_under(Path::new(&dir));
    }
    macros_dir_under(&backup_store::data_dir())
}

/// The library file inside `dir`.
pub fn library_path(dir: &Path) -> PathBuf {
    dir.join("macros.json")
}

/// Macro export folder: `exports/macros` beside `dir` inside the same data
/// folder (so `<data_dir>/macros` exports to `<data_dir>/exports/macros`).
pub fn exports_dir(dir: &Path) -> PathBuf {
    dir.parent().unwrap_or(dir).join("exports").join("macros")
}

/// Timestamp id shaped like the original app's `Guid`
/// (`YYYY_MM_DD_HH_MM_SS_mmm`). This build derives it from UTC because the
/// standard library exposes no local-time zone; it is local-only and never
/// sent to the mouse.
pub fn new_guid(now: SystemTime) -> String {
    let duration = now.duration_since(UNIX_EPOCH).unwrap_or_default();
    let (year, month, day, hour, minute, second) = backup_store::split_utc(duration.as_secs());
    format!(
        "{year:04}_{month:02}_{day:02}_{hour:02}_{minute:02}_{second:02}_{:03}",
        duration.subsec_millis()
    )
}

/// A timestamp id not already used in `library` (bumps by 1 ms on collision).
pub fn fresh_guid(library: &[Macro], now: SystemTime) -> String {
    for bump in 0..10_000u64 {
        let candidate = new_guid(now + Duration::from_millis(bump));
        if !library.iter().any(|m| m.guid == candidate) {
            return candidate;
        }
    }
    // 10 seconds of millisecond ids all collided: practically unreachable.
    new_guid(now)
}

/// Validate a user-entered macro name against the library.
///
/// Rules (design section 4): trimmed, 1..=10 characters, no control
/// characters, unique case-insensitively. `renaming` is the index of the
/// macro being renamed so it does not collide with itself.
pub fn validate_macro_name(raw: &str, library: &[Macro], renaming: Option<usize>) -> Result<String, String> {
    let name = raw.trim();
    if name.is_empty() {
        return Err("Enter a macro name.".into());
    }
    if name.chars().any(char::is_control) {
        return Err("Macro names cannot contain control characters.".into());
    }
    if name.chars().count() > MACRO_MAX_NAME_CHARS {
        return Err(format!(
            "Macro names are limited to {MACRO_MAX_NAME_CHARS} characters."
        ));
    }
    let lower = name.to_lowercase();
    let taken = library
        .iter()
        .enumerate()
        .any(|(i, m)| Some(i) != renaming && m.name.trim().to_lowercase() == lower);
    if taken {
        return Err(format!(
            "A macro named \"{name}\" already exists. Choose another name."
        ));
    }
    Ok(name.to_string())
}

/// Smallest free default name `macro_N` (case-insensitive check).
pub fn suggest_macro_name(library: &[Macro]) -> String {
    for n in 1..=9999u32 {
        let candidate = format!("macro_{n}");
        if candidate.chars().count() > MACRO_MAX_NAME_CHARS {
            break;
        }
        if !name_taken(&candidate, library) {
            return candidate;
        }
    }
    // Extremely unlikely: fall back to any free short name.
    for n in 0..u32::MAX {
        let candidate = format!("m{n}");
        if candidate.chars().count() > MACRO_MAX_NAME_CHARS {
            break;
        }
        if !name_taken(&candidate, library) {
            return candidate;
        }
    }
    "macro".to_string()
}

fn name_taken(name: &str, library: &[Macro]) -> bool {
    let lower = name.trim().to_lowercase();
    library.iter().any(|m| m.name.trim().to_lowercase() == lower)
}

/// A unique name for an imported macro: the file's name when free, otherwise
/// the smallest `_2`, `_3`... suffix that fits the 10-character limit.
pub fn unique_import_name(raw: &str, library: &[Macro]) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(MACRO_MAX_NAME_CHARS)
        .collect();
    let base = cleaned.trim();
    if base.is_empty() {
        return suggest_macro_name(library);
    }
    if !name_taken(base, library) {
        return base.to_string();
    }
    for n in 2..=u32::MAX {
        let suffix = format!("_{n}");
        let budget = MACRO_MAX_NAME_CHARS.saturating_sub(suffix.chars().count());
        if budget == 0 {
            break;
        }
        let head: String = base.chars().take(budget).collect();
        let head = head.trim_end();
        let head = if head.is_empty() { "macro" } else { head };
        let candidate = format!("{head}{suffix}");
        if !name_taken(&candidate, library) {
            return candidate;
        }
    }
    suggest_macro_name(library)
}

fn check_stored_name(index: usize, name: &str) -> Result<(), String> {
    let where_ = format!("Macro {} name", index + 1);
    if name.is_empty() {
        return Err(format!("{where_} is empty; names are 1..={MACRO_MAX_NAME_CHARS} characters."));
    }
    if name != name.trim() {
        return Err(format!(
            "{where_} {:?} has leading or trailing spaces; fix or remove the entry.",
            name
        ));
    }
    if name.chars().any(char::is_control) {
        return Err(format!("{where_} {:?} contains a control character.", name));
    }
    if name.chars().count() > MACRO_MAX_NAME_CHARS {
        return Err(format!(
            "{where_} {:?} is longer than {MACRO_MAX_NAME_CHARS} characters.",
            name
        ));
    }
    Ok(())
}

/// Validate a whole library before it is saved (or accepted from disk):
/// event rules, 1..=255 macros, name rules and case-insensitive unique names.
pub fn validate_library(macros: &[Macro]) -> Result<(), String> {
    if macros.len() > MACRO_MAX_COUNT {
        return Err(format!(
            "The library has {} macros; at most {MACRO_MAX_COUNT} are supported (macro references carry a one-byte index).",
            macros.len()
        ));
    }
    validate_macro_library(macros)?;
    for (i, m) in macros.iter().enumerate() {
        check_stored_name(i, &m.name)?;
        let lower = m.name.to_lowercase();
        if let Some(j) = macros[..i].iter().position(|other| other.name.to_lowercase() == lower) {
            return Err(format!(
                "Macro {} name {:?} is the same as macro {} (names must be unique, ignoring case).",
                i + 1,
                m.name,
                j + 1
            ));
        }
    }
    Ok(())
}

/// Load the library from `dir/macros.json`.
///
/// - `Ok(None)`: no file yet (empty library).
/// - `Ok(Some(macros))`: parsed and validated library.
/// - `Err(message)`: unreadable, corrupt or unsupported file. The file is
///   left byte-untouched; the caller refuses edits/Apply until it is fixed.
pub fn load_library(dir: &Path) -> Result<Option<Vec<Macro>>, String> {
    let path = library_path(dir);
    if !path.exists() {
        return Ok(None);
    }
    let text = fs::read_to_string(&path)
        .map_err(|e| format!("Could not read the macro library {}: {e}", path.display()))?;
    let macros = parse_macro_library(&text)
        .map_err(|e| format!("The macro library {} is not valid: {e}", path.display()))?;
    validate_library(&macros)
        .map_err(|e| format!("The macro library {} is not valid: {e}", path.display()))?;
    Ok(Some(macros))
}

/// Save the library atomically: write a temp file in the same folder, flush
/// it to disk, then replace `macros.json`. Invalid input is refused before
/// anything is written, so a corrupt existing file is never overwritten by a
/// failed save. Only our own folder is touched.
pub fn save_library(dir: &Path, macros: &[Macro]) -> Result<(), String> {
    validate_library(macros).map_err(|e| format!("Could not save the macro library: {e}"))?;
    fs::create_dir_all(dir).map_err(|e| format!("Could not create macro folder {}: {e}", dir.display()))?;
    let path = library_path(dir);
    let text = format_macro_library(macros);
    let tmp = dir.join(format!("macros.json.tmp-{}", std::process::id()));
    let write_result = (|| -> std::io::Result<()> {
        let mut file = OpenOptions::new().write(true).create(true).truncate(true).open(&tmp)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        Ok(())
    })();
    if let Err(e) = write_result {
        let _ = fs::remove_file(&tmp);
        return Err(format!("Could not write the macro library {}: {e}", path.display()));
    }
    if let Err(e) = fs::rename(&tmp, &path) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("Could not replace the macro library {}: {e}", path.display()));
    }
    Ok(())
}

/// File-name stem for an exported macro: letters, digits, `_` and `-`
/// survive, runs of anything else become one `-`, the result is capped at 60
/// characters and falls back to `macro`.
pub fn macro_export_file_stem(name: &str) -> String {
    let mut out = String::new();
    let mut pending_dash = false;
    for ch in name.trim().chars() {
        if ch.is_alphanumeric() || ch == '_' || ch == '-' {
            if pending_dash && !out.is_empty() {
                out.push('-');
            }
            pending_dash = false;
            out.push(ch);
        } else {
            pending_dash = true;
        }
    }
    let trimmed: String = out.chars().take(60).collect();
    let trimmed = trimmed.trim_matches('-');
    if trimmed.is_empty() {
        MACRO_EXPORT_FALLBACK.to_string()
    } else {
        trimmed.to_string()
    }
}

/// Default export path for one macro: `exports/macros/<name>.mac` beside the
/// library folder.
pub fn default_export_path(dir: &Path, name: &str) -> PathBuf {
    exports_dir(dir).join(format!("{}.mac", macro_export_file_stem(name)))
}

/// Write one macro as the original app's single-macro `.mac` JSON. Creates
/// the parent folder if needed; existing files are never overwritten.
pub fn write_export_file(path: &Path, macro_: &Macro) -> Result<(), String> {
    if path.as_os_str().is_empty() {
        return Err("Enter a file path for the export.".into());
    }
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Could not create export folder {}: {e}", parent.display()))?;
        }
    }
    let text = format_mac_file(macro_);
    match OpenOptions::new().write(true).create_new(true).open(path) {
        Ok(mut file) => file
            .write_all(text.as_bytes())
            .map_err(|e| format!("Could not write export {}: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            let shown = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.display().to_string());
            Err(format!(
                "A file named \"{shown}\" already exists. Choose another file name."
            ))
        }
        Err(e) => Err(format!("Could not create export {}: {e}", path.display())),
    }
}

/// Add one parsed `.mac` macro to `library` as a new entry: unique name
/// (`_2`, `_3`... if needed), fresh timestamp id if the file's id is empty or
/// already used. Returns the new index. The caller saves the library.
pub fn import_macro(library: &mut Vec<Macro>, text: &str, now: SystemTime) -> Result<usize, String> {
    if library.len() >= MACRO_MAX_COUNT {
        return Err(format!(
            "The library already has {MACRO_MAX_COUNT} macros; delete one before importing."
        ));
    }
    let imported = parse_mac_object(text).map_err(|e| format!("Not a valid .mac macro: {e}"))?;
    let name = unique_import_name(&imported.name, library);
    let guid = if imported.guid.trim().is_empty() || library.iter().any(|m| m.guid == imported.guid) {
        fresh_guid(library, now)
    } else {
        imported.guid
    };
    library.push(Macro {
        guid,
        name,
        events: imported.events,
    });
    Ok(library.len() - 1)
}

/// Read a `.mac` file from disk and add it to `library`.
pub fn import_macro_file(
    library: &mut Vec<Macro>,
    source: &Path,
    now: SystemTime,
) -> Result<(usize, Macro), String> {
    let text = fs::read_to_string(source)
        .map_err(|e| format!("Could not read macro file {}: {e}", source.display()))?;
    let index = import_macro(library, &text, now)?;
    Ok((index, library[index].clone()))
}

/// Short human summary of a macro for lists: step count.
pub fn step_count_label(macro_: &Macro) -> String {
    let n = macro_.events.len();
    format!("{n} step{}", if n == 1 { "" } else { "s" })
}

/// Total number of events across the library.
pub fn total_events(macros: &[Macro]) -> usize {
    macros.iter().map(|m| m.events.len()).sum()
}

/// True when the library can be ignored as "empty" because no file exists.
pub fn library_file_exists(dir: &Path) -> bool {
    library_path(dir).exists()
}
