//! Request builders for the captured transactions, and the allowlist of
//! chunk shapes that were actually observed on the wire.
//!
//! Reference: `PROTOCOL.md` section 3 (recipes), section 4 (opcode table).
//! Only **CONFIRMED** opcodes and chunk shapes appear here.

use crate::{
    build_request, MAX_PAYLOAD, OP_BEGIN, OP_END, OP_HANDSHAKE, OP_POLL, OP_READ_DESCRIPTOR, OP_READ_KEYMAP,
    OP_READ_SETTINGS, OP_WRITE_KEYMAP, OP_WRITE_MACROS, OP_WRITE_SETTINGS, REPORT_LEN,
};

pub const DESCRIPTOR_LEN: usize = 34;
pub const SETTINGS_LEN: usize = 86;
pub const KEYMAP_LEN: usize = 126;
pub const KEYMAP_RECORDS: usize = 42;
pub const POLL_DATA_LEN: usize = 2;
/// Receiver chunk size for the captured `op15` macro upload (`m04`, `m08`).
pub const MACRO_RECEIVER_CHUNK: usize = 24;

/// Errors from chunking an `op15` macro payload for upload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MacroChunkError {
    /// An empty macro list is never uploaded (M=0 was not captured).
    Empty,
    /// Wired mode only captured a single `op15` packet of at most 56 bytes.
    WiredTooLong { len: usize, max: usize },
    /// Payload length cannot be represented by the u16 request offset.
    TooLong { len: usize, max: usize },
}

impl std::fmt::Display for MacroChunkError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MacroChunkError::Empty => {
                write!(f, "refusing to upload an empty macro list (never captured)")
            }
            MacroChunkError::WiredTooLong { len, max } => write!(
                f,
                "macro payload is {len} bytes; over the wired USB cable only a single op15 packet of at most {max} bytes was captured (use the 2.4 GHz receiver or shorten the macro list)"
            ),
            MacroChunkError::TooLong { len, max } => {
                write!(f, "macro payload is {len} bytes; at most {max} bytes fit the u16 request offset")
            }
        }
    }
}

impl std::error::Error for MacroChunkError {}

fn request(opcode: u8, offset: u16, payload: &[u8]) -> [u8; REPORT_LEN] {
    build_request(opcode, offset, payload).expect("static chunk shape fits in one report")
}

/// `op01`: begin / query before a sequence (CONFIRMED opcode; role GUESSED).
pub fn begin() -> [u8; REPORT_LEN] {
    request(OP_BEGIN, 0, &[])
}

/// `op02`: end / commit after a sequence (CONFIRMED opcode; role GUESSED).
pub fn end() -> [u8; REPORT_LEN] {
    request(OP_END, 0, &[])
}

/// `op1A`: battery/status poll, payload `00 00`; reply data is 2 bytes:
/// `[0]` battery percent, `[1]` power state (see [`crate::BatteryReading`]).
pub fn poll() -> [u8; REPORT_LEN] {
    request(OP_POLL, 0, &[0u8; POLL_DATA_LEN])
}

/// `opAA`: receiver-only wake/handshake, len 0, off 0. Captured on PID
/// `0x226F` before every battery poll; reply byte 8 is `0xFF` when awake and
/// `0x00` while the mouse/receiver is asleep.
pub fn handshake() -> [u8; REPORT_LEN] {
    request(OP_HANDSHAKE, 0, &[])
}

/// Wire transfer shape selected by the physical link.
///
/// Wired (PID `0x226E`) and 2.4 GHz receiver (PID `0x226F`) use different
/// chunk layouts for the same opcodes. A request built for one mode is never
/// allowed on the other link.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferMode {
    Wired,
    Receiver,
}

/// `op03`: read the 34-byte descriptor block at offset 0.
pub fn read_descriptor() -> [u8; REPORT_LEN] {
    request(OP_READ_DESCRIPTOR, 0, &[0u8; DESCRIPTOR_LEN])
}

/// `op03` chunks for `mode`: wired is one `34 @ 0` request; receiver is
/// `24 @ 0`, `10 @ 24` (captured in `battery_A_high_2g`).
pub fn read_descriptor_for(mode: TransferMode) -> Vec<[u8; REPORT_LEN]> {
    match mode {
        TransferMode::Wired => vec![read_descriptor()],
        TransferMode::Receiver => vec![
            request(OP_READ_DESCRIPTOR, 0, &[0u8; 24]),
            request(OP_READ_DESCRIPTOR, 24, &[0u8; 10]),
        ],
    }
}

/// `op05`: the three captured wired read chunks for the 86-byte settings
/// block: `1 @ 0`, `56 @ 0`, `30 @ 56`.
pub fn read_settings_chunks() -> [[u8; REPORT_LEN]; 3] {
    [
        request(OP_READ_SETTINGS, 0, &[0u8; 1]),
        request(OP_READ_SETTINGS, 0, &[0u8; 56]),
        request(OP_READ_SETTINGS, 56, &[0u8; 30]),
    ]
}

/// `op05` read chunks for `mode`: wired `1@0, 56@0, 30@56`; receiver
/// `1@0, 24@0, 24@24, 24@48, 14@72` (captured in `battery_A_high_2g`).
pub fn read_settings_chunks_for(mode: TransferMode) -> Vec<[u8; REPORT_LEN]> {
    match mode {
        TransferMode::Wired => read_settings_chunks().to_vec(),
        TransferMode::Receiver => vec![
            request(OP_READ_SETTINGS, 0, &[0u8; 1]),
            request(OP_READ_SETTINGS, 0, &[0u8; 24]),
            request(OP_READ_SETTINGS, 24, &[0u8; 24]),
            request(OP_READ_SETTINGS, 48, &[0u8; 24]),
            request(OP_READ_SETTINGS, 72, &[0u8; 14]),
        ],
    }
}

/// `op06`: the two captured wired write chunks for the 86-byte settings
/// block: `56 @ 0`, `30 @ 56`.
///
/// The 30-byte chunk is zero-padded after its payload. The checksum covers the
/// whole zero-padded report. (The app's captured 30-byte chunk had stale
/// non-zero padding; acceptance of zero padding is unverified until a live
/// write, see PROTOCOL.md section 2.3.)
pub fn write_settings_chunks(block: &[u8; SETTINGS_LEN]) -> [[u8; REPORT_LEN]; 2] {
    [
        request(OP_WRITE_SETTINGS, 0, &block[0..56]),
        request(OP_WRITE_SETTINGS, 56, &block[56..86]),
    ]
}

/// `op06` write chunks for `mode`: wired `56@0, 30@56`; receiver
/// `24@0, 24@24, 24@48, 14@72` (captured in `receiver_write_2g`). Every
/// chunk is zero-padded and checksummed over the full 64-byte report; the
/// captured receiver final chunk had stale non-zero padding (PROTOCOL.md 5.6).
pub fn write_settings_chunks_for(block: &[u8; SETTINGS_LEN], mode: TransferMode) -> Vec<[u8; REPORT_LEN]> {
    match mode {
        TransferMode::Wired => write_settings_chunks(block).to_vec(),
        TransferMode::Receiver => vec![
            request(OP_WRITE_SETTINGS, 0, &block[0..24]),
            request(OP_WRITE_SETTINGS, 24, &block[24..48]),
            request(OP_WRITE_SETTINGS, 48, &block[48..72]),
            request(OP_WRITE_SETTINGS, 72, &block[72..86]),
        ],
    }
}

/// `op07`: the three captured wired read chunks for the 126-byte key map:
/// `56 @ 0`, `56 @ 56`, `14 @ 112`.
pub fn read_keymap_chunks() -> [[u8; REPORT_LEN]; 3] {
    [
        request(OP_READ_KEYMAP, 0, &[0u8; 56]),
        request(OP_READ_KEYMAP, 56, &[0u8; 56]),
        request(OP_READ_KEYMAP, 112, &[0u8; 14]),
    ]
}

/// `op07` read chunks for `mode`: wired `56@0, 56@56, 14@112`; receiver
/// `24@0, 24@24, 24@48, 24@72, 24@96, 6@120` (captured in
/// `battery_A_high_2g`).
pub fn read_keymap_chunks_for(mode: TransferMode) -> Vec<[u8; REPORT_LEN]> {
    match mode {
        TransferMode::Wired => read_keymap_chunks().to_vec(),
        TransferMode::Receiver => vec![
            request(OP_READ_KEYMAP, 0, &[0u8; 24]),
            request(OP_READ_KEYMAP, 24, &[0u8; 24]),
            request(OP_READ_KEYMAP, 48, &[0u8; 24]),
            request(OP_READ_KEYMAP, 72, &[0u8; 24]),
            request(OP_READ_KEYMAP, 96, &[0u8; 24]),
            request(OP_READ_KEYMAP, 120, &[0u8; 6]),
        ],
    }
}

/// `op09`: the three captured wired write chunks for the 126-byte key map:
/// `56 @ 0`, `56 @ 56`, `14 @ 112`.
pub fn write_keymap_chunks(block: &[u8; KEYMAP_LEN]) -> [[u8; REPORT_LEN]; 3] {
    [
        request(OP_WRITE_KEYMAP, 0, &block[0..56]),
        request(OP_WRITE_KEYMAP, 56, &block[56..112]),
        request(OP_WRITE_KEYMAP, 112, &block[112..126]),
    ]
}

/// `op09` write chunks for `mode`: wired `56@0, 56@56, 14@112`; receiver
/// `24@0, 24@24, 24@48, 24@72, 24@96, 6@120` (captured in
/// `receiver_keymap_2g`).
pub fn write_keymap_chunks_for(block: &[u8; KEYMAP_LEN], mode: TransferMode) -> Vec<[u8; REPORT_LEN]> {
    match mode {
        TransferMode::Wired => write_keymap_chunks(block).to_vec(),
        TransferMode::Receiver => vec![
            request(OP_WRITE_KEYMAP, 0, &block[0..24]),
            request(OP_WRITE_KEYMAP, 24, &block[24..48]),
            request(OP_WRITE_KEYMAP, 48, &block[48..72]),
            request(OP_WRITE_KEYMAP, 72, &block[72..96]),
            request(OP_WRITE_KEYMAP, 96, &block[96..120]),
            request(OP_WRITE_KEYMAP, 120, &block[120..126]),
        ],
    }
}

/// `op15` chunks for `payload` and `mode` (PROTOCOL.md 5.5).
///
/// Receiver chunks are 24 bytes with offsets 0, 24, 48, ... (the remainder is
/// the last, shorter chunk; e.g. 52 B = 24 + 24 + 4). Wired sent the whole
/// payload as one packet at offset 0; payloads over 56 bytes are refused for
/// wired because multi-packet wired chunking was never captured.
pub fn write_macro_chunks_for(
    payload: &[u8],
    mode: TransferMode,
) -> Result<Vec<[u8; REPORT_LEN]>, MacroChunkError> {
    if payload.is_empty() {
        return Err(MacroChunkError::Empty);
    }
    match mode {
        TransferMode::Wired => {
            if payload.len() > MAX_PAYLOAD {
                return Err(MacroChunkError::WiredTooLong { len: payload.len(), max: MAX_PAYLOAD });
            }
            Ok(vec![request(OP_WRITE_MACROS, 0, payload)])
        }
        TransferMode::Receiver => {
            if payload.len() > u16::MAX as usize {
                return Err(MacroChunkError::TooLong { len: payload.len(), max: u16::MAX as usize });
            }
            Ok(payload
                .chunks(MACRO_RECEIVER_CHUNK)
                .enumerate()
                .map(|(i, chunk)| request(OP_WRITE_MACROS, (i * MACRO_RECEIVER_CHUNK) as u16, chunk))
                .collect())
        }
    }
}

/// True only for an `(opcode, declared length, offset)` triple that was seen
/// on the wire for `mode`. Used to reject anything that would not mimic the
/// captured app traffic; in particular every unobserved opcode is rejected,
/// `opAA` is receiver-only, and wired chunk shapes are rejected on the
/// receiver (and vice versa).
///
/// `op15` was captured with variable payload lengths: wired sent one packet
/// at offset 0 (1..=56 bytes); receiver sent `1..=24` bytes at 24-byte-aligned
/// offsets (24 B chunks, shorter final chunk). Callers still build requests
/// through [`write_macro_chunks_for`].
pub fn is_captured_shape(mode: TransferMode, opcode: u8, len: u8, offset: u16) -> bool {
    match mode {
        TransferMode::Wired => {
            matches!(
                (opcode, len, offset),
                (OP_BEGIN, 0, 0)
                    | (OP_END, 0, 0)
                    | (OP_POLL, 2, 0)
                    | (OP_READ_DESCRIPTOR, 34, 0)
                    | (OP_READ_SETTINGS, 1, 0)
                    | (OP_READ_SETTINGS, 56, 0)
                    | (OP_READ_SETTINGS, 30, 56)
                    | (OP_WRITE_SETTINGS, 56, 0)
                    | (OP_WRITE_SETTINGS, 30, 56)
                    | (OP_READ_KEYMAP, 56, 0)
                    | (OP_READ_KEYMAP, 56, 56)
                    | (OP_READ_KEYMAP, 14, 112)
                    | (OP_WRITE_KEYMAP, 56, 0)
                    | (OP_WRITE_KEYMAP, 56, 56)
                    | (OP_WRITE_KEYMAP, 14, 112)
            ) || (opcode == OP_WRITE_MACROS && (1..=MAX_PAYLOAD as u8).contains(&len) && offset == 0)
        }
        TransferMode::Receiver => {
            matches!(
                (opcode, len, offset),
                (OP_BEGIN, 0, 0)
                    | (OP_END, 0, 0)
                    | (OP_POLL, 2, 0)
                    | (OP_HANDSHAKE, 0, 0)
                    | (OP_READ_DESCRIPTOR, 24, 0)
                    | (OP_READ_DESCRIPTOR, 10, 24)
                    | (OP_READ_SETTINGS, 1, 0)
                    | (OP_READ_SETTINGS, 24, 0)
                    | (OP_READ_SETTINGS, 24, 24)
                    | (OP_READ_SETTINGS, 24, 48)
                    | (OP_READ_SETTINGS, 14, 72)
                    | (OP_WRITE_SETTINGS, 24, 0)
                    | (OP_WRITE_SETTINGS, 24, 24)
                    | (OP_WRITE_SETTINGS, 24, 48)
                    | (OP_WRITE_SETTINGS, 14, 72)
                    | (OP_READ_KEYMAP, 24, 0)
                    | (OP_READ_KEYMAP, 24, 24)
                    | (OP_READ_KEYMAP, 24, 48)
                    | (OP_READ_KEYMAP, 24, 72)
                    | (OP_READ_KEYMAP, 24, 96)
                    | (OP_READ_KEYMAP, 6, 120)
                    | (OP_WRITE_KEYMAP, 24, 0)
                    | (OP_WRITE_KEYMAP, 24, 24)
                    | (OP_WRITE_KEYMAP, 24, 48)
                    | (OP_WRITE_KEYMAP, 24, 72)
                    | (OP_WRITE_KEYMAP, 24, 96)
                    | (OP_WRITE_KEYMAP, 6, 120)
            ) || (opcode == OP_WRITE_MACROS
                && (1..=MACRO_RECEIVER_CHUNK as u8).contains(&len)
                && offset % MACRO_RECEIVER_CHUNK as u16 == 0)
        }
    }
}
