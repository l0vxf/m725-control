//! Named local profiles for the GUI.
//!
//! A profile is the same v1 text backup format as `m725-cli backup`, plus one
//! extra `# profile: <name>` comment line. The backup parser ignores comments,
//! so a profile file can still be read or restored from the command line.
//! Profiles are local files only; nothing here talks to the mouse.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use m725_cli::Backup;

use crate::backup_store;

/// Maximum profile name length in Unicode scalar values.
pub const PROFILE_MAX_NAME_CHARS: usize = 40;

/// One row in the profiles list and sidebar selector.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileEntry {
    pub path: PathBuf,
    pub name: String,
    /// `YYYYMMDDHHMMSS` parsed from the filename, used for newest-first order.
    pub stamp_key: Option<u64>,
    pub size_bytes: u64,
    pub readable: bool,
    /// Short settings summary, or a parse error for unreadable files.
    pub summary: String,
}

/// Profile folder inside a GUI data folder.
pub fn profiles_dir_under(data_dir: &Path) -> PathBuf {
    data_dir.join("profiles")
}

/// Default profile folder used by the app.
///
/// `M725_GUI_DATA_DIR` overrides the per-user data folder, mirroring
/// `backup_store::backups_dir`.
pub fn profiles_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("M725_GUI_DATA_DIR") {
        return profiles_dir_under(Path::new(&dir));
    }
    profiles_dir_under(&backup_store::data_dir())
}

fn unix_secs(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Characters the original app refuses in a profile name (its rename check
/// rejects `[<>:" /\\|?#%&*=]`; M725 Control also allows spaces and mirrors
/// the other characters).
pub const PROFILE_FORBIDDEN_CHARS: &str = "<>:\"/\\|?#%&*=";

/// Format marker for an exported M725 Control profile JSON file.
pub const PROFILE_EXPORT_FORMAT: &str = "m725-control-profile";

/// Version of the exported JSON envelope written and read by this build.
pub const PROFILE_EXPORT_VERSION: u32 = 1;

/// Validate and normalize a user-entered profile name.
pub fn validate_profile_name(raw: &str) -> Result<String, String> {
    let name = raw.trim();
    if name.is_empty() {
        return Err("Enter a profile name.".into());
    }
    if name.chars().any(char::is_control) {
        return Err("Profile names cannot contain control characters.".into());
    }
    if let Some(bad) = name.chars().find(|c| PROFILE_FORBIDDEN_CHARS.contains(*c)) {
        return Err(format!(
            "Profile names cannot contain {bad:?}. Avoid these characters: {PROFILE_FORBIDDEN_CHARS}"
        ));
    }
    if name.chars().count() > PROFILE_MAX_NAME_CHARS {
        return Err(format!(
            "Profile names are limited to {PROFILE_MAX_NAME_CHARS} characters."
        ));
    }
    Ok(name.to_string())
}

/// Render a backup as a profile file: the v1 header, the profile-name comment,
/// then the unchanged backup body.
pub fn profile_text(backup: &Backup, name: &str) -> String {
    let text = backup.to_text();
    let (first, rest) = text.split_once('\n').unwrap_or((&text, ""));
    format!("{first}\n# profile: {name}\n{rest}")
}

/// Extract the `# profile: <name>` comment from profile text, if present.
pub fn profile_name_from_text(text: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let name = line.strip_prefix("# profile: ")?.trim();
        (!name.is_empty()).then(|| name.to_string())
    })
}

fn file_stem(path: &Path) -> String {
    path.file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("profile")
        .to_string()
}

/// Write a named profile under `dir` with a timestamped, collision-free
/// filename. Existing files are never overwritten; duplicate names
/// (case-insensitive) are refused.
pub fn save_profile(
    dir: &Path,
    backup: &Backup,
    raw_name: &str,
    now: SystemTime,
) -> Result<ProfileEntry, String> {
    let name = validate_profile_name(raw_name)?;
    fs::create_dir_all(dir).map_err(|e| format!("could not create profile folder {dir:?}: {e}"))?;

    let lower_name = name.to_lowercase();
    if list_profiles(dir)?
        .iter()
        .any(|entry| entry.readable && entry.name.to_lowercase() == lower_name)
    {
        return Err(format!(
            "A profile named \"{name}\" already exists. Choose another name or delete it first."
        ));
    }

    let stamp = backup_store::format_utc_stamp(unix_secs(now));
    let text = profile_text(backup, &name);
    for n in 0..1000u32 {
        let file_name = if n == 0 {
            format!("profile-{stamp}.txt")
        } else {
            format!("profile-{stamp}-{n}.txt")
        };
        let path = dir.join(&file_name);
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => {
                if let Err(e) = file.write_all(text.as_bytes()) {
                    let _ = fs::remove_file(&path);
                    return Err(format!("could not write profile {path:?}: {e}"));
                }
                return Ok(ProfileEntry {
                    path,
                    name,
                    stamp_key: backup_store::parse_stamp_key(&file_name),
                    size_bytes: text.len() as u64,
                    readable: true,
                    summary: backup_store::summarize_backup(backup),
                });
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("could not create profile {path:?}: {e}")),
        }
    }
    Err(format!(
        "could not find a free profile filename in {dir:?} (1000 files with the same timestamp)"
    ))
}

/// List `.txt` files in `dir`, newest filename timestamp first. Unreadable
/// files are still listed with `readable = false`. A missing directory is an
/// empty list, not an error.
pub fn list_profiles(dir: &Path) -> Result<Vec<ProfileEntry>, String> {
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let read_dir =
        fs::read_dir(dir).map_err(|e| format!("could not list profile folder {dir:?}: {e}"))?;
    let mut entries = Vec::new();
    for entry in read_dir.flatten() {
        let path = entry.path();
        if !path.is_file() || path.extension().and_then(|e| e.to_str()) != Some("txt") {
            continue;
        }
        let file_name = entry.file_name().to_string_lossy().into_owned();
        let size_bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
        let stamp_key = backup_store::parse_stamp_key(&file_name);
        let stem = file_stem(&path);
        let (name, readable, summary) = match fs::read_to_string(&path) {
            Ok(text) => match Backup::from_text(&text) {
                Ok(backup) => (
                    profile_name_from_text(&text).unwrap_or_else(|| stem.clone()),
                    true,
                    backup_store::summarize_backup(&backup),
                ),
                Err(e) => (
                    profile_name_from_text(&text).unwrap_or(stem),
                    false,
                    format!("Not a valid profile: {e}"),
                ),
            },
            Err(e) => (stem, false, format!("Not a valid profile: {e}")),
        };
        entries.push(ProfileEntry {
            path,
            name,
            stamp_key,
            size_bytes,
            readable,
            summary,
        });
    }
    entries.sort_by(|a, b| {
        b.stamp_key
            .cmp(&a.stamp_key)
            .then_with(|| b.name.cmp(&a.name))
            .then_with(|| b.path.cmp(&a.path))
    });
    Ok(entries)
}

/// Read one profile file: returns the parsed backup and its display name.
pub fn read_profile(path: &Path) -> Result<(Backup, String), String> {
    let text = fs::read_to_string(path)
        .map_err(|e| format!("could not read profile {path:?}: {e}"))?;
    let backup =
        Backup::from_text(&text).map_err(|e| format!("invalid profile {path:?}: {e}"))?;
    let name = profile_name_from_text(&text).unwrap_or_else(|| file_stem(path));
    Ok((backup, name))
}

/// Remove one profile file. Never touches any other file or the mouse.
pub fn delete_profile(path: &Path) -> Result<(), String> {
    fs::remove_file(path).map_err(|e| format!("could not delete profile {path:?}: {e}"))
}

/// Reject a name that another readable profile in `dir` already uses
/// (case-insensitive). `ignore` lets a rename keep or re-case its own name.
fn ensure_name_available(
    dir: &Path,
    name: &str,
    ignore: Option<&Path>,
) -> Result<(), String> {
    let lower = name.to_lowercase();
    if let Some(existing) = list_profiles(dir)?
        .into_iter()
        .find(|entry| entry.readable && Some(entry.path.as_path()) != ignore && entry.name.to_lowercase() == lower)
    {
        return Err(format!(
            "A profile named \"{}\" already exists. Choose another name or delete it first.",
            existing.name
        ));
    }
    Ok(())
}

/// Rename one saved profile in place, keeping its file, timestamp and backup
/// contents. Returns the parsed backup and the new display name.
pub fn rename_profile(path: &Path, raw_new_name: &str) -> Result<(Backup, String), String> {
    let new_name = validate_profile_name(raw_new_name)?;
    let (backup, old_name) = read_profile(path)?;
    let dir = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    ensure_name_available(dir, &new_name, Some(path))?;
    if new_name == old_name {
        return Ok((backup, old_name));
    }
    let text = profile_text(&backup, &new_name);
    fs::write(path, text).map_err(|e| format!("could not rename profile {path:?}: {e}"))?;
    Ok((backup, new_name))
}

/// Save a copy of one saved profile under a new name and fresh timestamp.
/// The source file is only read, never changed.
pub fn copy_profile(
    dir: &Path,
    source: &Path,
    raw_new_name: &str,
    now: SystemTime,
) -> Result<ProfileEntry, String> {
    let (backup, _source_name) = read_profile(source)?;
    save_profile(dir, &backup, raw_new_name, now)
}

/// Replace one saved profile's editable mouse state with the app's factory
/// defaults, keeping its file name, display name and descriptor block. The
/// mouse is not changed.
pub fn reset_profile_to_defaults(path: &Path) -> Result<(Backup, String), String> {
    let (backup, name) = read_profile(path)?;
    let reset = crate::model::factory_default_backup(&backup);
    let text = profile_text(&reset, &name);
    fs::write(path, text).map_err(|e| format!("could not reset profile {path:?}: {e}"))?;
    Ok((reset, name))
}

fn json_string_literal(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{0008}' => out.push_str("\\b"),
            '\u{000C}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// One exported profile as a flat JSON document (zero extra dependencies).
///
/// The envelope carries `format`, `version`, the profile `name`, the export
/// time and summary for reading in any editor, and `backup_v1`: the exact
/// canonical v1 backup text, so a round trip is lossless. Version 1 is the
/// only version this build writes or reads.
pub fn export_profile_json(backup: &Backup, name: &str, now: SystemTime) -> String {
    let exported = backup_store::format_utc_display(unix_secs(now));
    let summary = backup_store::summarize_backup(backup);
    let backup_text = backup.to_text();
    format!(
        "{{\n  \"format\": {},\n  \"version\": {},\n  \"name\": {},\n  \"exported\": {},\n  \"summary\": {},\n  \"backup_v1\": {}\n}}\n",
        json_string_literal(PROFILE_EXPORT_FORMAT),
        PROFILE_EXPORT_VERSION,
        json_string_literal(name),
        json_string_literal(&exported),
        json_string_literal(&summary),
        json_string_literal(&backup_text),
    )
}

/// File-name stem suggested for an export of `name`: letters, digits, `_`
/// and `-` survive, runs of anything else become one `-`, and the result is
/// capped at 60 characters. Falls back to `profile`.
pub fn export_file_stem(name: &str) -> String {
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
        "profile".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Default export file path: an `exports` folder next to the profiles folder.
pub fn default_export_path(profiles_dir: &Path, name: &str) -> PathBuf {
    // `parent()` of a single relative component ("profiles") is `Some("")`,
    // so joining `exports` onto it still lands beside the profiles folder.
    let base = profiles_dir.parent().unwrap_or(profiles_dir);
    base.join("exports")
        .join(format!("{}.json", export_file_stem(name)))
}

/// Write a profile export to `path`, creating the parent folder if needed.
/// Existing files are never overwritten (`create_new`).
pub fn write_export_file(
    path: &Path,
    backup: &Backup,
    name: &str,
    now: SystemTime,
) -> Result<(), String> {
    if path.as_os_str().is_empty() {
        return Err("Enter a file path for the export.".into());
    }
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("could not create export folder {parent:?}: {e}"))?;
        }
    }
    let text = export_profile_json(backup, name, now);
    match OpenOptions::new().write(true).create_new(true).open(path) {
        Ok(mut file) => file
            .write_all(text.as_bytes())
            .map_err(|e| format!("could not write export {path:?}: {e}")),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            let shown = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.display().to_string());
            Err(format!(
                "A file named \"{shown}\" already exists. Choose another file name."
            ))
        }
        Err(e) => Err(format!("could not create export {path:?}: {e}")),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum JsonScalar {
    String(String),
    Number(String),
    Bool(bool),
    Null,
}

struct JsonScan {
    chars: Vec<char>,
    pos: usize,
}

impl JsonScan {
    fn new(text: &str) -> Self {
        Self {
            chars: text.chars().collect(),
            pos: 0,
        }
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn bump(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.pos += 1;
        Some(ch)
    }

    fn skip_ws(&mut self) {
        while matches!(self.peek(), Some(ch) if ch.is_whitespace()) {
            self.pos += 1;
        }
    }

    fn err(&self, message: &str) -> String {
        format!("{message} at character {}", self.pos + 1)
    }

    fn hex4(&mut self) -> Result<u16, String> {
        let mut value: u16 = 0;
        for _ in 0..4 {
            let Some(ch) = self.bump() else {
                return Err(self.err("unterminated unicode escape"));
            };
            let Some(digit) = ch.to_digit(16) else {
                return Err(self.err("invalid unicode escape"));
            };
            value = value * 16 + digit as u16;
        }
        Ok(value)
    }

    fn string(&mut self) -> Result<String, String> {
        if self.bump() != Some('"') {
            return Err(self.err("expected a string"));
        }
        let mut out = String::new();
        loop {
            let Some(ch) = self.bump() else {
                return Err(self.err("unterminated string"));
            };
            match ch {
                '"' => return Ok(out),
                '\\' => {
                    let Some(esc) = self.bump() else {
                        return Err(self.err("unterminated escape"));
                    };
                    match esc {
                        '"' => out.push('"'),
                        '\\' => out.push('\\'),
                        '/' => out.push('/'),
                        'b' => out.push('\u{0008}'),
                        'f' => out.push('\u{000C}'),
                        'n' => out.push('\n'),
                        'r' => out.push('\r'),
                        't' => out.push('\t'),
                        'u' => {
                            let first = self.hex4()?;
                            let code = if (0xD800..=0xDBFF).contains(&first) {
                                if self.bump() != Some('\\') || self.bump() != Some('u') {
                                    return Err(self.err("unpaired surrogate escape"));
                                }
                                let second = self.hex4()?;
                                if !(0xDC00..=0xDFFF).contains(&second) {
                                    return Err(self.err("invalid low surrogate escape"));
                                }
                                0x10000
                                    + (((first - 0xD800) as u32) << 10)
                                    + (second - 0xDC00) as u32
                            } else if (0xDC00..=0xDFFF).contains(&first) {
                                return Err(self.err("unexpected low surrogate escape"));
                            } else {
                                first as u32
                            };
                            let Some(decoded) = char::from_u32(code) else {
                                return Err(self.err("invalid unicode escape"));
                            };
                            out.push(decoded);
                        }
                        _ => return Err(self.err("unknown string escape")),
                    }
                }
                c if (c as u32) < 0x20 => return Err(self.err("control character in string")),
                c => out.push(c),
            }
        }
    }

    fn keyword(&mut self, word: &str) -> Result<(), String> {
        for expected in word.chars() {
            if self.bump() != Some(expected) {
                return Err(self.err("invalid literal"));
            }
        }
        Ok(())
    }

    fn number(&mut self) -> Result<String, String> {
        let start = self.pos;
        while matches!(self.peek(), Some(c) if c.is_ascii_digit() || matches!(c, '-' | '+' | '.' | 'e' | 'E'))
        {
            self.pos += 1;
        }
        if self.pos == start {
            return Err(self.err("expected a number"));
        }
        Ok(self.chars[start..self.pos].iter().collect())
    }
}

fn parse_flat_json_object(text: &str) -> Result<Vec<(String, JsonScalar)>, String> {
    let mut scan = JsonScan::new(text);
    scan.skip_ws();
    if scan.bump() != Some('{') {
        return Err("expected a JSON object".into());
    }
    let mut fields = Vec::new();
    scan.skip_ws();
    if scan.peek() == Some('}') {
        scan.pos += 1;
    } else {
        loop {
            scan.skip_ws();
            let key = scan.string()?;
            scan.skip_ws();
            if scan.bump() != Some(':') {
                return Err(scan.err("expected ':' after a key"));
            }
            scan.skip_ws();
            let value = match scan.peek() {
                Some('"') => JsonScalar::String(scan.string()?),
                Some(c) if c == '-' || c.is_ascii_digit() => JsonScalar::Number(scan.number()?),
                Some('t') => {
                    scan.keyword("true")?;
                    JsonScalar::Bool(true)
                }
                Some('f') => {
                    scan.keyword("false")?;
                    JsonScalar::Bool(false)
                }
                Some('n') => {
                    scan.keyword("null")?;
                    JsonScalar::Null
                }
                _ => return Err(scan.err("expected a string, number, boolean or null")),
            };
            fields.push((key, value));
            scan.skip_ws();
            match scan.bump() {
                Some(',') => continue,
                Some('}') => break,
                _ => return Err(scan.err("expected ',' or '}' in the JSON object")),
            }
        }
    }
    scan.skip_ws();
    if scan.peek().is_some() {
        return Err(scan.err("unexpected text after the JSON object"));
    }
    Ok(fields)
}

/// Read a profile export file's text back into a backup and profile name.
///
/// Accepts the JSON envelope written by [`export_profile_json`] and also a
/// plain v1 backup or profile text (so `.txt` profiles can be imported too).
pub fn parse_exported_profile(text: &str) -> Result<(Backup, String), String> {
    let trimmed = text.trim_start_matches('\u{FEFF}').trim();
    if trimmed.is_empty() {
        return Err("The profile file is empty.".into());
    }
    if !trimmed.starts_with('{') {
        let backup = Backup::from_text(text)
            .map_err(|e| format!("Not a profile export or v1 backup text: {e}"))?;
        return Ok((backup, profile_name_from_text(text).unwrap_or_default()));
    }
    let fields = parse_flat_json_object(trimmed)
        .map_err(|e| format!("Not valid JSON: {e}"))?;
    let field = |name: &str| fields.iter().find(|(key, _)| key == name).map(|(_, v)| v);
    match field("format") {
        Some(JsonScalar::String(format)) if format == PROFILE_EXPORT_FORMAT => {}
        _ => {
            return Err(format!(
                "This JSON file is not an M725 Control profile export (expected \"format\": \"{PROFILE_EXPORT_FORMAT}\")."
            ));
        }
    }
    match field("version") {
        Some(JsonScalar::Number(version)) if version == "1" => {}
        Some(JsonScalar::Number(version)) => {
            return Err(format!(
                "Unsupported profile export version {version}; this build reads version {PROFILE_EXPORT_VERSION}."
            ));
        }
        _ => {
            return Err(format!(
                "The profile export has no numeric \"version\" (expected {PROFILE_EXPORT_VERSION})."
            ));
        }
    }
    let name = match field("name") {
        Some(JsonScalar::String(name)) => name.trim().to_string(),
        Some(_) => return Err("The profile export's \"name\" is not a string.".into()),
        None => String::new(),
    };
    let Some(JsonScalar::String(backup_text)) = field("backup_v1") else {
        return Err("The profile export has no \"backup_v1\" text.".into());
    };
    let backup = Backup::from_text(backup_text)
        .map_err(|e| format!("The exported backup is not valid: {e}"))?;
    Ok((backup, name))
}

/// Import a profile export file into the profiles folder as a new profile.
/// `save_as` overrides the name stored inside the file when non-empty. The
/// imported profile is saved with `save_profile` (new timestamped file,
/// duplicate names refused); nothing is written to the mouse.
pub fn import_profile_file(
    dir: &Path,
    source: &Path,
    save_as: Option<&str>,
    now: SystemTime,
) -> Result<ProfileEntry, String> {
    let text = fs::read_to_string(source)
        .map_err(|e| format!("could not read profile file {source:?}: {e}"))?;
    let (backup, embedded_name) = parse_exported_profile(&text)?;
    let raw_name = match save_as.map(str::trim).filter(|name| !name.is_empty()) {
        Some(name) => name,
        None if !embedded_name.is_empty() => embedded_name.as_str(),
        None => {
            return Err(
                "The profile file has no profile name. Enter a name under \"Save as\".".into(),
            );
        }
    };
    save_profile(dir, &backup, raw_name, now)
}
