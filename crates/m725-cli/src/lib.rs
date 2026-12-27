//! Pure logic for `m725-cli`: argument definitions, formatting, backup
//! (de)serialisation, write-packet plans for dry runs, and read-back checks.
//!
//! Nothing in this module touches a HID device. `main.rs` is the only place
//! that opens the mouse and calls the session layer.
//!
//! Reference: `PROTOCOL.md` sections 5-7.

use clap::{Parser, Subcommand};
use m725_device::{DeviceSummary, LinkKind, LinkPreference, Snapshot};
use m725_protocol::settings::{
    ACTIVE_PRESET_OFFSET, DEBOUNCE_OFFSET, DPI_CONFIRMED_MAX, DPI_CONFIRMED_MIN, PRESET_COUNT, WRITE_TEMPLATE_BYTE,
    WRITE_TEMPLATE_OFFSETS,
};
use m725_protocol::*;

// ---------------------------------------------------------------------------
// Command line
// ---------------------------------------------------------------------------

/// Redragon M725-LIT (wired or 2.4 GHz receiver) configuration tool. Every
/// write command is a dry run by default: it prints the diff and the exact
/// 64-byte packets and only writes when `--apply` is given.
#[derive(Debug, Clone, Parser, PartialEq, Eq)]
#[command(name = "m725-cli", version, about)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Clone, Subcommand, PartialEq, Eq)]
pub enum Command {
    /// Enumerate Redragon HID devices (read-only; opens nothing)
    List,
    /// Read and show the current settings, key map and descriptor (read-only)
    Read {
        /// Link to use: auto (wired when present, else 2.4 GHz receiver), wired, or receiver
        #[arg(long, value_enum, default_value_t = BatteryLink::Auto)]
        link: BatteryLink,
    },
    /// Read the device and save all blocks to a backup file
    Backup {
        /// File to write the backup to (refuses to overwrite an existing file)
        #[arg(long, value_name = "FILE")]
        out: String,
        /// Link to use: auto (wired when present, else 2.4 GHz receiver), wired, or receiver
        #[arg(long, value_enum, default_value_t = BatteryLink::Auto)]
        link: BatteryLink,
    },
    /// Diff the device against a backup and (with --apply) write it back
    Restore {
        /// Backup file created by `backup`
        #[arg(long, value_name = "FILE")]
        input: String,
        /// Actually write the differing blocks and verify by reading back
        #[arg(long)]
        apply: bool,
        /// Link to use: auto (wired when present, else 2.4 GHz receiver), wired, or receiver
        #[arg(long, value_enum, default_value_t = BatteryLink::Auto)]
        link: BatteryLink,
    },
    /// DPI preset commands
    Dpi {
        #[command(subcommand)]
        cmd: DpiCmd,
        /// Link to use: auto (wired when present, else 2.4 GHz receiver), wired, or receiver
        #[arg(long, value_enum, default_value_t = BatteryLink::Auto, global = true)]
        link: BatteryLink,
    },
    /// Polling-rate commands (confirmed: 125, 250, 500 or 1000 Hz)
    Polling {
        #[command(subcommand)]
        cmd: PollingCmd,
        /// Link to use: auto (wired when present, else 2.4 GHz receiver), wired, or receiver
        #[arg(long, value_enum, default_value_t = BatteryLink::Auto, global = true)]
        link: BatteryLink,
    },
    /// Debounce commands (confirmed: 6, 8 or 12 ms)
    Debounce {
        #[command(subcommand)]
        cmd: DebounceCmd,
        /// Link to use: auto (wired when present, else 2.4 GHz receiver), wired, or receiver
        #[arg(long, value_enum, default_value_t = BatteryLink::Auto, global = true)]
        link: BatteryLink,
    },
    /// Sleep timer commands (Bluetooth Level 1/2 and 2.4G Level 1/2)
    Sleep {
        #[command(subcommand)]
        cmd: SleepCmd,
        /// Link to use: auto (wired when present, else 2.4 GHz receiver), wired, or receiver
        #[arg(long, value_enum, default_value_t = BatteryLink::Auto, global = true)]
        link: BatteryLink,
    },
    /// Per-preset LED colour commands (experimental)
    Rgb {
        #[command(subcommand)]
        cmd: RgbCmd,
        /// Link to use: auto (wired when present, else 2.4 GHz receiver), wired, or receiver
        #[arg(long, value_enum, default_value_t = BatteryLink::Auto, global = true)]
        link: BatteryLink,
    },
    /// Key-map record commands (fixed names, fire:..., key:..., macro:... and hex codes)
    Keymap {
        #[command(subcommand)]
        cmd: KeymapCmd,
        /// Link to use: auto (wired when present, else 2.4 GHz receiver), wired, or receiver
        #[arg(long, value_enum, default_value_t = BatteryLink::Auto, global = true)]
        link: BatteryLink,
    },
    /// Macro list upload commands (whole-list op15; no read-back exists)
    Macro {
        #[command(subcommand)]
        cmd: MacroCmd,
        /// Link to use: auto (wired when present, else 2.4 GHz receiver), wired, or receiver
        #[arg(long, value_enum, default_value_t = BatteryLink::Auto, global = true)]
        link: BatteryLink,
    },
    /// Read battery percentage and charging status (one captured op1A poll; read-only)
    Battery {
        /// Link to query: auto (wired when present, else 2.4 GHz receiver), wired, or receiver
        #[arg(long, value_enum, default_value_t = BatteryLink::Auto)]
        link: BatteryLink,
        /// Seconds to keep retrying while a sleeping wireless mouse wakes (receiver only)
        #[arg(long, value_name = "SECONDS", default_value_t = 30)]
        wake_timeout: u64,
    },
}

/// Link selection for CLI commands: auto (wired when its config collection is
/// present, otherwise the 2.4 GHz receiver), wired only, or receiver only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum BatteryLink {
    /// Wired when its config collection is present, otherwise the 2.4 GHz receiver
    Auto,
    /// Wired PID 0x226E only
    Wired,
    /// 2.4 GHz receiver PID 0x226F only
    Receiver,
}

impl From<BatteryLink> for LinkPreference {
    fn from(value: BatteryLink) -> Self {
        match value {
            BatteryLink::Auto => Self::Auto,
            BatteryLink::Wired => Self::Wired,
            BatteryLink::Receiver => Self::Receiver,
        }
    }
}

#[derive(Debug, Clone, Subcommand, PartialEq, Eq)]
pub enum DpiCmd {
    /// Set a preset's DPI (confirmed multiples of 50 in 400..=4050)
    Set {
        /// Preset number: 1 = Dpi1 .. 5 = Dpi5
        #[arg(long, value_parser = clap::value_parser!(u8).range(1..=5))]
        preset: u8,
        /// DPI value (multiple of 50)
        #[arg(long)]
        dpi: u32,
        /// Allow formula values outside the confirmed 400..=4050 range
        #[arg(long)]
        experimental: bool,
        /// Write the change (otherwise dry run)
        #[arg(long)]
        apply: bool,
    },
    /// Enable a preset (sets its enable byte to 0x01)
    Enable {
        /// Preset number: 1 = Dpi1 .. 5 = Dpi5
        #[arg(long, value_parser = clap::value_parser!(u8).range(1..=5))]
        preset: u8,
        /// Write the change (otherwise dry run)
        #[arg(long)]
        apply: bool,
    },
    /// Disable a preset (sets its enable byte to 0x00)
    Disable {
        /// Preset number: 1 = Dpi1 .. 5 = Dpi5
        #[arg(long, value_parser = clap::value_parser!(u8).range(1..=5))]
        preset: u8,
        /// Write the change (otherwise dry run)
        #[arg(long)]
        apply: bool,
    },
    /// Make a preset the active one (byte 12, 0-based index)
    Active {
        /// Preset number: 1 = Dpi1 .. 5 = Dpi5
        #[arg(long, value_parser = clap::value_parser!(u8).range(1..=5))]
        preset: u8,
        /// Write the change (otherwise dry run)
        #[arg(long)]
        apply: bool,
    },
}

#[derive(Debug, Clone, Subcommand, PartialEq, Eq)]
pub enum PollingCmd {
    /// Set the polling rate (125, 250, 500 or 1000 Hz)
    Set {
        /// Polling rate in Hz (125, 250, 500 or 1000)
        #[arg(long)]
        rate: u32,
        /// Write the change (otherwise dry run)
        #[arg(long)]
        apply: bool,
    },
}

#[derive(Debug, Clone, Subcommand, PartialEq, Eq)]
pub enum DebounceCmd {
    /// Set the debounce time (6, 8 or 12 ms)
    Set {
        /// Debounce time in ms (6, 8 or 12)
        #[arg(long)]
        ms: u32,
        /// Write the change (otherwise dry run)
        #[arg(long)]
        apply: bool,
    },
}

#[derive(Debug, Clone, Subcommand, PartialEq, Eq)]
pub enum SleepCmd {
    /// Set a sleep timer (uncaptured original options need --experimental)
    Set {
        /// Sleep field: bt-l1, bt-l2, 2g4-l1 or 2g4-l2
        #[arg(long)]
        field: String,
        /// Sleep timeout in minutes (must be an option for the field)
        #[arg(long)]
        minutes: u32,
        /// Allow a listed sleep option that was not captured on the wire
        #[arg(long)]
        experimental: bool,
        /// Write the change (otherwise dry run)
        #[arg(long)]
        apply: bool,
    },
}

#[derive(Debug, Clone, Subcommand, PartialEq, Eq)]
pub enum RgbCmd {
    /// Set a preset's LED colour (experimental; only fixed colours were seen)
    Set {
        /// Preset number: 1 = Dpi1 .. 5 = Dpi5
        #[arg(long, value_parser = clap::value_parser!(u8).range(1..=5))]
        preset: u8,
        /// Colour as RRGGBB hex, e.g. FF8000 or #00ff7f
        #[arg(long, value_name = "RRGGBB")]
        color: String,
        /// Required acknowledgement that RGB writes are experimental
        #[arg(long)]
        experimental: bool,
        /// Write the change (otherwise dry run)
        #[arg(long)]
        apply: bool,
    },
}

#[derive(Debug, Clone, Subcommand, PartialEq, Eq)]
pub enum KeymapCmd {
    /// Reassign one key-map record to a fixed action, Fire sequence, keyboard key or known hex code
    Set {
        /// Record index 0..=41
        #[arg(long, value_parser = clap::value_parser!(u8).range(0..=41))]
        record: u8,
        /// Fixed name (e.g. left-click, back, play-pause, copy), fire:INTERVAL:COUNT (e.g. fire:50:2), key:<name> or <mods>+key:<name> (e.g. ctrl+shift+key:z), macro:<index>:<mode>[:<rate>] (e.g. macro:0:stop, macro:1:times:3; needs --macros), or a supported 24-bit hex code (e.g. 0x130300)
        #[arg(long)]
        code: String,
        /// Macro library file (same format as `macro upload`) providing the macro list for a macro:<index>:... code; the list is uploaded before the key map is written
        #[arg(long, value_name = "FILE")]
        macros: Option<String>,
        /// Allow live-tested or experimental actions (anything not confirmed)
        #[arg(long)]
        experimental: bool,
        /// Write the change (otherwise dry run)
        #[arg(long)]
        apply: bool,
    },
}

#[derive(Debug, Clone, Subcommand, PartialEq, Eq)]
pub enum MacroCmd {
    /// Upload a whole macro list file to the mouse (dry run by default)
    Upload {
        /// Macro library JSON (`m725-control-macros` v1) or one single-macro `.mac` file (treated as a one-macro list)
        #[arg(long, value_name = "FILE")]
        file: String,
        /// Allow events outside the wire-captured set (only keyboard a/b/c and mouse left/right are confirmed)
        #[arg(long)]
        experimental: bool,
        /// Write the change (otherwise dry run)
        #[arg(long)]
        apply: bool,
    },
}

// ---------------------------------------------------------------------------
// Hex / colour / key-code parsing
// ---------------------------------------------------------------------------

/// Lowercase hex without separators (backup file format).
pub fn hex_lower(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(s, "{b:02x}");
    }
    s
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Parse exactly `N` bytes of hex. Whitespace is ignored; upper/lower case and
/// an optional `0x` prefix are accepted only where not stated otherwise.
pub fn parse_hex_exact<const N: usize>(s: &str, what: &str) -> Result<[u8; N], String> {
    let compact: Vec<u8> = s.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if compact.len() % 2 != 0 {
        return Err(format!("{what}: hex string has odd length {}", compact.len()));
    }
    let mut out = Vec::with_capacity(compact.len() / 2);
    for (i, pair) in compact.chunks_exact(2).enumerate() {
        let hi = hex_nibble(pair[0]);
        let lo = hex_nibble(pair[1]);
        match (hi, lo) {
            (Some(hi), Some(lo)) => out.push((hi << 4) | lo),
            _ => {
                let shown = String::from_utf8_lossy(pair);
                return Err(format!("{what}: invalid hex byte {shown:?} at byte {i}"));
            }
        }
    }
    if out.len() != N {
        return Err(format!("{what}: expected {N} bytes, got {}", out.len()));
    }
    out.try_into().map_err(|_| format!("{what}: expected {N} bytes"))
}

/// Parse a sleep field name, accepting exactly `bt-l1`, `bt-l2`, `2g4-l1` or
/// `2g4-l2`.
pub fn parse_sleep_field(input: &str) -> Result<SleepField, String> {
    match input {
        "bt-l1" => Ok(SleepField::BtLevel1),
        "bt-l2" => Ok(SleepField::BtLevel2),
        "2g4-l1" => Ok(SleepField::G24Level1),
        "2g4-l2" => Ok(SleepField::G24Level2),
        other => Err(format!(
            "unknown sleep field {other:?}; expected one of: bt-l1, bt-l2, 2g4-l1, 2g4-l2"
        )),
    }
}

/// Parse an `RRGGBB` colour (optional leading `#`, surrounding whitespace ok).
pub fn parse_rgb(s: &str) -> Result<[u8; 3], String> {
    let trimmed = s.trim();
    let digits = trimmed.strip_prefix('#').unwrap_or(trimmed);
    parse_hex_exact::<3>(digits, "RGB colour").map_err(|e| format!("{e} (expected RRGGBB, e.g. FF8000)"))
}

fn unknown_keyboard_key_message(name: &str) -> String {
    format!(
        "unknown keyboard key {name:?}; key names are exact lowercase names from the curated 106-key table (e.g. a, z, f12, enter, page-up, num-enter, application)"
    )
}

fn parse_fire_action(s: &str, rest: &str) -> Result<KeyAction, String> {
    let mut parts = rest.split(':');
    let (Some(interval), Some(count), None) = (parts.next(), parts.next(), parts.next()) else {
        return Err(format!(
            "invalid fire action {s:?}: expected fire:<interval>:<count> with decimal values in 1..=255 (e.g. fire:50:2)"
        ));
    };
    let parse_part = |part: &str, what: &str| -> Result<u8, String> {
        if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
            return Err(format!(
                "invalid fire action {s:?}: {what} {part:?} is not a decimal number in 1..=255"
            ));
        }
        let value: u8 = part
            .parse()
            .map_err(|_| format!("invalid fire action {s:?}: {what} {part:?} is outside 1..=255"))?;
        if value == 0 {
            return Err(format!(
                "invalid fire action {s:?}: {what} must be in 1..=255, got 0"
            ));
        }
        Ok(value)
    };
    let interval_ms = parse_part(interval, "interval")?;
    let count = parse_part(count, "count")?;
    Ok(KeyAction::Fire { interval_ms, count })
}

/// Resolve a CLI `--code` argument to a typed [`KeyAction`].
///
/// Accepted grammar (trimmed; lowercase names except hex digits):
/// - fixed names from [`FixedAction::ALL`] (e.g. `left-click`, `dpi-cycle`, `copy`);
/// - `fire:<interval>:<count>` with both decimal `u8` in `1..=255`;
/// - `key:<key-name>` or `<mods>+key:<key-name>` where `<mods>` is one or more
///   of `ctrl`, `shift`, `alt`, `win` joined by `+` (no duplicates) and
///   `<key-name>` is one of the 106 curated [`KEYBOARD_KEYS`] names;
/// - `0x...`, `0X...` or bare hex for any 24-bit code that decodes with
///   [`decode_key_action`].
///
/// A resolved action may still need `--experimental` (see
/// [`action_write_allowed`]); unknown, macro and unsupported codes are refused
/// here and can never be written by accident.
pub fn resolve_key_action(input: &str) -> Result<KeyAction, String> {
    let s = input.trim();
    if s.is_empty() {
        return Err(
            "empty key code; give a fixed name (e.g. left-click, dpi-cycle), fire:<interval>:<count>, key:<name>, <mods>+key:<name> or a supported 24-bit hex code"
                .into(),
        );
    }
    if let Some(action) = FixedAction::ALL.iter().copied().find(|action| action.name() == s) {
        return Ok(KeyAction::Fixed(action));
    }
    if let Some(rest) = s.strip_prefix("fire:") {
        return parse_fire_action(s, rest);
    }
    let no_modifiers = KeyboardModifiers::from_bits(0).expect("zero modifier bits are valid");
    if let Some(key_name) = s.strip_prefix("key:") {
        let key = keyboard_key_by_name(key_name).ok_or_else(|| unknown_keyboard_key_message(key_name))?;
        return Ok(KeyAction::Keyboard {
            modifiers: no_modifiers,
            key,
        });
    }
    if let Some((mods_str, key_name)) = s.split_once("+key:") {
        let mut modifiers = no_modifiers;
        for part in mods_str.split('+') {
            let modifier = match part {
                "ctrl" => KeyboardModifiers::CTRL,
                "shift" => KeyboardModifiers::SHIFT,
                "alt" => KeyboardModifiers::ALT,
                "win" => KeyboardModifiers::WIN,
                "" => {
                    return Err(format!(
                        "invalid keyboard action {s:?}: empty modifier between '+' signs"
                    ));
                }
                other => {
                    return Err(format!(
                        "invalid keyboard action {s:?}: unknown modifier {other:?}; modifiers are ctrl, shift, alt, win"
                    ));
                }
            };
            if modifiers.contains(modifier) {
                return Err(format!(
                    "invalid keyboard action {s:?}: duplicate modifier {part:?}"
                ));
            }
            modifiers = modifiers.union(modifier);
        }
        let key = keyboard_key_by_name(key_name).ok_or_else(|| unknown_keyboard_key_message(key_name))?;
        return Ok(KeyAction::Keyboard { modifiers, key });
    }

    let hex_digits = match s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        Some(rest) => {
            if rest.is_empty() {
                return Err(format!("invalid key code {s:?}: missing hex digits after 0x"));
            }
            if !rest.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(format!("invalid key code {s:?}: not a valid hex number"));
            }
            Some(rest)
        }
        None if s.bytes().all(|b| b.is_ascii_hexdigit()) => Some(s),
        None => None,
    };
    let Some(digits) = hex_digits else {
        return Err(format!(
            "unknown key name {s:?}; expected a fixed action name (e.g. left-click, dpi-cycle, copy), fire:<interval>:<count>, key:<name>, <mods>+key:<name>, or a 24-bit hex code such as 0x130300"
        ));
    };
    let code = u32::from_str_radix(digits, 16)
        .map_err(|_| format!("invalid key code {s:?}: not a valid hex number"))?;
    if code > 0x00FF_FFFF {
        return Err(format!(
            "key code {s} is outside the 24-bit range 0x000000..=0xFFFFFF"
        ));
    }
    match decode_key_action(code) {
        Some(action) => Ok(action),
        None => Err(format!(
            "key code 0x{code:06X} is not a supported action (unknown, macro, or unsupported code); it cannot be written"
        )),
    }
}

/// Confirmed actions may always be written; live-tested and experimental
/// actions require the explicit experimental flag.
pub fn action_write_allowed(action: KeyAction, experimental: bool) -> bool {
    action_support(action) == Support::Confirmed || experimental
}

fn support_label(support: Support) -> &'static str {
    match support {
        Support::Confirmed => "confirmed",
        Support::LiveTested => "live-tested",
        Support::Experimental => "experimental",
    }
}

fn record_description(code: u32) -> String {
    record_description_with_library(code, &[])
}

/// Like [`record_description`], but resolves valid macro references against
/// the local library (`Macro <name> · <release>`); unresolved indices show
/// `(not in library)` and unsupported `70`/`71` shapes stay `unknown`.
fn record_description_with_library(code: u32, library: &[Macro]) -> String {
    if code == 0 {
        return "empty".to_string();
    }
    if let Some(display) = macro_ref_display(code, library) {
        return format!("0x{code:06X} {display}");
    }
    match decode_key_action(code) {
        Some(action) => format!(
            "0x{code:06X} {} ({})",
            action_display(action),
            support_label(action_support(action))
        ),
        None => format!("0x{code:06X} unknown"),
    }
}

// ---------------------------------------------------------------------------
// Macros
// ---------------------------------------------------------------------------

/// Resolve a `macro:<index>:<mode>[:<rate>]` key code against the macro list
/// that will be uploaded. `<index>` is the 0-based position in that list.
///
/// Modes: `regular` (`70 II 00`), `stop` (`70 II 01`, Release Stop), `down`
/// (`70 II 02`, Press Down), `immediate` (`70 II 03`, Release Immediately)
/// and `times:<1..=255>` (`71 II NN`, stop after the specified number of
/// times). The index must exist in `library`.
pub fn resolve_macro_code(input: &str, library: &[Macro]) -> Result<MacroRef, String> {
    let s = input.trim();
    let usage = "expected macro:<index>:<mode>[:<rate>] with mode regular, stop, down, immediate or times:<1..=255>";
    let Some(rest) = s.strip_prefix("macro:") else {
        return Err(format!("not a macro code: {s:?} ({usage})"));
    };
    let parts: Vec<&str> = rest.split(':').collect();
    if parts.len() < 2 || parts.len() > 3 {
        return Err(format!("invalid macro code {s:?}: {usage}"));
    }
    let index: u8 = parts[0]
        .parse()
        .map_err(|_| format!("invalid macro index {:?} in {s:?}: expected 0..=255", parts[0]))?;
    let release = match (parts[1], parts.get(2)) {
        ("regular", None) => MacroRelease::Regular,
        ("stop", None) => MacroRelease::ReleaseStop,
        ("down", None) => MacroRelease::PressDown,
        ("immediate", None) => MacroRelease::ReleaseImmediately,
        ("times", Some(rate)) => {
            let count: u8 = rate
                .parse()
                .map_err(|_| format!("invalid repeat rate {rate:?} in {s:?}: expected 1..=255"))?;
            if count == 0 {
                return Err(format!("invalid repeat rate 0 in {s:?}: expected 1..=255"));
            }
            MacroRelease::Repeat(count)
        }
        ("times", None) => {
            return Err(format!(
                "macro code {s:?} uses mode times without a rate; use times:<1..=255>"
            ));
        }
        (mode, Some(_)) => {
            return Err(format!(
                "macro code {s:?}: release mode {mode:?} does not take a rate (only times:<1..=255> does)"
            ));
        }
        (mode, None) => {
            return Err(format!(
                "invalid macro release mode {mode:?} in {s:?}; expected regular, stop, down, immediate or times:<1..=255>"
            ));
        }
    };
    if library.is_empty() {
        return Err(format!(
            "macro index {index} is not in the macro file: the file contains no macros"
        ));
    }
    if index as usize >= library.len() {
        return Err(format!(
            "macro index {index} is not in the macro file (it has {} macro(s), valid indices 0..={})",
            library.len(),
            library.len() - 1
        ));
    }
    Ok(MacroRef { index, release })
}

/// A macro upload may be written without `--experimental` only when every
/// event in the list is one of the wire-captured kinds (keyboard a/b/c,
/// mouse left/right).
pub fn macro_write_allowed(library: &[Macro], experimental: bool) -> bool {
    !macro_list_needs_experimental(library) || experimental
}

/// Human summary of a prepared macro payload: counts, per-macro steps, the
/// payload hex and the `op15` packets built for `mode`.
pub fn format_macro_upload(
    library: &[Macro],
    payload: &[u8],
    chunks: &[[u8; 64]],
    mode: TransferMode,
) -> String {
    let mut out = String::new();
    let events: usize = library.iter().map(|m| m.events.len()).sum();
    out.push_str(&format!(
        "macro list: {} macro(s), {events} event(s), {} bytes (safety limit {MACRO_PAYLOAD_MAX} bytes)\n",
        library.len(),
        payload.len()
    ));
    for (i, m) in library.iter().enumerate() {
        out.push_str(&format!("  macro {i} {:?} ({} step(s)):\n", m.name, m.events.len()));
        for (j, event) in m.events.iter().enumerate() {
            let support = match macro_event_support(event) {
                Support::Confirmed => String::new(),
                Support::Experimental => " [experimental]".to_string(),
                other => format!(" [{}]", support_label(other)),
            };
            out.push_str(&format!(
                "    {}. {} {} {} ms{}\n",
                j + 1,
                macro_event_label(event),
                if event.down { "down" } else { "up" },
                event.delay_ms,
                support
            ));
        }
    }
    out.push_str(&format!("payload hex ({} bytes): {}\n", payload.len(), hex_lower(payload)));
    let where_ = match mode {
        TransferMode::Wired => "single op15 packet, wired (max 56 bytes)".to_string(),
        TransferMode::Receiver => "24-byte op15 chunks, 2.4 GHz receiver".to_string(),
    };
    out.push_str(&format!("op15 upload packets ({where_}): {} packet(s)\n", chunks.len()));
    out.push_str(&format_packets(chunks));
    out
}

/// Plan assigning a macro reference to key-map record `record`.
///
/// The reference must exist in `library` and the library's events must pass
/// the `--experimental` gate; only the record's 3 bytes change.
pub fn plan_keymap_set_macro(
    old: &KeyMapBlock,
    record: usize,
    reference: MacroRef,
    library: &[Macro],
    experimental: bool,
) -> Result<(KeyMapBlock, String), String> {
    if record >= KEYMAP_RECORDS {
        return Err(format!(
            "record must be 0..={} (got {record})",
            KEYMAP_RECORDS - 1
        ));
    }
    if reference.index as usize >= library.len() {
        return Err(format!(
            "macro index {} is not in the macro file (it has {} macro(s))",
            reference.index,
            library.len()
        ));
    }
    if !macro_write_allowed(library, experimental) {
        return Err(
            "the macro file contains events outside the confirmed set (only keyboard a/b/c and mouse left/right were captured); pass --experimental to write it"
                .into(),
        );
    }
    let code = encode_macro_ref(reference).map_err(|e| e.to_string())?;
    let old_code = old.code(record).expect("record index checked");
    let mut new = old.clone();
    new.set_code(record, code)
        .map_err(|e| format!("could not write key code 0x{code:06X}: {e:?}"))?;
    let new_desc = record_description_with_library(code, library);
    if old_code == code {
        return Ok((new, format!("record {record}: already {new_desc} (no change)")));
    }
    Ok((
        new,
        format!(
            "record {record}: {} -> {new_desc}",
            record_description_with_library(old_code, library)
        ),
    ))
}

// ---------------------------------------------------------------------------
// Backup file
// ---------------------------------------------------------------------------

/// Version-1 text backup: three `key=hex` lines plus comments.
///
/// The descriptor is stored for completeness but restore never writes it
/// (no write path for the descriptor was ever observed).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Backup {
    pub settings: SettingsBlock,
    pub keymap: KeyMapBlock,
    pub descriptor: DescriptorBlock,
}

impl Backup {
    pub fn from_snapshot(snapshot: &Snapshot) -> Self {
        Self {
            settings: snapshot.settings.clone(),
            keymap: snapshot.keymap.clone(),
            descriptor: snapshot.descriptor.clone(),
        }
    }

    pub fn to_text(&self) -> String {
        format!(
            "# m725-cli backup v1 - Redragon M725-LIT (wired)\nsettings={}\nkeymap={}\ndescriptor={}\n",
            hex_lower(self.settings.as_bytes()),
            hex_lower(self.keymap.as_bytes()),
            hex_lower(self.descriptor.as_bytes()),
        )
    }

    pub fn from_text(text: &str) -> Result<Self, String> {
        let mut settings: Option<[u8; SETTINGS_LEN]> = None;
        let mut keymap: Option<[u8; KEYMAP_LEN]> = None;
        let mut descriptor: Option<[u8; DESCRIPTOR_LEN]> = None;

        for (lineno, raw) in text.lines().enumerate() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                return Err(format!("line {}: expected key=value, got {line:?}", lineno + 1));
            };
            let key = key.trim().to_ascii_lowercase();
            let value = value.trim();
            match key.as_str() {
                "settings" => {
                    if settings.is_some() {
                        return Err(format!("line {}: duplicate key settings", lineno + 1));
                    }
                    settings = Some(parse_hex_exact::<SETTINGS_LEN>(value, "settings")?);
                }
                "keymap" => {
                    if keymap.is_some() {
                        return Err(format!("line {}: duplicate key keymap", lineno + 1));
                    }
                    keymap = Some(parse_hex_exact::<KEYMAP_LEN>(value, "keymap")?);
                }
                "descriptor" => {
                    if descriptor.is_some() {
                        return Err(format!("line {}: duplicate key descriptor", lineno + 1));
                    }
                    descriptor = Some(parse_hex_exact::<DESCRIPTOR_LEN>(value, "descriptor")?);
                }
                other => {
                    return Err(format!(
                        "line {}: unknown key {other:?} (expected settings, keymap or descriptor)",
                        lineno + 1
                    ));
                }
            }
        }

        let settings = settings.ok_or("missing settings= line (86 bytes of hex)")?;
        let keymap = keymap.ok_or("missing keymap= line (126 bytes of hex)")?;
        let descriptor = descriptor.ok_or("missing descriptor= line (34 bytes of hex)")?;
        Ok(Self {
            settings: SettingsBlock::from_bytes(settings),
            keymap: KeyMapBlock::from_bytes(keymap),
            descriptor: DescriptorBlock::from_bytes(descriptor),
        })
    }
}

// ---------------------------------------------------------------------------
// Formatting
// ---------------------------------------------------------------------------

/// One 64-byte report as four rows of sixteen uppercase hex bytes.
pub fn format_report(report: &[u8; 64]) -> String {
    report
        .chunks_exact(16)
        .map(|row| row.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" "))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Full 64-byte listing of each packet with its decoded request header.
pub fn format_packets(packets: &[[u8; 64]]) -> String {
    let mut out = String::new();
    for (i, packet) in packets.iter().enumerate() {
        match parse_request(packet) {
            Ok(req) => out.push_str(&format!(
                "packet {i}: opcode=0x{:02X} len={} offset={}\n",
                req.opcode, req.len, req.offset
            )),
            Err(e) => out.push_str(&format!("packet {i}: invalid request ({e:?})\n")),
        }
        out.push_str(&format_report(packet));
        out.push('\n');
    }
    out
}

/// One changed byte between two blocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ByteDiff {
    pub offset: usize,
    pub old: u8,
    pub new: u8,
}

/// Byte offsets where two equal-length blocks differ, in ascending order.
pub fn diff_bytes(old: &[u8], new: &[u8]) -> Vec<ByteDiff> {
    old.iter()
        .zip(new.iter())
        .enumerate()
        .filter(|(_, (o, n))| o != n)
        .map(|(offset, (o, n))| ByteDiff { offset, old: *o, new: *n })
        .collect()
}

/// Human-readable diff; one indented line per changed byte.
pub fn format_diff(old: &[u8], new: &[u8]) -> String {
    let diffs = diff_bytes(old, new);
    if diffs.is_empty() {
        return "  (no byte changes)".to_string();
    }
    diffs
        .iter()
        .map(|d| {
            format!(
                "  byte {} (0x{:02X}): 0x{:02X} -> 0x{:02X}",
                d.offset, d.offset, d.old, d.new
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Decoded settings block, marking unknown raw bytes honestly.
pub fn format_settings(block: &SettingsBlock) -> String {
    let mut lines: Vec<String> = vec!["settings:".to_string()];

    match block.polling() {
        Some(rate) => lines.push(format!(
            "  polling: {} Hz (byte {} = 0x{:02X})",
            rate.hz(),
            m725_protocol::settings::POLLING_OFFSET,
            block.polling_raw()
        )),
        None => lines.push(format!(
            "  polling: unknown code 0x{:02X} (byte {})",
            block.polling_raw(),
            m725_protocol::settings::POLLING_OFFSET
        )),
    }

    match block.debounce() {
        Some(debounce) => lines.push(format!(
            "  debounce: {} ms (byte {} = 0x{:02X})",
            debounce.ms(),
            DEBOUNCE_OFFSET,
            block.debounce_raw()
        )),
        None => lines.push(format!(
            "  debounce: unknown code 0x{:02X} (byte {})",
            block.debounce_raw(),
            DEBOUNCE_OFFSET
        )),
    }

    for field in SleepField::ALL {
        let raw = block.sleep_minutes(field);
        let offset = field.offset();
        match sleep_options(field).iter().copied().find(|option| option.minutes == raw) {
            Some(option) if option.confirmed => lines.push(format!(
                "  sleep {}: {} min (byte {} = 0x{:02X})",
                field.label(),
                raw,
                offset,
                raw
            )),
            Some(_) => lines.push(format!(
                "  sleep {}: {} min (byte {} = 0x{:02X}) [not captured]",
                field.label(),
                raw,
                offset,
                raw
            )),
            None => lines.push(format!(
                "  sleep {}: unlisted {} min (byte {} = 0x{:02X}, preserved)",
                field.label(),
                raw,
                offset,
                raw
            )),
        }
    }

    let active = block.active_preset_index();
    if (active as usize) < PRESET_COUNT {
        lines.push(format!(
            "  active preset: {} (Dpi{})",
            active + 1,
            active + 1
        ));
    } else {
        lines.push(format!(
            "  active preset: invalid index {active} (byte {ACTIVE_PRESET_OFFSET})"
        ));
    }

    for index in 0..PRESET_COUNT {
        let preset = block.preset(index).expect("preset index in range");
        let enabled = match preset.enabled_raw {
            0x00 => "[disabled]".to_string(),
            0x01 => "[enabled]".to_string(),
            other => format!("[enable byte 0x{other:02X}]"),
        };
        let dpi = match preset.dpi {
            Some(dpi) => format!("DPI {dpi} (encoded 0x{:04X})", preset.dpi_encoded),
            None => format!("DPI invalid encoding (0x{:04X})", preset.dpi_encoded),
        };
        lines.push(format!(
            "  Dpi{} {enabled}: {dpi}, second 0x{:04X} ({}), RGB #{:02X}{:02X}{:02X}",
            index + 1,
            preset.second_raw,
            preset.second_raw,
            preset.rgb[0],
            preset.rgb[1],
            preset.rgb[2],
        ));
    }

    lines.join("\n")
}

/// Decoded key map: one line per non-zero record, zero runs collapsed.
pub fn format_keymap(block: &KeyMapBlock) -> String {
    let mut lines: Vec<String> = vec!["keymap:".to_string()];
    let codes = block.codes();
    let mut i = 0;
    while i < codes.len() {
        if codes[i] == 0 {
            let start = i;
            while i < codes.len() && codes[i] == 0 {
                i += 1;
            }
            let end = i - 1;
            if start == end {
                lines.push(format!("  [{start}] 0x000000 (empty)"));
            } else {
                lines.push(format!("  [{start}..{end}] 0x000000 (empty)"));
            }
        } else {
            let code = codes[i];
            let desc = match decode_key_action(code) {
                Some(action) => format!(
                    "{} ({})",
                    action_display(action),
                    support_label(action_support(action))
                ),
                None => "unknown".to_string(),
            };
            lines.push(format!("  [{i}] 0x{code:06X} {desc}"));
            i += 1;
        }
    }
    lines.join("\n")
}

/// One enumerated HID device with a marker on the collections this tool opens.
pub fn format_device_summary(device: &DeviceSummary) -> String {
    let marker = if device.is_wired_config {
        " [WIRED CONFIG]"
    } else if device.is_receiver_config {
        " [RECEIVER CONFIG]"
    } else {
        ""
    };
    let product = match &device.product {
        Some(p) => format!("{p:?}"),
        None => "(unknown)".to_string(),
    };
    format!(
        "vid=0x{:04X} pid=0x{:04X} iface={} usage=0x{:04X}:0x{:04X}{marker} product={product} path={}",
        device.vendor_id,
        device.product_id,
        device.interface_number,
        device.usage_page,
        device.usage,
        device.path,
    )
}

/// Three-line `battery` command output: link, percentage and charging status.
pub fn format_battery_report(kind: LinkKind, reading: &BatteryReading) -> String {
    format!(
        "link: {}\nbattery: {}%\ncharging status: {}",
        kind.label(),
        reading.percent,
        reading.power.label()
    )
}

// ---------------------------------------------------------------------------
// Write packets (dry-run view) and read-back verification
// ---------------------------------------------------------------------------

/// Packet plan for a settings write over `mode`.
///
/// Wired: `[begin, op06 56@0, op06 30@56, end]` (4 packets). Receiver:
/// `[opAA, begin, opAA, op06 24@0, 24@24, 24@48, 14@72, opAA, end]` (9
/// packets; `receiver_write_2g`).
pub fn settings_write_packets_for(block: &SettingsBlock, mode: TransferMode) -> Vec<[u8; 64]> {
    match mode {
        TransferMode::Wired => {
            let chunks = write_settings_chunks(&block.write_bytes());
            vec![begin(), chunks[0], chunks[1], end()]
        }
        TransferMode::Receiver => {
            let chunks = write_settings_chunks_for(&block.write_bytes(), TransferMode::Receiver);
            vec![
                handshake(),
                begin(),
                handshake(),
                chunks[0],
                chunks[1],
                chunks[2],
                chunks[3],
                handshake(),
                end(),
            ]
        }
    }
}

/// The four wired packets a settings write sends: begin, two `op06` chunks,
/// end. Receiver writes use [`settings_write_packets_for`].
pub fn settings_write_packets(block: &SettingsBlock) -> Vec<[u8; 64]> {
    settings_write_packets_for(block, TransferMode::Wired)
}

/// Packet plan for a key-map write over `mode`.
///
/// Wired: two `op03` descriptor reads, begin, three `op09` chunks, end (7
/// packets; captured `08_button_map` save flow). Receiver: `opAA`, `op03`
/// 24@0+10@24, `opAA`, `op03` 24@0+10@24, `opAA`, begin, `opAA`, six `op09`
/// chunks (24×5 + 6@120), `opAA`, end (17 packets; `receiver_keymap_2g`).
pub fn keymap_write_packets_for(block: &KeyMapBlock, mode: TransferMode) -> Vec<[u8; 64]> {
    match mode {
        TransferMode::Wired => {
            let chunks = write_keymap_chunks(block.as_bytes());
            vec![
                read_descriptor(),
                read_descriptor(),
                begin(),
                chunks[0],
                chunks[1],
                chunks[2],
                end(),
            ]
        }
        TransferMode::Receiver => {
            let chunks = write_keymap_chunks_for(block.as_bytes(), TransferMode::Receiver);
            let desc = read_descriptor_for(TransferMode::Receiver);
            vec![
                handshake(),
                desc[0],
                desc[1],
                handshake(),
                desc[0],
                desc[1],
                handshake(),
                begin(),
                handshake(),
                chunks[0],
                chunks[1],
                chunks[2],
                chunks[3],
                chunks[4],
                chunks[5],
                handshake(),
                end(),
            ]
        }
    }
}

/// The seven wired packets a key-map write sends. Receiver writes use
/// [`keymap_write_packets_for`].
pub fn keymap_write_packets(block: &KeyMapBlock) -> Vec<[u8; 64]> {
    keymap_write_packets_for(block, TransferMode::Wired)
}

/// Result of comparing what was written with what the device read back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadbackVerdict {
    /// Read-back equals the written bytes exactly.
    Exact,
    /// The only differences are the four write-template bytes reading back as
    /// `0x00` instead of the `0x03` that every captured write carried there.
    OnlyWriteTemplateDiffers(Vec<ByteDiff>),
    /// A real byte did not stick.
    Mismatch(Vec<ByteDiff>),
}

/// Compare the 86-byte settings wire image with the settings read back.
///
/// Every captured write carried `0x03` at bytes 61, 62, 70 and 71 while every
/// captured read returned `0x00` there. A difference limited to exactly those
/// bytes (`03 -> 00`) is reported as [`ReadbackVerdict::OnlyWriteTemplateDiffers`];
/// any other difference is a [`ReadbackVerdict::Mismatch`].
pub fn verify_settings_readback(
    written_wire: &[u8; SETTINGS_LEN],
    read_back: &[u8; SETTINGS_LEN],
) -> ReadbackVerdict {
    let diffs = diff_bytes(written_wire, read_back);
    if diffs.is_empty() {
        return ReadbackVerdict::Exact;
    }
    let only_template = diffs.iter().all(|d| {
        WRITE_TEMPLATE_OFFSETS.contains(&d.offset) && d.old == WRITE_TEMPLATE_BYTE && d.new == 0x00
    });
    if only_template {
        ReadbackVerdict::OnlyWriteTemplateDiffers(diffs)
    } else {
        ReadbackVerdict::Mismatch(diffs)
    }
}

/// Compare the 126-byte key map written with the one read back; there is no
/// template exception here.
pub fn verify_keymap_readback(written: &[u8; KEYMAP_LEN], read_back: &[u8; KEYMAP_LEN]) -> ReadbackVerdict {
    let diffs = diff_bytes(written, read_back);
    if diffs.is_empty() {
        ReadbackVerdict::Exact
    } else {
        ReadbackVerdict::Mismatch(diffs)
    }
}

/// Outcome of reading the key map back after an `op09` write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeymapReadbackVerdict {
    /// Read-back equals the written block.
    Exact,
    /// Read-back still equals the block read before the write. Live testing on
    /// 2026-12-25 showed the mouse applies and persists `op09` writes while
    /// `op07` keeps returning the pre-write block (even after reconnecting), so
    /// this is the known stale-read-back case, not a failed write.
    StaleEqualsPrevious,
    /// Read-back is neither the written block nor the previous block.
    Mismatch(Vec<ByteDiff>),
}

/// Classify key-map read-back using the block read before the write as well as
/// the block that was written.
pub fn classify_keymap_readback(
    previous: &[u8; KEYMAP_LEN],
    expected: &[u8; KEYMAP_LEN],
    read_back: &[u8; KEYMAP_LEN],
) -> KeymapReadbackVerdict {
    if read_back == expected {
        KeymapReadbackVerdict::Exact
    } else if read_back == previous {
        KeymapReadbackVerdict::StaleEqualsPrevious
    } else {
        KeymapReadbackVerdict::Mismatch(diff_bytes(expected, read_back))
    }
}

// ---------------------------------------------------------------------------
// Planning: pure functions that turn current block + request into new block
// and a one-line summary. All range/gating checks live here so the binary and
// tests share one implementation.
// ---------------------------------------------------------------------------

fn preset_index(preset: u8) -> Result<usize, String> {
    if (1..=PRESET_COUNT as u8).contains(&preset) {
        Ok((preset - 1) as usize)
    } else {
        Err(format!(
            "preset must be 1..=5 (Dpi1..Dpi5), got {preset}"
        ))
    }
}

fn dpi_error_message(e: DpiError) -> String {
    match e {
        DpiError::NotMultipleOf50(v) => format!("DPI {v} is not a multiple of 50"),
        DpiError::OutOfRange(v) => {
            format!("DPI {v} is outside the range the formula can represent (50..=12800, multiples of 50)")
        }
        DpiError::Unverified(v) => format!(
            "DPI {v} is outside the confirmed range 400..=4050; pass --experimental to use the unverified formula encoding"
        ),
    }
}

fn sleep_options_list(field: SleepField) -> String {
    sleep_options(field)
        .iter()
        .map(|option| option.minutes.to_string())
        .collect::<Vec<_>>()
        .join(", ")
}

fn sleep_not_option_message(field: SleepField, minutes: u32) -> String {
    format!(
        "Sleep {}: {} min is not an option for {}; options are: {}",
        field.label(),
        minutes,
        field.label(),
        sleep_options_list(field)
    )
}

fn sleep_not_captured_message(field: SleepField, minutes: u32) -> String {
    format!(
        "Sleep {}: {} min was not captured; pass --experimental to use this uncaptured sleep option",
        field.label(),
        minutes
    )
}

fn sleep_error_message(e: SleepError) -> String {
    match e {
        SleepError::NotAnOption { field, minutes } => sleep_not_option_message(field, u32::from(minutes)),
        SleepError::NotCaptured { field, minutes } => sleep_not_captured_message(field, u32::from(minutes)),
    }
}

fn settings_error_message(e: SettingsError) -> String {
    match e {
        SettingsError::InvalidPresetIndex(i) => format!("invalid preset index {i} (expected 0..=4)"),
        SettingsError::InvalidActivePreset(v) => format!("invalid active preset value 0x{v:02X} (expected 0..=4)"),
        SettingsError::Dpi(d) => dpi_error_message(d),
        SettingsError::Sleep(e) => sleep_error_message(e),
    }
}

/// Plan a DPI change for one preset (1-based). Writes only the preset's first
/// u16; the second u16 and all other bytes are preserved.
pub fn plan_dpi_set(
    old: &SettingsBlock,
    preset: u8,
    dpi: u32,
    experimental: bool,
) -> Result<(SettingsBlock, String), String> {
    let index = preset_index(preset)?;
    let before = old.preset(index).map_err(settings_error_message)?;
    let mut new = old.clone();
    let result = if experimental {
        new.set_preset_dpi_unverified(index, dpi)
    } else {
        new.set_preset_dpi(index, dpi)
    };
    result.map_err(settings_error_message)?;

    if new == *old {
        return Ok((
            new,
            format!("Dpi{preset} (preset {index}): already {dpi} DPI (no change)"),
        ));
    }

    let before_desc = match before.dpi {
        Some(d) => format!("{d} DPI"),
        None => format!("invalid DPI encoding (0x{:04X})", before.dpi_encoded),
    };
    let suffix = if !(DPI_CONFIRMED_MIN..=DPI_CONFIRMED_MAX).contains(&dpi) {
        " [experimental formula value]"
    } else {
        ""
    };
    Ok((
        new,
        format!("Dpi{preset} (preset {index}): {before_desc} -> {dpi} DPI{suffix}"),
    ))
}

/// Plan enabling or disabling preset `preset` (1-based). Touches only its
/// enable byte.
pub fn plan_dpi_enable(
    old: &SettingsBlock,
    preset: u8,
    enabled: bool,
) -> Result<(SettingsBlock, String), String> {
    let index = preset_index(preset)?;
    let before = old.preset(index).map_err(settings_error_message)?;
    if before.is_enabled() == enabled {
        let state = if enabled { "enabled" } else { "disabled" };
        return Ok((old.clone(), format!("Dpi{preset}: already {state} (no change)")));
    }
    let mut new = old.clone();
    new.set_preset_enabled(index, enabled)
        .map_err(settings_error_message)?;
    let verb = if enabled {
        "disabled -> enabled"
    } else {
        "enabled -> disabled"
    };
    Ok((new, format!("Dpi{preset}: {verb}")))
}

/// Plan changing the active preset (1-based). Sets the 0-based index byte 12.
pub fn plan_active_preset(old: &SettingsBlock, preset: u8) -> Result<(SettingsBlock, String), String> {
    let index = preset_index(preset)?;
    let old_raw = old.active_preset_index();
    if old_raw as usize == index {
        return Ok((
            old.clone(),
            format!("active preset: already Dpi{preset} (no change)"),
        ));
    }
    let old_desc = if (old_raw as usize) < PRESET_COUNT {
        format!("Dpi{}", old_raw + 1)
    } else {
        format!("invalid index {old_raw}")
    };
    let mut new = old.clone();
    new.set_active_preset(index as u8).map_err(settings_error_message)?;
    Ok((new, format!("active preset: {old_desc} -> Dpi{preset}")))
}

/// Resolve a CLI polling-rate argument to a confirmed [`PollingRate`].
pub fn resolve_polling_rate(rate: u32) -> Result<PollingRate, String> {
    match rate {
        125 => Ok(PollingRate::Hz125),
        250 => Ok(PollingRate::Hz250),
        500 => Ok(PollingRate::Hz500),
        1000 => Ok(PollingRate::Hz1000),
        other => Err(format!(
            "unsupported polling rate {other} Hz; supported rates: 125, 250, 500, 1000"
        )),
    }
}

/// Plan a polling-rate change. The confirmed rates 125, 250, 500 and 1000 Hz
/// are accepted; touches only byte 11.
pub fn plan_polling_set(old: &SettingsBlock, rate: u32) -> Result<(SettingsBlock, String), String> {
    let target = resolve_polling_rate(rate)?;
    if old.polling_raw() == target.code() {
        return Ok((
            old.clone(),
            format!("polling: already {rate} Hz (no change)"),
        ));
    }
    let before_desc = match old.polling() {
        Some(r) => format!("{} Hz", r.hz()),
        None => format!("unknown code 0x{:02X}", old.polling_raw()),
    };
    let mut new = old.clone();
    new.set_polling(target);
    Ok((new, format!("polling: {before_desc} -> {rate} Hz")))
}

/// Plan a debounce change. The confirmed values 6, 8 and 12 ms are accepted;
/// touches only byte 81.
pub fn plan_debounce_set(old: &SettingsBlock, ms: u32) -> Result<(SettingsBlock, String), String> {
    let target = match ms {
        6 => Debounce::Ms6,
        8 => Debounce::Ms8,
        12 => Debounce::Ms12,
        other => {
            return Err(format!(
                "unsupported debounce {other} ms; supported values: 6, 8, 12"
            ));
        }
    };
    if old.debounce_raw() == target.code() {
        return Ok((
            old.clone(),
            format!("Debounce: already {ms} ms (no change)"),
        ));
    }
    let before_desc = match old.debounce() {
        Some(debounce) => format!("{} ms", debounce.ms()),
        None => format!("unknown code 0x{:02X}", old.debounce_raw()),
    };
    let mut new = old.clone();
    new.set_debounce(target);
    Ok((new, format!("Debounce: {before_desc} -> {ms} ms")))
}

/// Plan a sleep-timer change for `field`. Values outside that field's original
/// option list are rejected before any gating; listed but uncaptured options
/// require `experimental`. Touches only the field's byte (77..=80).
pub fn plan_sleep_set(
    old: &SettingsBlock,
    field: SleepField,
    minutes: u32,
    experimental: bool,
) -> Result<(SettingsBlock, String), String> {
    let Some(option) = sleep_options(field)
        .iter()
        .copied()
        .find(|option| u32::from(option.minutes) == minutes)
    else {
        return Err(sleep_not_option_message(field, minutes));
    };
    if !option.confirmed && !experimental {
        return Err(sleep_not_captured_message(field, minutes));
    }
    let before = old.sleep_minutes(field);
    let mut new = old.clone();
    let result = if experimental {
        new.set_sleep_minutes_unverified(field, option.minutes)
    } else {
        new.set_sleep_minutes(field, option.minutes)
    };
    result.map_err(settings_error_message)?;

    if new == *old {
        return Ok((
            new,
            format!("Sleep {}: already {} min (no change)", field.label(), minutes),
        ));
    }
    let suffix = if option.confirmed { "" } else { " [experimental]" };
    Ok((
        new,
        format!(
            "Sleep {}: {} min -> {} min{}",
            field.label(),
            before,
            minutes,
            suffix
        ),
    ))
}

/// Plan an RGB colour change for preset `preset` (1-based). Always gated by
/// `experimental`: custom colours were never produced by the original app, so
/// writing them is guesswork.
pub fn plan_rgb_set(
    old: &SettingsBlock,
    preset: u8,
    rgb: [u8; 3],
    experimental: bool,
) -> Result<(SettingsBlock, String), String> {
    let index = preset_index(preset)?;
    if !experimental {
        return Err(format!(
            "writing RGB for Dpi{preset} is experimental (only fixed per-preset colours were captured); pass --experimental to allow it"
        ));
    }
    let before = old.preset(index).map_err(settings_error_message)?;
    let mut new = old.clone();
    new.set_preset_rgb(index, rgb).map_err(settings_error_message)?;
    let show = |c: [u8; 3]| format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2]);
    if before.rgb == rgb {
        return Ok((
            new,
            format!("Dpi{preset}: RGB already {} (no change)", show(rgb)),
        ));
    }
    Ok((
        new,
        format!(
            "Dpi{preset}: RGB {} -> {} [experimental]",
            show(before.rgb),
            show(rgb)
        ),
    ))
}

/// Plan reassigning key-map record `record` (0..=41) to a typed action.
///
/// Only confirmed actions may be written without `experimental`; live-tested
/// (Back, Right click, Middle click) and experimental (custom Fire parameters,
/// uncaptured keyboard combinations, Win modifier) actions need it. Encodes via
/// [`encode_key_action`] and replaces only the record's 3 bytes.
pub fn plan_keymap_set(
    old: &KeyMapBlock,
    record: usize,
    action: KeyAction,
    experimental: bool,
) -> Result<(KeyMapBlock, String), String> {
    if record >= KEYMAP_RECORDS {
        return Err(format!(
            "record must be 0..={} (got {record})",
            KEYMAP_RECORDS - 1
        ));
    }
    if !action_write_allowed(action, experimental) {
        return Err(format!(
            "key action {} is {}; pass --experimental to write it",
            action_display(action),
            support_label(action_support(action))
        ));
    }
    let code = encode_key_action(action).map_err(|e| format!("could not encode key action: {e:?}"))?;
    let old_code = old.code(record).expect("record index checked");
    let mut new = old.clone();
    new.set_code(record, code)
        .map_err(|e| format!("could not write key code 0x{code:06X}: {e:?}"))?;
    if old_code == code {
        return Ok((
            new,
            format!(
                "record {record}: already {} (no change)",
                record_description(code)
            ),
        ));
    }
    Ok((
        new,
        format!(
            "record {record}: {} -> {}",
            record_description(old_code),
            record_description(code)
        ),
    ))
}
