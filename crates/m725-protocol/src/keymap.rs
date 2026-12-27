//! 126-byte key-map block (`op07` read / `op09` write): 42 x 3-byte records,
//! plus the typed action codec for the codes documented in `PROTOCOL.md`
//! section 5.2.
//!
//! `KeyMapBlock` stores the raw bytes and never interprets them. The action
//! helpers ([`encode_key_action`], [`decode_key_action`], [`action_support`],
//! [`action_display`]) are the single source of truth for which codes have a
//! known meaning, how strong the evidence for them is, and how they are shown.

use crate::ops::{KEYMAP_LEN, KEYMAP_RECORDS};

/// Errors from key-map record access.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyMapError {
    InvalidRecordIndex(usize),
    CodeOutOfRange(u32),
}

/// Wire code encoding: 3 bytes, most significant first (`b0<<16 | b1<<8 | b2`).
pub fn decode_key_code(bytes: [u8; 3]) -> u32 {
    ((bytes[0] as u32) << 16) | ((bytes[1] as u32) << 8) | bytes[2] as u32
}

/// Inverse of [`decode_key_code`]; codes are 24-bit values.
pub fn encode_key_code(code: u32) -> Result<[u8; 3], KeyMapError> {
    if code > 0x00FF_FFFF {
        return Err(KeyMapError::CodeOutOfRange(code));
    }
    Ok([(code >> 16) as u8, (code >> 8) as u8, code as u8])
}

/// The 126-byte key-map block with read-modify-write record accessors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyMapBlock {
    bytes: [u8; KEYMAP_LEN],
}

impl KeyMapBlock {
    pub fn from_bytes(bytes: [u8; KEYMAP_LEN]) -> Self {
        Self { bytes }
    }

    pub fn as_bytes(&self) -> &[u8; KEYMAP_LEN] {
        &self.bytes
    }

    /// Decoded assignment code of record `index` (0..42).
    pub fn code(&self, index: usize) -> Result<u32, KeyMapError> {
        if index >= KEYMAP_RECORDS {
            return Err(KeyMapError::InvalidRecordIndex(index));
        }
        let o = index * 3;
        Ok(decode_key_code([self.bytes[o], self.bytes[o + 1], self.bytes[o + 2]]))
    }

    /// Replace only the 3 bytes of record `index`; all other records and bytes
    /// are preserved verbatim.
    pub fn set_code(&mut self, index: usize, code: u32) -> Result<(), KeyMapError> {
        if index >= KEYMAP_RECORDS {
            return Err(KeyMapError::InvalidRecordIndex(index));
        }
        let encoded = encode_key_code(code)?;
        let o = index * 3;
        self.bytes[o..o + 3].copy_from_slice(&encoded);
        Ok(())
    }

    /// All 42 decoded assignment codes.
    pub fn codes(&self) -> [u32; KEYMAP_RECORDS] {
        let mut out = [0u32; KEYMAP_RECORDS];
        for (i, slot) in out.iter_mut().enumerate() {
            let o = i * 3;
            *slot = decode_key_code([self.bytes[o], self.bytes[o + 1], self.bytes[o + 2]]);
        }
        out
    }
}

/// Evidence level for a key action (`PROTOCOL.md` section 5.2).
///
/// Only [`Support::Confirmed`] actions may be written without an explicit
/// experimental opt-in; both `LiveTested` and `Experimental` require it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Support {
    /// Observed on the wire in the captures (or stated by the user for the
    /// side-button forward label).
    Confirmed,
    /// Existing Right/Middle/Back mouse mappings, verified by a live write
    /// test rather than seen in the passive captures. Requires the explicit
    /// experimental opt-in in tools that write.
    LiveTested,
    /// Extrapolated from the protocol layout or standard USB HID tables; not
    /// individually captured on this mouse. Requires the experimental opt-in
    /// in tools that write.
    Experimental,
}

/// A fixed-action key code.
///
/// Copy and Undo were captured on the wire (`29`, `38`); Play/Pause and
/// Volume + were captured earlier. DPI + / DPI - and the other 16 multimedia
/// entries use the original app's own lookup tables (file offset `0x2D062C`,
/// 18 entries; DPI + / DPI - in the default key map and built-in app data) but
/// were not captured on this mouse. The other Office entries use the original
/// app's fixed lookup table (file offset `0x2D0338`, 11 entries: `20 10 UU`
/// for each shortcut). All uncaptured entries remain [`Support::Experimental`]
/// until verified.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FixedAction {
    LeftClick,
    MiddleClick,
    RightClick,
    Back,
    Forward,
    DpiPlus,
    DpiMinus,
    DpiCycle,
    OpenPlayer,
    PlayPause,
    Stop,
    PreTrack,
    NextTrack,
    VolumeMinus,
    VolumePlus,
    Mute,
    WwwHome,
    WwwRefresh,
    WwwStop,
    WwwBack,
    WwwForward,
    WwwFavorites,
    WwwSearch,
    MyComputer,
    Calculator,
    Email,
    Sleep,
    WakeUp,
    Power,
    Open,
    New,
    Undo,
    Save,
    Copy,
    Cut,
    Paste,
    Find,
    SelectAll,
    ZoomOut,
    ZoomIn,
}

impl FixedAction {
    /// Every fixed action, in display/menu order (mouse, DPI, multimedia,
    /// system, then Office in the original app's dropdown order).
    pub const ALL: &'static [FixedAction] = &[
        FixedAction::LeftClick,
        FixedAction::MiddleClick,
        FixedAction::RightClick,
        FixedAction::Back,
        FixedAction::Forward,
        FixedAction::DpiPlus,
        FixedAction::DpiMinus,
        FixedAction::DpiCycle,
        FixedAction::OpenPlayer,
        FixedAction::PlayPause,
        FixedAction::Stop,
        FixedAction::PreTrack,
        FixedAction::NextTrack,
        FixedAction::VolumeMinus,
        FixedAction::VolumePlus,
        FixedAction::Mute,
        FixedAction::WwwHome,
        FixedAction::WwwRefresh,
        FixedAction::WwwStop,
        FixedAction::WwwBack,
        FixedAction::WwwForward,
        FixedAction::WwwFavorites,
        FixedAction::WwwSearch,
        FixedAction::MyComputer,
        FixedAction::Calculator,
        FixedAction::Email,
        FixedAction::Sleep,
        FixedAction::WakeUp,
        FixedAction::Power,
        FixedAction::Open,
        FixedAction::New,
        FixedAction::Undo,
        FixedAction::Save,
        FixedAction::Copy,
        FixedAction::Cut,
        FixedAction::Paste,
        FixedAction::Find,
        FixedAction::SelectAll,
        FixedAction::ZoomOut,
        FixedAction::ZoomIn,
    ];

    /// 24-bit wire code (`PROTOCOL.md` section 5.2).
    pub fn code(self) -> u32 {
        match self {
            FixedAction::LeftClick => 0x100100,
            FixedAction::MiddleClick => 0x100400,
            FixedAction::RightClick => 0x100200,
            FixedAction::Back => 0x100800,
            FixedAction::Forward => 0x101000,
            FixedAction::DpiPlus => 0x130100,
            FixedAction::DpiMinus => 0x130200,
            FixedAction::DpiCycle => 0x130300,
            FixedAction::OpenPlayer => 0x308301,
            FixedAction::PlayPause => 0x30CD00,
            FixedAction::Stop => 0x30B700,
            FixedAction::PreTrack => 0x30B600,
            FixedAction::NextTrack => 0x30B500,
            FixedAction::VolumeMinus => 0x30EA00,
            FixedAction::VolumePlus => 0x30E900,
            FixedAction::Mute => 0x30E200,
            FixedAction::WwwHome => 0x302302,
            FixedAction::WwwRefresh => 0x302702,
            FixedAction::WwwStop => 0x302602,
            FixedAction::WwwBack => 0x302402,
            FixedAction::WwwForward => 0x302502,
            FixedAction::WwwFavorites => 0x302A02,
            FixedAction::WwwSearch => 0x302102,
            FixedAction::MyComputer => 0x309401,
            FixedAction::Calculator => 0x309201,
            FixedAction::Email => 0x308A01,
            FixedAction::Sleep => 0x400100,
            FixedAction::WakeUp => 0x400200,
            FixedAction::Power => 0x400400,
            FixedAction::Open => 0x201012,
            FixedAction::New => 0x201011,
            FixedAction::Undo => 0x20101D,
            FixedAction::Save => 0x201016,
            FixedAction::Copy => 0x201006,
            FixedAction::Cut => 0x20101B,
            FixedAction::Paste => 0x201019,
            FixedAction::Find => 0x201009,
            FixedAction::SelectAll => 0x201004,
            FixedAction::ZoomOut => 0x20102D,
            FixedAction::ZoomIn => 0x20102E,
        }
    }

    /// Exact lowercase CLI identifier.
    pub fn name(self) -> &'static str {
        match self {
            FixedAction::LeftClick => "left-click",
            FixedAction::MiddleClick => "middle-click",
            FixedAction::RightClick => "right-click",
            FixedAction::Back => "back",
            FixedAction::Forward => "forward",
            FixedAction::DpiPlus => "dpi-plus",
            FixedAction::DpiMinus => "dpi-minus",
            FixedAction::DpiCycle => "dpi-cycle",
            FixedAction::OpenPlayer => "open-player",
            FixedAction::PlayPause => "play-pause",
            FixedAction::Stop => "stop",
            FixedAction::PreTrack => "pre-track",
            FixedAction::NextTrack => "next-track",
            FixedAction::VolumeMinus => "volume-minus",
            FixedAction::VolumePlus => "volume-plus",
            FixedAction::Mute => "mute",
            FixedAction::WwwHome => "www-home",
            FixedAction::WwwRefresh => "www-refresh",
            FixedAction::WwwStop => "www-stop",
            FixedAction::WwwBack => "www-back",
            FixedAction::WwwForward => "www-forward",
            FixedAction::WwwFavorites => "www-favorites",
            FixedAction::WwwSearch => "www-search",
            FixedAction::MyComputer => "my-computer",
            FixedAction::Calculator => "calculator",
            FixedAction::Email => "email",
            FixedAction::Sleep => "sleep",
            FixedAction::WakeUp => "wake-up",
            FixedAction::Power => "power",
            FixedAction::Open => "open",
            FixedAction::New => "new",
            FixedAction::Undo => "undo",
            FixedAction::Save => "save",
            FixedAction::Copy => "copy",
            FixedAction::Cut => "cut",
            FixedAction::Paste => "paste",
            FixedAction::Find => "find",
            FixedAction::SelectAll => "select-all",
            FixedAction::ZoomOut => "zoom-out",
            FixedAction::ZoomIn => "zoom-in",
        }
    }

    /// Human-readable label for review/display surfaces.
    pub fn display(self) -> &'static str {
        match self {
            FixedAction::LeftClick => "Left click",
            FixedAction::MiddleClick => "Middle click",
            FixedAction::RightClick => "Right click",
            FixedAction::Back => "Back",
            FixedAction::Forward => "Forward",
            FixedAction::DpiPlus => "DPI +",
            FixedAction::DpiMinus => "DPI -",
            FixedAction::DpiCycle => "DPI Cycle",
            FixedAction::OpenPlayer => "Open Player",
            FixedAction::PlayPause => "Play/Pause",
            FixedAction::Stop => "Stop",
            FixedAction::PreTrack => "Pre Track",
            FixedAction::NextTrack => "Next Track",
            FixedAction::VolumeMinus => "Volume -",
            FixedAction::VolumePlus => "Volume +",
            FixedAction::Mute => "Mute",
            FixedAction::WwwHome => "WWW Home",
            FixedAction::WwwRefresh => "WWW Refresh",
            FixedAction::WwwStop => "WWW Stop",
            FixedAction::WwwBack => "WWW Back",
            FixedAction::WwwForward => "WWW Forward",
            FixedAction::WwwFavorites => "WWW Favorites",
            FixedAction::WwwSearch => "WWW Search",
            FixedAction::MyComputer => "My Computer",
            FixedAction::Calculator => "Calculator",
            FixedAction::Email => "Email",
            FixedAction::Sleep => "Sleep",
            FixedAction::WakeUp => "Wake Up",
            FixedAction::Power => "Power",
            FixedAction::Open => "Open",
            FixedAction::New => "New",
            FixedAction::Undo => "Undo",
            FixedAction::Save => "Save",
            FixedAction::Copy => "Copy",
            FixedAction::Cut => "Cut",
            FixedAction::Paste => "Paste",
            FixedAction::Find => "Find",
            FixedAction::SelectAll => "Select All",
            FixedAction::ZoomOut => "Zoom Out",
            FixedAction::ZoomIn => "Zoom In",
        }
    }

    /// Evidence level: Right/Middle/Back are live-tested; Left click, Forward,
    /// DPI Cycle, Play/Pause, Volume +, Sleep, Wake Up, Power, Undo and Copy
    /// were captured on the wire; everything else comes from the original
    /// app's static tables/default data and has not been captured on this mouse.
    pub fn support(self) -> Support {
        match self {
            FixedAction::MiddleClick | FixedAction::RightClick | FixedAction::Back => {
                Support::LiveTested
            }
            FixedAction::LeftClick
            | FixedAction::Forward
            | FixedAction::DpiCycle
            | FixedAction::PlayPause
            | FixedAction::VolumePlus
            | FixedAction::Sleep
            | FixedAction::WakeUp
            | FixedAction::Power
            | FixedAction::Undo
            | FixedAction::Copy => Support::Confirmed,
            _ => Support::Experimental,
        }
    }

    fn from_code(code: u32) -> Option<Self> {
        Self::ALL.iter().copied().find(|action| action.code() == code)
    }
}

const fn key(usage: u8, name: &'static str, label: &'static str) -> KeyboardKey {
    KeyboardKey { usage, name, label }
}

/// One key in the curated USB HID Keyboard usage table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyboardKey {
    pub usage: u8,
    pub name: &'static str,
    pub label: &'static str,
}

/// Curated standard USB HID Keyboard usages (106 keys: letters, digits, editing
/// and punctuation, function and navigation keys, number pad, and international
/// keys). These are every non-modifier record in the original app's keyboard
/// table (file offset `0x2D0380`; the 8 modifier-only records are not encodable
/// by this codec and are preserved verbatim on read). Any usage outside this
/// table is unsupported/read-only.
pub const KEYBOARD_KEYS: &[KeyboardKey] = &[
    // Letters a..z = 0x04..=0x1D.
    key(0x04, "a", "A"),
    key(0x05, "b", "B"),
    key(0x06, "c", "C"),
    key(0x07, "d", "D"),
    key(0x08, "e", "E"),
    key(0x09, "f", "F"),
    key(0x0A, "g", "G"),
    key(0x0B, "h", "H"),
    key(0x0C, "i", "I"),
    key(0x0D, "j", "J"),
    key(0x0E, "k", "K"),
    key(0x0F, "l", "L"),
    key(0x10, "m", "M"),
    key(0x11, "n", "N"),
    key(0x12, "o", "O"),
    key(0x13, "p", "P"),
    key(0x14, "q", "Q"),
    key(0x15, "r", "R"),
    key(0x16, "s", "S"),
    key(0x17, "t", "T"),
    key(0x18, "u", "U"),
    key(0x19, "v", "V"),
    key(0x1A, "w", "W"),
    key(0x1B, "x", "X"),
    key(0x1C, "y", "Y"),
    key(0x1D, "z", "Z"),
    // Digits 1..9 = 0x1E..=0x26, 0 = 0x27.
    key(0x27, "0", "0"),
    key(0x1E, "1", "1"),
    key(0x1F, "2", "2"),
    key(0x20, "3", "3"),
    key(0x21, "4", "4"),
    key(0x22, "5", "5"),
    key(0x23, "6", "6"),
    key(0x24, "7", "7"),
    key(0x25, "8", "8"),
    key(0x26, "9", "9"),
    // Editing and punctuation.
    key(0x28, "enter", "Enter"),
    key(0x29, "escape", "Escape"),
    key(0x2A, "backspace", "Backspace"),
    key(0x2B, "tab", "Tab"),
    key(0x2C, "space", "Space"),
    key(0x2D, "minus", "Minus"),
    key(0x2E, "equal", "Equal"),
    key(0x2F, "left-bracket", "Left Bracket"),
    key(0x30, "right-bracket", "Right Bracket"),
    key(0x31, "backslash", "Backslash"),
    key(0x32, "non-us-hash", "Non-US Hash"),
    key(0x33, "semicolon", "Semicolon"),
    key(0x34, "quote", "Quote"),
    key(0x35, "grave", "Grave"),
    key(0x36, "comma", "Comma"),
    key(0x37, "period", "Period"),
    key(0x38, "slash", "Slash"),
    key(0x39, "caps-lock", "Caps Lock"),
    // Function keys F1..F12 = 0x3A..=0x45.
    key(0x3A, "f1", "F1"),
    key(0x3B, "f2", "F2"),
    key(0x3C, "f3", "F3"),
    key(0x3D, "f4", "F4"),
    key(0x3E, "f5", "F5"),
    key(0x3F, "f6", "F6"),
    key(0x40, "f7", "F7"),
    key(0x41, "f8", "F8"),
    key(0x42, "f9", "F9"),
    key(0x43, "f10", "F10"),
    key(0x44, "f11", "F11"),
    key(0x45, "f12", "F12"),
    // Navigation and system keys.
    key(0x46, "print-screen", "Print Screen"),
    key(0x47, "scroll-lock", "Scroll Lock"),
    key(0x48, "pause", "Pause"),
    key(0x49, "insert", "Insert"),
    key(0x4A, "home", "Home"),
    key(0x4B, "page-up", "Page Up"),
    key(0x4C, "delete", "Delete"),
    key(0x4D, "end", "End"),
    key(0x4E, "page-down", "Page Down"),
    key(0x4F, "right", "Right Arrow"),
    key(0x50, "left", "Left Arrow"),
    key(0x51, "down", "Down Arrow"),
    key(0x52, "up", "Up Arrow"),
    key(0x53, "num-lock", "Num Lock"),
    // Number pad: 0x54..=0x63 (operators, digits, decimal).
    key(0x54, "num-slash", "Num /"),
    key(0x55, "num-asterisk", "Num *"),
    key(0x56, "num-minus", "Num -"),
    key(0x57, "num-plus", "Num +"),
    key(0x58, "num-enter", "Num Enter"),
    key(0x59, "num-1", "Num 1"),
    key(0x5A, "num-2", "Num 2"),
    key(0x5B, "num-3", "Num 3"),
    key(0x5C, "num-4", "Num 4"),
    key(0x5D, "num-5", "Num 5"),
    key(0x5E, "num-6", "Num 6"),
    key(0x5F, "num-7", "Num 7"),
    key(0x60, "num-8", "Num 8"),
    key(0x61, "num-9", "Num 9"),
    key(0x62, "num-0", "Num 0"),
    key(0x63, "num-decimal", "Decimal"),
    // International, application, and keypad-comma usages.
    key(0x64, "non-us-backslash", "Non-US Backslash"),
    key(0x65, "application", "App"),
    key(0x85, "keypad-comma", "Keypad Comma"),
    key(0x87, "international-1", "International 1"),
    key(0x88, "international-2", "International 2"),
    key(0x89, "international-3", "International 3"),
    key(0x8A, "international-4", "International 4"),
    key(0x8B, "international-5", "International 5"),
    key(0x90, "lang-1", "LANG 1"),
    key(0x91, "lang-2", "LANG 2"),
];

/// Look up a curated keyboard key by its exact lowercase name.
pub fn keyboard_key_by_name(name: &str) -> Option<KeyboardKey> {
    KEYBOARD_KEYS.iter().copied().find(|key| key.name == name)
}

/// Look up a curated keyboard key by its USB HID Keyboard usage byte.
pub fn keyboard_key_by_usage(usage: u8) -> Option<KeyboardKey> {
    KEYBOARD_KEYS.iter().copied().find(|key| key.usage == usage)
}

/// Keyboard modifier bitmask (`Ctrl` `0x01`, `Shift` `0x02`, `Alt` `0x04`,
/// `Win` `0x08`). Only the low four bits are valid; `Win` is experimental.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyboardModifiers(u8);

impl KeyboardModifiers {
    pub const CTRL: Self = Self(0x01);
    pub const SHIFT: Self = Self(0x02);
    pub const ALT: Self = Self(0x04);
    pub const WIN: Self = Self(0x08);

    /// Raw modifier bits (`0x00..=0x0F`).
    pub fn bits(self) -> u8 {
        self.0
    }

    /// Build from raw bits; only `0x00..=0x0F` is valid.
    pub fn from_bits(bits: u8) -> Option<Self> {
        if bits <= 0x0F {
            Some(Self(bits))
        } else {
            None
        }
    }

    /// True when every bit set in `other` is also set in `self`.
    pub fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// Bitwise union of two modifier sets.
    pub fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

/// A typed key-map action: a fixed code, a Fire key sequence, or a standard
/// keyboard key with modifiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyAction {
    Fixed(FixedAction),
    Fire { interval_ms: u8, count: u8 },
    Keyboard { modifiers: KeyboardModifiers, key: KeyboardKey },
}

/// Error from encoding a [`KeyAction`] that has no valid wire form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyActionError {
    FireZeroInterval,
    FireZeroCount,
    KeyboardModifierBits(u8),
    KeyboardUsage(u8),
}

/// Encode an action to its 24-bit wire code.
///
/// Fire needs a non-zero interval and key count. Keyboard needs modifier bits
/// in `0x00..=0x0F` and a usage from [`KEYBOARD_KEYS`].
pub fn encode_key_action(action: KeyAction) -> Result<u32, KeyActionError> {
    match action {
        KeyAction::Fixed(fixed) => Ok(fixed.code()),
        KeyAction::Fire { interval_ms, count } => {
            if interval_ms == 0 {
                return Err(KeyActionError::FireZeroInterval);
            }
            if count == 0 {
                return Err(KeyActionError::FireZeroCount);
            }
            Ok(0x140000 | ((interval_ms as u32) << 8) | count as u32)
        }
        KeyAction::Keyboard { modifiers, key } => {
            let bits = modifiers.bits();
            if bits > 0x0F {
                return Err(KeyActionError::KeyboardModifierBits(bits));
            }
            if keyboard_key_by_usage(key.usage).is_none() {
                return Err(KeyActionError::KeyboardUsage(key.usage));
            }
            Ok(0x200000 | ((bits as u32) << 8) | key.usage as u32)
        }
    }
}

/// Decode a 24-bit wire code into a known action, or `None` for zero, macro
/// references, unsupported prefixes and usages outside the curated table.
pub fn decode_key_action(code: u32) -> Option<KeyAction> {
    if code > 0x00FF_FFFF {
        return None;
    }
    if let Some(fixed) = FixedAction::from_code(code) {
        return Some(KeyAction::Fixed(fixed));
    }
    let b0 = (code >> 16) as u8;
    let b1 = (code >> 8) as u8;
    let b2 = code as u8;
    match b0 {
        // Fire: 0x14 II NN, both bytes non-zero.
        0x14 if b1 != 0 && b2 != 0 => Some(KeyAction::Fire { interval_ms: b1, count: b2 }),
        // Standard keyboard: 0x20 MM UU with MM in 0x00..=0x0F. Office codes
        // use 0x10 as a marker and were already handled by the fixed lookup.
        0x20 => {
            let modifiers = KeyboardModifiers::from_bits(b1)?;
            let key = keyboard_key_by_usage(b2)?;
            Some(KeyAction::Keyboard { modifiers, key })
        }
        _ => None,
    }
}

/// Evidence level for an action. Captured actions are confirmed; fixed
/// Right/Middle/Back are live-tested; every other Fire/Keyboard shape is
/// experimental.
pub fn action_support(action: KeyAction) -> Support {
    match action {
        KeyAction::Fixed(fixed) => fixed.support(),
        KeyAction::Fire { interval_ms, count } => {
            if matches!((interval_ms, count), (50, 2) | (10, 3)) {
                Support::Confirmed
            } else {
                Support::Experimental
            }
        }
        KeyAction::Keyboard { modifiers, key } => {
            if matches!(
                (modifiers.bits(), key.usage),
                (0x00, 0x04) | (0x01, 0x05) | (0x02, 0x05) | (0x04, 0x05)
            ) {
                Support::Confirmed
            } else {
                Support::Experimental
            }
        }
    }
}

/// Human-readable description of an action: fixed labels from
/// [`FixedAction::display`], `"Fire {interval} ms / {count} keys"`, and
/// `"Keyboard [Ctrl + Shift + Alt + Win + ]{key}"` in that modifier order.
pub fn action_display(action: KeyAction) -> String {
    match action {
        KeyAction::Fixed(fixed) => fixed.display().to_string(),
        KeyAction::Fire { interval_ms, count } => format!("Fire {interval_ms} ms / {count} keys"),
        KeyAction::Keyboard { modifiers, key } => {
            let mut parts: Vec<&'static str> = Vec::with_capacity(4);
            if modifiers.contains(KeyboardModifiers::CTRL) {
                parts.push("Ctrl");
            }
            if modifiers.contains(KeyboardModifiers::SHIFT) {
                parts.push("Shift");
            }
            if modifiers.contains(KeyboardModifiers::ALT) {
                parts.push("Alt");
            }
            if modifiers.contains(KeyboardModifiers::WIN) {
                parts.push("Win");
            }
            if parts.is_empty() {
                format!("Keyboard {}", key.label)
            } else {
                format!("Keyboard {} + {}", parts.join(" + "), key.label)
            }
        }
    }
}

/// Display name and evidence level for a known fixed key code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyCodeInfo {
    pub code: u32,
    pub name: &'static str,
    pub support: Support,
}

/// The fixed-action table: 40 fixed actions, one entry each, matching
/// [`FixedAction::ALL`]. Fire and standard keyboard shapes are handled by
/// [`decode_key_action`] and are not listed here. Codes not in this table
/// are unknown to the legacy fixed helper and are only preserved on read.
pub const KNOWN_KEY_CODES: &[KeyCodeInfo] = &[
    KeyCodeInfo { code: 0x100100, name: "left-click", support: Support::Confirmed },
    KeyCodeInfo { code: 0x100400, name: "middle-click", support: Support::LiveTested },
    KeyCodeInfo { code: 0x100200, name: "right-click", support: Support::LiveTested },
    KeyCodeInfo { code: 0x100800, name: "back", support: Support::LiveTested },
    KeyCodeInfo { code: 0x101000, name: "forward", support: Support::Confirmed },
    KeyCodeInfo { code: 0x130100, name: "dpi-plus", support: Support::Experimental },
    KeyCodeInfo { code: 0x130200, name: "dpi-minus", support: Support::Experimental },
    KeyCodeInfo { code: 0x130300, name: "dpi-cycle", support: Support::Confirmed },
    KeyCodeInfo { code: 0x308301, name: "open-player", support: Support::Experimental },
    KeyCodeInfo { code: 0x30CD00, name: "play-pause", support: Support::Confirmed },
    KeyCodeInfo { code: 0x30B700, name: "stop", support: Support::Experimental },
    KeyCodeInfo { code: 0x30B600, name: "pre-track", support: Support::Experimental },
    KeyCodeInfo { code: 0x30B500, name: "next-track", support: Support::Experimental },
    KeyCodeInfo { code: 0x30EA00, name: "volume-minus", support: Support::Experimental },
    KeyCodeInfo { code: 0x30E900, name: "volume-plus", support: Support::Confirmed },
    KeyCodeInfo { code: 0x30E200, name: "mute", support: Support::Experimental },
    KeyCodeInfo { code: 0x302302, name: "www-home", support: Support::Experimental },
    KeyCodeInfo { code: 0x302702, name: "www-refresh", support: Support::Experimental },
    KeyCodeInfo { code: 0x302602, name: "www-stop", support: Support::Experimental },
    KeyCodeInfo { code: 0x302402, name: "www-back", support: Support::Experimental },
    KeyCodeInfo { code: 0x302502, name: "www-forward", support: Support::Experimental },
    KeyCodeInfo { code: 0x302A02, name: "www-favorites", support: Support::Experimental },
    KeyCodeInfo { code: 0x302102, name: "www-search", support: Support::Experimental },
    KeyCodeInfo { code: 0x309401, name: "my-computer", support: Support::Experimental },
    KeyCodeInfo { code: 0x309201, name: "calculator", support: Support::Experimental },
    KeyCodeInfo { code: 0x308A01, name: "email", support: Support::Experimental },
    KeyCodeInfo { code: 0x400100, name: "sleep", support: Support::Confirmed },
    KeyCodeInfo { code: 0x400200, name: "wake-up", support: Support::Confirmed },
    KeyCodeInfo { code: 0x400400, name: "power", support: Support::Confirmed },
    KeyCodeInfo { code: 0x201012, name: "open", support: Support::Experimental },
    KeyCodeInfo { code: 0x201011, name: "new", support: Support::Experimental },
    KeyCodeInfo { code: 0x20101D, name: "undo", support: Support::Confirmed },
    KeyCodeInfo { code: 0x201016, name: "save", support: Support::Experimental },
    KeyCodeInfo { code: 0x201006, name: "copy", support: Support::Confirmed },
    KeyCodeInfo { code: 0x20101B, name: "cut", support: Support::Experimental },
    KeyCodeInfo { code: 0x201019, name: "paste", support: Support::Experimental },
    KeyCodeInfo { code: 0x201009, name: "find", support: Support::Experimental },
    KeyCodeInfo { code: 0x201004, name: "select-all", support: Support::Experimental },
    KeyCodeInfo { code: 0x20102D, name: "zoom-out", support: Support::Experimental },
    KeyCodeInfo { code: 0x20102E, name: "zoom-in", support: Support::Experimental },
];

/// Look up a fixed action's legacy key-code entry by value. Non-fixed shapes
/// (Fire, keyboard), macros and unknown codes return `None`; use
/// [`decode_key_action`] for all actions.
pub fn key_code_info(code: u32) -> Option<&'static KeyCodeInfo> {
    KNOWN_KEY_CODES.iter().find(|k| k.code == code)
}

/// Look up a fixed action's legacy key-code entry by its exact lowercase CLI
/// name. Other names (including keyboard key names) return `None`.
pub fn key_code_by_name(name: &str) -> Option<&'static KeyCodeInfo> {
    KNOWN_KEY_CODES.iter().find(|k| k.name == name)
}
