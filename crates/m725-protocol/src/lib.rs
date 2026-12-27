//! Pure wire protocol for the Redragon M725-LIT (wired configuration
//! collection and 2.4 GHz receiver configuration/battery traffic), written
//! from `PROTOCOL.md`.
//!
//! This crate contains no OS or HID code: only frame encoding/decoding,
//! confirmed chunked-operation builders, battery reply decoding, and
//! read-modify-write block types.
//!
//! # Safety model
//! - Only opcodes and chunk shapes that were **CONFIRMED** on the wire are
//!   exposed (`PROTOCOL.md` sections 3, 4, 5.5, and 5.6). `0x15` macro uploads
//!   were decoded from the 2026-12-27 `m01`-`m09` captures; empty-list
//!   uploads and wired multi-packet chunking were never observed and stay
//!   refused.
//! - Unobserved opcodes (`0x04`, `0x0A`, `0x0B`, `0x12`, `0x17`, `0x1B`,
//!   `0x1C`, ...) are not implemented.
//! - Wired (PID `0x226E`) and 2.4 GHz receiver (PID `0x226F`) transfers are
//!   kept separate by [`TransferMode`]: wired uses its captured mode-1 chunks
//!   and never `0xAA`; the receiver uses its captured mode-2 chunks and the
//!   `0xAA` wake handshake, never wired chunk shapes.
//! - Field setters touch only the bytes of that field; every other byte is
//!   preserved so callers can do read-modify-write safely.

pub mod battery;
pub mod descriptor;
pub mod frame;
pub mod keymap;
pub mod macro_file;
pub mod macros;
pub mod ops;
pub mod settings;

pub use battery::{BatteryDecodeError, BatteryReading, PowerState};
pub use descriptor::{DescriptorBlock, DESCRIPTOR_MAGIC};
pub use frame::{build_request, checksum, parse_request, validate_reply, ProtocolError, ReplyError, Request};
pub use keymap::{
    action_display, action_support, decode_key_action, decode_key_code, encode_key_action, encode_key_code,
    key_code_by_name, key_code_info, keyboard_key_by_name, keyboard_key_by_usage, FixedAction, KeyAction,
    KeyActionError, KeyCodeInfo, KeyMapBlock, KeyMapError, KeyboardKey, KeyboardModifiers, Support, KEYBOARD_KEYS,
    KNOWN_KEY_CODES,
};
pub use settings::{
    decode_dpi, encode_dpi, encode_dpi_unverified, sleep_options, Debounce, DpiError, PollingRate, Preset,
    SettingsBlock, SettingsError, SleepError, SleepField, SleepOption, DEBOUNCE_OFFSET, SLEEP_BT_L1_OFFSET,
    SLEEP_BT_L2_OFFSET, SLEEP_G24_L1_OFFSET, SLEEP_G24_L2_OFFSET,
};
pub use macro_file::{
    format_mac_file, format_macro_library, parse_mac_object, parse_macro_library, parse_macros_file,
    validate_macro_library, MAC_FILE_VERSION, MACRO_LIBRARY_FORMAT, MACRO_LIBRARY_VERSION,
};
pub use macros::{
    build_macro_payload, decode_macro_ref, encode_macro_ref, is_unsupported_macro_code, macro_event_label,
    macro_event_support, macro_key_label, macro_list_needs_experimental, macro_mouse_button_label,
    macro_ref_display, macro_ref_resolves, macro_release_short_label, validate_macro_event, Macro, MacroError,
    MacroEvent,
    MacroRef, MacroRelease, MACRO_EVENT_DOWN_BIT, MACRO_EVENT_KEYBOARD, MACRO_EVENT_MOUSE, MACRO_HEADER_LEN,
    MACRO_MODIFIER_KEYS, MACRO_PAYLOAD_MAGIC, MACRO_PAYLOAD_MAX,
};
pub use ops::{
    begin, end, handshake, is_captured_shape, poll, read_descriptor, read_descriptor_for, read_keymap_chunks,
    read_keymap_chunks_for, read_settings_chunks, read_settings_chunks_for, write_keymap_chunks,
    write_keymap_chunks_for, write_macro_chunks_for, write_settings_chunks, write_settings_chunks_for,
    MacroChunkError, TransferMode, DESCRIPTOR_LEN, KEYMAP_LEN, KEYMAP_RECORDS, MACRO_RECEIVER_CHUNK,
    POLL_DATA_LEN, SETTINGS_LEN,
};

// Device identity (CONFIRMED, PROTOCOL.md section 1).
pub const VID: u16 = 0x320F;
pub const PID_WIRED: u16 = 0x226E;
pub const PID_RECEIVER: u16 = 0x226F;
pub const USAGE_PAGE: u16 = 0xFF1C;
pub const USAGE: u16 = 0x0092;

// 64-byte report layout (CONFIRMED, PROTOCOL.md section 2).
pub const REPORT_ID: u8 = 0x04;
pub const REPORT_LEN: usize = 64;
pub const HEADER_LEN: usize = 8;
pub const MAX_PAYLOAD: usize = 56;

// Confirmed opcodes only (PROTOCOL.md section 4).
pub const OP_BEGIN: u8 = 0x01;
pub const OP_END: u8 = 0x02;
pub const OP_READ_DESCRIPTOR: u8 = 0x03;
pub const OP_READ_SETTINGS: u8 = 0x05;
pub const OP_WRITE_SETTINGS: u8 = 0x06;
pub const OP_READ_KEYMAP: u8 = 0x07;
pub const OP_WRITE_KEYMAP: u8 = 0x09;
/// Whole-list macro upload (CONFIRMED 2026-12-27, `PROTOCOL.md` 5.5).
pub const OP_WRITE_MACROS: u8 = 0x15;
pub const OP_POLL: u8 = 0x1A;
/// Receiver-only wake/handshake opcode (CONFIRMED, `PROTOCOL.md` 5.4.1).
pub const OP_HANDSHAKE: u8 = 0xAA;
