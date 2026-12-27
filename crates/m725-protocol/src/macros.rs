//! Macro list payload builder and key-map macro reference codec.
//!
//! Reference: `PROTOCOL.md` section 5.5 (captured 2026-12-27). `op15` uploads
//! the whole stored macro list; key-map records `70 II MM` / `71 II NN` refer
//! to a macro by 0-based list index and release mode.
//!
//! The original app left some payload bytes uninitialized (10 header bytes at
//! offset 6 and 2 pad bytes before each macro's events; the device accepted
//! many different values). [`build_macro_payload`] always writes `0x00` there.

use crate::keymap::{KeyboardKey, Support};

/// Payload magic at offset 0 (`AA 55` on the wire).
pub const MACRO_PAYLOAD_MAGIC: u16 = 0x55AA;
/// Fixed header size: magic, total size, macro count and 10 unused bytes.
pub const MACRO_HEADER_LEN: usize = 16;
/// Our conservative upper bound for one `op15` payload. The original app
/// checks an unknown buffer-size field before building; 512 bytes keeps a
/// single macro practical (up to 122 events) while never approaching `u16`
/// offset limits. This is a safety limit, not a measured device maximum.
pub const MACRO_PAYLOAD_MAX: usize = 512;
/// Event type byte for keyboard keys (`Type` 10 in `.mac` JSON).
pub const MACRO_EVENT_KEYBOARD: u8 = 10;
/// Event type byte for mouse buttons (`Type` 1 in `.mac` JSON).
pub const MACRO_EVENT_MOUSE: u8 = 1;
/// Bit 7 of the event type byte marks a key/button press (`Action: "down"`).
pub const MACRO_EVENT_DOWN_BIT: u8 = 0x80;

/// The 8 USB HID modifier-key usages accepted in macro events. The original
/// app's macro captures only contained ordinary keys; modifier events follow
/// standard HID usage values and stay Experimental.
pub const MACRO_MODIFIER_KEYS: &[KeyboardKey] = &[
    KeyboardKey { usage: 0xE0, name: "left-ctrl", label: "Left Ctrl" },
    KeyboardKey { usage: 0xE1, name: "left-shift", label: "Left Shift" },
    KeyboardKey { usage: 0xE2, name: "left-alt", label: "Left Alt" },
    KeyboardKey { usage: 0xE3, name: "left-win", label: "Left Win" },
    KeyboardKey { usage: 0xE4, name: "right-ctrl", label: "Right Ctrl" },
    KeyboardKey { usage: 0xE5, name: "right-shift", label: "Right Shift" },
    KeyboardKey { usage: 0xE6, name: "right-alt", label: "Right Alt" },
    KeyboardKey { usage: 0xE7, name: "right-win", label: "Right Win" },
];

/// One recorded step of a macro. `code` is the `.mac` `Type` byte without the
/// press bit (`10` keyboard, `1` mouse button); `button` is the HID usage
/// (keyboard) or mouse button number 1/2/3 (`Left`/`Right`/`Middle`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MacroEvent {
    pub delay_ms: u16,
    pub code: u8,
    pub button: u8,
    pub down: bool,
}

impl MacroEvent {
    pub fn key(delay_ms: u16, usage: u8, down: bool) -> Self {
        Self { delay_ms, code: MACRO_EVENT_KEYBOARD, button: usage, down }
    }

    pub fn mouse(delay_ms: u16, button: u8, down: bool) -> Self {
        Self { delay_ms, code: MACRO_EVENT_MOUSE, button, down }
    }

    /// The on-wire type byte: `code` plus bit 7 for a press.
    pub fn wire_type(&self) -> u8 {
        self.code | if self.down { MACRO_EVENT_DOWN_BIT } else { 0 }
    }
}

/// One stored macro. `guid` and `name` are local-only; the wire payload
/// carries only the events.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Macro {
    pub guid: String,
    pub name: String,
    pub events: Vec<MacroEvent>,
}

/// How a mapped button plays its macro (`70 II MM` / `71 II NN`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MacroRelease {
    Regular,
    ReleaseStop,
    PressDown,
    ReleaseImmediately,
    /// `Stop after the specified number of times`: repeat `1..=255` times.
    Repeat(u8),
}

impl MacroRelease {
    pub const ALL: [MacroRelease; 5] = [
        MacroRelease::Regular,
        MacroRelease::ReleaseStop,
        MacroRelease::PressDown,
        MacroRelease::ReleaseImmediately,
        MacroRelease::Repeat(1),
    ];

    /// Original app combo labels (`lan_en.xml`).
    pub fn label(self) -> String {
        match self {
            MacroRelease::Regular => "Regular".to_string(),
            MacroRelease::ReleaseStop => "Release Stop".to_string(),
            MacroRelease::PressDown => "Press Down".to_string(),
            MacroRelease::ReleaseImmediately => "Release Immediately".to_string(),
            MacroRelease::Repeat(1) => "Stop after the specified number of times".to_string(),
            MacroRelease::Repeat(n) => format!("Stop after {n} times"),
        }
    }
}

/// Decoded key-map macro reference.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MacroRef {
    pub index: u8,
    pub release: MacroRelease,
}

/// Errors from building macro payloads or encoding macro references.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MacroError {
    NoMacros,
    TooManyMacros { count: usize, max: usize },
    EmptyMacro { index: usize },
    PayloadTooLarge { size: usize, max: usize },
    InvalidEventType { macro_index: usize, event_index: usize, code: u8 },
    InvalidMouseButton { macro_index: usize, event_index: usize, button: u8 },
    UnsupportedKey { macro_index: usize, event_index: usize, usage: u8 },
    InvalidRepeatCount { count: u8 },
}

impl std::fmt::Display for MacroError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MacroError::NoMacros => write!(f, "the macro list is empty (sending an empty list was never captured)"),
            MacroError::TooManyMacros { count, max } => {
                write!(f, "too many macros ({count}); at most {max} can be assigned an index")
            }
            MacroError::EmptyMacro { index } => write!(
                f,
                "macro #{} has no steps; a macro needs at least one step",
                index + 1
            ),
            MacroError::PayloadTooLarge { size, max } => {
                write!(f, "macro list payload would be {size} bytes, over the {max}-byte safety limit")
            }
            MacroError::InvalidEventType { macro_index, event_index, code } => write!(
                f,
                "macro #{} step {} has unsupported type {code} (expected 10 for a key or 1 for a mouse button)",
                macro_index + 1,
                event_index + 1
            ),
            MacroError::InvalidMouseButton { macro_index, event_index, button } => write!(
                f,
                "macro #{} step {} has unsupported mouse button {button} (expected 1..=3)",
                macro_index + 1,
                event_index + 1
            ),
            MacroError::UnsupportedKey { macro_index, event_index, usage } => write!(
                f,
                "macro #{} step {} uses keyboard usage 0x{usage:02X}, which is not in the supported table",
                macro_index + 1,
                event_index + 1
            ),
            MacroError::InvalidRepeatCount { count } => {
                write!(f, "repeat count must be 1..=255 (got {count})")
            }
        }
    }
}

impl std::error::Error for MacroError {}

/// Label for a keyboard usage accepted in macro events (curated 106 keys or
/// one of the 8 modifier usages).
pub fn macro_key_label(usage: u8) -> Option<&'static str> {
    if let Some(key) = crate::keymap::keyboard_key_by_usage(usage) {
        return Some(key.label);
    }
    MACRO_MODIFIER_KEYS.iter().find(|k| k.usage == usage).map(|k| k.label)
}

/// Label for a mouse button accepted in macro events.
pub fn macro_mouse_button_label(button: u8) -> Option<&'static str> {
    match button {
        1 => Some("Left"),
        2 => Some("Right"),
        3 => Some("Middle"),
        _ => None,
    }
}

/// Human label for an event's key/button: curated key label, modifier label,
/// `Mouse Left`/`Mouse Right`/`Mouse Middle`, or a raw fallback for invalid
/// values read from a damaged file.
pub fn macro_event_label(event: &MacroEvent) -> String {
    match event.code {
        MACRO_EVENT_KEYBOARD => macro_key_label(event.button)
            .map(str::to_string)
            .unwrap_or_else(|| format!("Key 0x{:02X}", event.button)),
        MACRO_EVENT_MOUSE => macro_mouse_button_label(event.button)
            .map(|b| format!("Mouse {b}"))
            .unwrap_or_else(|| format!("Mouse button {}", event.button)),
        code => format!("Type {code} #{}", event.button),
    }
}

/// True when the event is one of the wire-captured shapes: keyboard `a`/`b`/`c`
/// (HID usages 4/5/6) or left/right mouse buttons. Everything else is
/// [`Support::Experimental`].
pub fn macro_event_support(event: &MacroEvent) -> Support {
    match (event.code, event.button) {
        (MACRO_EVENT_KEYBOARD, 0x04..=0x06) | (MACRO_EVENT_MOUSE, 1 | 2) => Support::Confirmed,
        _ => Support::Experimental,
    }
}

/// Check one event's type/button without macro indices; the error text names
/// the raw values. Shared by the file parser and the CLI so invalid events are
/// rejected before they reach the payload builder.
pub fn validate_macro_event(event: &MacroEvent) -> Result<(), String> {
    match event.code {
        MACRO_EVENT_KEYBOARD => {
            if macro_key_label(event.button).is_none() {
                return Err(format!(
                    "unsupported keyboard usage 0x{:02X} (expected a curated key or modifier usage)",
                    event.button
                ));
            }
        }
        MACRO_EVENT_MOUSE => {
            if macro_mouse_button_label(event.button).is_none() {
                return Err(format!(
                    "unsupported mouse button {} (expected 1=Left, 2=Right or 3=Middle)",
                    event.button
                ));
            }
        }
        code => {
            return Err(format!(
                "unsupported event Type {code} (expected 10 for a key or 1 for a mouse button)"
            ));
        }
    }
    Ok(())
}

/// True if any event in the list needs the CLI `--experimental` opt-in.
pub fn macro_list_needs_experimental(macros: &[Macro]) -> bool {
    macros.iter().flat_map(|m| m.events.iter()).any(|e| macro_event_support(e) == Support::Experimental)
}

fn validate_event(macro_index: usize, event_index: usize, event: &MacroEvent) -> Result<(), MacroError> {
    match event.code {
        MACRO_EVENT_KEYBOARD => {
            if macro_key_label(event.button).is_none() {
                return Err(MacroError::UnsupportedKey {
                    macro_index,
                    event_index,
                    usage: event.button,
                });
            }
        }
        MACRO_EVENT_MOUSE => {
            if macro_mouse_button_label(event.button).is_none() {
                return Err(MacroError::InvalidMouseButton {
                    macro_index,
                    event_index,
                    button: event.button,
                });
            }
        }
        code => return Err(MacroError::InvalidEventType { macro_index, event_index, code }),
    }
    Ok(())
}

/// Build the whole-list `op15` payload (little-endian):
///
/// ```text
/// u16 0x55AA | u16 total | u16 M | 10 zero bytes
/// M x u16 offset          (offset[0] = 16 + 2*M, step 4 + 4*events)
/// per macro: u16 event_count | 2 zero bytes | events { u16 delay, u8 type, u8 button }
/// ```
///
/// `total = 16 + 6*M + 4*E`. Invalid input returns an error before anything is
/// built; the caller must not send anything on error.
pub fn build_macro_payload(macros: &[Macro]) -> Result<Vec<u8>, MacroError> {
    if macros.is_empty() {
        return Err(MacroError::NoMacros);
    }
    if macros.len() > u8::MAX as usize {
        return Err(MacroError::TooManyMacros { count: macros.len(), max: u8::MAX as usize });
    }
    let mut total_events = 0usize;
    for (mi, m) in macros.iter().enumerate() {
        if m.events.is_empty() {
            return Err(MacroError::EmptyMacro { index: mi });
        }
        for (ei, event) in m.events.iter().enumerate() {
            validate_event(mi, ei, event)?;
        }
        total_events += m.events.len();
    }
    let size = MACRO_HEADER_LEN + 6 * macros.len() + 4 * total_events;
    if size > MACRO_PAYLOAD_MAX {
        return Err(MacroError::PayloadTooLarge { size, max: MACRO_PAYLOAD_MAX });
    }
    let mut out = Vec::with_capacity(size);
    out.extend_from_slice(&MACRO_PAYLOAD_MAGIC.to_le_bytes());
    out.extend_from_slice(&(size as u16).to_le_bytes());
    out.extend_from_slice(&(macros.len() as u16).to_le_bytes());
    out.extend_from_slice(&[0u8; 10]);
    let mut offset = MACRO_HEADER_LEN + 2 * macros.len();
    for m in macros {
        out.extend_from_slice(&(offset as u16).to_le_bytes());
        offset += 4 + 4 * m.events.len();
    }
    for m in macros {
        out.extend_from_slice(&(m.events.len() as u16).to_le_bytes());
        out.extend_from_slice(&[0u8; 2]);
        for event in &m.events {
            out.extend_from_slice(&event.delay_ms.to_le_bytes());
            out.push(event.wire_type());
            out.push(event.button);
        }
    }
    debug_assert_eq!(out.len(), size);
    Ok(out)
}

/// Encode a macro reference into its 24-bit key-map code.
///
/// `70 II MM` for Regular `00`, Release Stop `01`, Press Down `02`, Release
/// Immediately `03`; `71 II NN` for Repeat `NN` (`1..=255`).
pub fn encode_macro_ref(reference: MacroRef) -> Result<u32, MacroError> {
    let index = (reference.index as u32) << 8;
    match reference.release {
        MacroRelease::Regular => Ok(0x70_0000 | index),
        MacroRelease::ReleaseStop => Ok(0x70_0000 | index | 0x01),
        MacroRelease::PressDown => Ok(0x70_0000 | index | 0x02),
        MacroRelease::ReleaseImmediately => Ok(0x70_0000 | index | 0x03),
        MacroRelease::Repeat(count) => {
            if count == 0 {
                return Err(MacroError::InvalidRepeatCount { count });
            }
            Ok(0x71_0000 | index | count as u32)
        }
    }
}

/// Decode a 24-bit key-map code as a macro reference, or `None` if it is not
/// one of the confirmed `70 II 00..=03` / `71 II 01..=FF` shapes.
pub fn decode_macro_ref(code: u32) -> Option<MacroRef> {
    if code > 0x00FF_FFFF {
        return None;
    }
    let opcode = (code >> 16) as u8;
    let index = ((code >> 8) & 0xFF) as u8;
    let last = (code & 0xFF) as u8;
    match (opcode, last) {
        (0x70, 0x00) => Some(MacroRef { index, release: MacroRelease::Regular }),
        (0x70, 0x01) => Some(MacroRef { index, release: MacroRelease::ReleaseStop }),
        (0x70, 0x02) => Some(MacroRef { index, release: MacroRelease::PressDown }),
        (0x70, 0x03) => Some(MacroRef { index, release: MacroRelease::ReleaseImmediately }),
        (0x71, 1..=0xFF) => Some(MacroRef { index, release: MacroRelease::Repeat(last) }),
        _ => None,
    }
}

/// True when the top byte marks a macro-reference family code (`0x70`/`0x71`)
/// that [`decode_macro_ref`] rejects (unsupported release byte or repeat 0).
pub fn is_unsupported_macro_code(code: u32) -> bool {
    code <= 0x00FF_FFFF && matches!((code >> 16) as u8, 0x70 | 0x71) && decode_macro_ref(code).is_none()
}

/// Short release label used in record rows, review lines and the CLI
/// (`Regular`, `Release Stop`, `Press Down`, `Release Immediately`, `N times`).
pub fn macro_release_short_label(release: MacroRelease) -> String {
    match release {
        MacroRelease::Regular => "Regular".to_string(),
        MacroRelease::ReleaseStop => "Release Stop".to_string(),
        MacroRelease::PressDown => "Press Down".to_string(),
        MacroRelease::ReleaseImmediately => "Release Immediately".to_string(),
        MacroRelease::Repeat(n) => format!("{n} times"),
    }
}

/// Display a key-map code that decodes to a valid macro reference:
/// `Macro <name> · <release>`, or `Macro #<index> <release> (not in library)`
/// when the index is outside `library`. `None` for every non-macro or
/// unsupported `70`/`71` code (those keep the `0xNNNNNN unknown` style).
pub fn macro_ref_display(code: u32, library: &[Macro]) -> Option<String> {
    let reference = decode_macro_ref(code)?;
    let release = macro_release_short_label(reference.release);
    match library.get(reference.index as usize) {
        Some(m) => Some(format!("Macro {} · {release}", m.name)),
        None => Some(format!("Macro #{} {release} (not in library)", reference.index)),
    }
}

/// True when `code` is a valid macro reference whose index exists in
/// `library` (the Apply precondition for macro key-map codes).
pub fn macro_ref_resolves(code: u32, library: &[Macro]) -> bool {
    matches!(decode_macro_ref(code), Some(r) if (r.index as usize) < library.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_and_mouse_labels_cover_expected_tables() {
        assert_eq!(macro_key_label(0x04), Some("A"));
        assert_eq!(macro_key_label(0xE0), Some("Left Ctrl"));
        assert_eq!(macro_key_label(0x00), None);
        assert_eq!(macro_mouse_button_label(1), Some("Left"));
        assert_eq!(macro_mouse_button_label(4), None);
        assert_eq!(MACRO_MODIFIER_KEYS.len(), 8);
    }
}
