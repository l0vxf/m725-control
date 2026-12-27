//! OS-independent transaction session layer.
//!
//! `Link<T>` wraps any [`Transport`] and implements the captured recipes from
//! `PROTOCOL.md` section 3 with the error handling recommended in section 6:
//! validate every reply header, retry timeouts/mismatches up to 3 attempts,
//! abort immediately on a non-zero status byte, and never send `op02` after a
//! failed write chunk.
//!
//! Before anything is sent, every outgoing report is re-validated by
//! `m725_protocol::parse_request` and must have an `(opcode, len, offset)`
//! shape that was observed on the wire.

use std::fmt;

use m725_protocol::{
    begin, end, handshake, is_captured_shape, parse_request, poll, read_descriptor, read_descriptor_for,
    read_keymap_chunks, read_keymap_chunks_for, read_settings_chunks, read_settings_chunks_for, validate_reply,
    write_keymap_chunks, write_keymap_chunks_for, write_macro_chunks_for, write_settings_chunks,
    write_settings_chunks_for, BatteryDecodeError, BatteryReading, DescriptorBlock, KeyMapBlock, MacroChunkError,
    ProtocolError, ReplyError, SettingsBlock, TransferMode, DESCRIPTOR_LEN, KEYMAP_LEN, POLL_DATA_LEN, REPORT_LEN,
    SETTINGS_LEN,
};

/// Default wait for one wired reply, in milliseconds (PROTOCOL.md section 6).
pub const DEFAULT_TIMEOUT_MS: i32 = 1000;
/// Wait for one receiver reply, in milliseconds (static mode 2, GUESSED as a
/// host timeout; PROTOCOL.md section 6).
pub const RECEIVER_TIMEOUT_MS: i32 = 5000;
/// Pause between whole-operation wake retries while a receiver is waking.
pub const WAKE_RETRY_PAUSE: std::time::Duration = std::time::Duration::from_millis(500);
/// Default deadline for waiting on a sleeping wireless mouse to wake.
pub const DEFAULT_WAKE_TIMEOUT_SECS: u64 = 30;
/// Default number of attempts per request (initial try + 2 retries).
pub const DEFAULT_MAX_ATTEMPTS: u32 = 3;
/// Pause between key-map write steps; mirrors the captured app, which left
/// 25-40 ms between a reply and the next request. Whether this delay is
/// strictly required was not isolated (live writes with it succeeded). See
/// [`Link::write_keymap`].
const KEYMAP_WRITE_GAP_MS: u64 = 40;

/// Errors reported by a [`Transport`] implementation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransportError {
    /// No input report arrived within the timeout.
    Timeout,
    /// The HID backend failed (disconnected device, short report, ...).
    Io(String),
}

impl fmt::Display for TransportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TransportError::Timeout => write!(f, "transport timed out"),
            TransportError::Io(msg) => write!(f, "transport I/O error: {msg}"),
        }
    }
}

impl std::error::Error for TransportError {}

/// Minimal byte-level HID transport: one 64-byte report per direction.
pub trait Transport {
    fn write_report(&mut self, report: &[u8; 64]) -> Result<(), TransportError>;
    fn read_report(&mut self, timeout_ms: i32) -> Result<[u8; 64], TransportError>;
}

/// Which configuration collection the transport was opened on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkKind {
    /// Wired `PID 0x226E`: battery read is the `op1A` poll alone.
    Wired,
    /// 2.4 GHz receiver `PID 0x226F`: every battery read is preceded by the
    /// captured `opAA` wake handshake (reply byte 8 == `0xFF` when awake).
    Receiver,
}

impl LinkKind {
    /// Human-readable link name including its USB PID.
    pub fn label(self) -> &'static str {
        match self {
            Self::Wired => "wired (PID 0x226E)",
            Self::Receiver => "2.4 GHz receiver (PID 0x226F)",
        }
    }

    /// True when the captured traffic for this link sends `opAA` before a poll.
    pub fn requires_handshake(self) -> bool {
        matches!(self, Self::Receiver)
    }

    /// Protocol transfer mode (chunk layout and allowlist) for this link.
    pub fn transfer_mode(self) -> TransferMode {
        match self {
            Self::Wired => TransferMode::Wired,
            Self::Receiver => TransferMode::Receiver,
        }
    }
}

/// Errors from a session transaction or recipe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionError {
    /// Outgoing report failed structural validation (bug or corruption).
    InvalidRequest(ProtocolError),
    /// `(opcode, len, offset)` was never observed on the wire; refused unsent.
    UnsupportedShape { opcode: u8, len: u8, offset: u16 },
    /// Every attempt timed out (or the last attempt did).
    Timeout,
    /// Reply byte 7 was non-zero. Treated as failure (exact codes GUESSED).
    DeviceStatus { status: u8 },
    /// Reply bytes 1..6 did not echo the request header.
    HeaderMismatch { byte: usize, expected: u8, actual: u8 },
    /// Reply byte 0 was not the report ID `0x04`.
    BadReplyId { actual: u8 },
    /// HID backend I/O failure.
    TransportIo(String),
    /// Reply payload did not have the length the recipe requires.
    ShortReply { expected: usize, actual: usize },
    /// Receiver `opAA` handshake reply byte 8 was not `0xFF` (mouse asleep).
    HandshakeRejected { reply: u8 },
    /// `op1A` battery reply data could not be decoded.
    Battery(BatteryDecodeError),
    /// `op15` macro payload cannot be chunked for this link (empty list, wired
    /// payload over 56 bytes, ...). Refused before any packet is sent.
    Macro(MacroChunkError),
}

impl fmt::Display for SessionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SessionError::InvalidRequest(e) => write!(f, "refusing to send an invalid request: {e:?}"),
            SessionError::UnsupportedShape { opcode, len, offset } => write!(
                f,
                "refusing to send an uncaptured request shape: opcode 0x{opcode:02X}, len {len}, offset {offset}"
            ),
            SessionError::Timeout => write!(f, "timed out waiting for a matching device reply"),
            SessionError::DeviceStatus { status } => write!(f, "device reported failure status 0x{status:02X}"),
            SessionError::HeaderMismatch { byte, expected, actual } => write!(
                f,
                "reply header mismatch at byte {byte}: expected 0x{expected:02X}, got 0x{actual:02X}"
            ),
            SessionError::BadReplyId { actual } => write!(f, "reply has unexpected report ID 0x{actual:02X}"),
            SessionError::TransportIo(msg) => write!(f, "transport I/O error: {msg}"),
            SessionError::ShortReply { expected, actual } => {
                write!(f, "reply payload length mismatch: expected {expected} bytes, got {actual}")
            }
            SessionError::HandshakeRejected { reply } => write!(
                f,
                "receiver wake handshake not ready: reply byte 8 was 0x{reply:02X}, expected 0xFF (wireless mouse may be asleep)"
            ),
            SessionError::Battery(e) => write!(f, "invalid battery reply: {e}"),
            SessionError::Macro(e) => write!(f, "macro upload refused: {e}"),
        }
    }
}

impl std::error::Error for SessionError {}

/// One decoded read of all three blocks (see [`Link::read_all`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub settings: SettingsBlock,
    pub keymap: KeyMapBlock,
    pub descriptor: DescriptorBlock,
}

/// Transaction session over a byte transport.
pub struct Link<T: Transport> {
    transport: T,
    kind: LinkKind,
    timeout_ms: i32,
    max_attempts: u32,
}

impl<T: Transport> Link<T> {
    /// Wired link (`PID 0x226E`, 1000 ms reply timeout).
    pub fn new(transport: T) -> Self {
        Self::for_link(transport, LinkKind::Wired)
    }

    /// Link opened for `kind`: wired uses the 1000 ms timeout, receiver uses
    /// the 5000 ms receiver timeout (GUESSED, PROTOCOL.md section 6).
    pub fn for_link(transport: T, kind: LinkKind) -> Self {
        let timeout_ms = match kind {
            LinkKind::Wired => DEFAULT_TIMEOUT_MS,
            LinkKind::Receiver => RECEIVER_TIMEOUT_MS,
        };
        Self { transport, kind, timeout_ms, max_attempts: DEFAULT_MAX_ATTEMPTS }
    }

    /// Which physical link this session was opened on.
    pub fn kind(&self) -> LinkKind {
        self.kind
    }

    pub fn with_timeout(mut self, timeout_ms: i32) -> Self {
        self.timeout_ms = timeout_ms;
        self
    }

    pub fn with_max_attempts(mut self, max_attempts: u32) -> Self {
        self.max_attempts = max_attempts;
        self
    }

    pub fn timeout_ms(&self) -> i32 {
        self.timeout_ms
    }

    pub fn max_attempts(&self) -> u32 {
        self.max_attempts
    }

    pub fn transport(&self) -> &T {
        &self.transport
    }

    pub fn transport_mut(&mut self) -> &mut T {
        &mut self.transport
    }

    /// Send one request and wait for its matching, header-validated reply.
    ///
    /// The request is validated and shape-checked for this link's transfer
    /// mode before any I/O. A non-zero reply status byte (byte 7) aborts
    /// immediately without retry. Timeouts, unexpected report IDs and header
    /// mismatches are retried up to `max_attempts`; the last such error is
    /// returned when all attempts fail. Backend I/O errors abort immediately.
    fn exchange_raw(&mut self, request: &[u8; 64]) -> Result<[u8; 64], SessionError> {
        let parsed = parse_request(request).map_err(SessionError::InvalidRequest)?;
        if !is_captured_shape(self.kind.transfer_mode(), parsed.opcode, parsed.len, parsed.offset) {
            return Err(SessionError::UnsupportedShape {
                opcode: parsed.opcode,
                len: parsed.len,
                offset: parsed.offset,
            });
        }

        let mut last: Option<SessionError> = None;
        for _ in 0..self.max_attempts {
            match self.transport.write_report(request) {
                Ok(()) => {}
                Err(TransportError::Timeout) => {
                    last = Some(SessionError::Timeout);
                    continue;
                }
                Err(TransportError::Io(msg)) => return Err(SessionError::TransportIo(msg)),
            }
            match self.transport.read_report(self.timeout_ms) {
                Ok(reply) => match validate_reply(request, &reply) {
                    Ok(_) => return Ok(reply),
                    Err(ReplyError::DeviceStatus { status }) => return Err(SessionError::DeviceStatus { status }),
                    Err(ReplyError::BadReportId { actual }) => last = Some(SessionError::BadReplyId { actual }),
                    Err(ReplyError::HeaderMismatch { byte, expected, actual }) => {
                        last = Some(SessionError::HeaderMismatch { byte, expected, actual })
                    }
                },
                Err(TransportError::Timeout) => last = Some(SessionError::Timeout),
                Err(TransportError::Io(msg)) => return Err(SessionError::TransportIo(msg)),
            }
        }
        Err(last.unwrap_or(SessionError::Timeout))
    }

    /// Send one request and wait for its matching reply; return the reply data
    /// (`reply[8 .. 8+len]`).
    pub fn transact(&mut self, request: &[u8; 64]) -> Result<Vec<u8>, SessionError> {
        let reply = self.exchange_raw(request)?;
        let len = (request[4] as usize).min(56);
        Ok(reply[8..8 + len].to_vec())
    }

    fn transact_array<const N: usize>(&mut self, request: &[u8; 64]) -> Result<[u8; N], SessionError> {
        let data = self.transact(request)?;
        let actual = data.len();
        data.try_into().map_err(|_| SessionError::ShortReply { expected: N, actual })
    }

    fn read_descriptor_chunks_receiver(&mut self) -> Result<DescriptorBlock, SessionError> {
        let reqs = read_descriptor_for(TransferMode::Receiver);
        let d1 = self.transact_array::<24>(&reqs[0])?;
        let d2 = self.transact_array::<10>(&reqs[1])?;
        let mut block = [0u8; DESCRIPTOR_LEN];
        block[..24].copy_from_slice(&d1);
        block[24..DESCRIPTOR_LEN].copy_from_slice(&d2);
        Ok(DescriptorBlock::from_bytes(block))
    }

    fn read_settings_chunks_receiver(&mut self) -> Result<SettingsBlock, SessionError> {
        let reqs = read_settings_chunks_for(TransferMode::Receiver);
        let d1 = self.transact_array::<1>(&reqs[0])?;
        let d2 = self.transact_array::<24>(&reqs[1])?;
        let d3 = self.transact_array::<24>(&reqs[2])?;
        let d4 = self.transact_array::<24>(&reqs[3])?;
        let d5 = self.transact_array::<14>(&reqs[4])?;
        let mut block = [0u8; SETTINGS_LEN];
        block[0] = d1[0];
        block[0..24].copy_from_slice(&d2);
        block[24..48].copy_from_slice(&d3);
        block[48..72].copy_from_slice(&d4);
        block[72..SETTINGS_LEN].copy_from_slice(&d5);
        Ok(SettingsBlock::from_bytes(block))
    }

    fn read_keymap_chunks_receiver(&mut self) -> Result<KeyMapBlock, SessionError> {
        let reqs = read_keymap_chunks_for(TransferMode::Receiver);
        let d1 = self.transact_array::<24>(&reqs[0])?;
        let d2 = self.transact_array::<24>(&reqs[1])?;
        let d3 = self.transact_array::<24>(&reqs[2])?;
        let d4 = self.transact_array::<24>(&reqs[3])?;
        let d5 = self.transact_array::<24>(&reqs[4])?;
        let d6 = self.transact_array::<6>(&reqs[5])?;
        let mut block = [0u8; KEYMAP_LEN];
        block[0..24].copy_from_slice(&d1);
        block[24..48].copy_from_slice(&d2);
        block[48..72].copy_from_slice(&d3);
        block[72..96].copy_from_slice(&d4);
        block[96..120].copy_from_slice(&d5);
        block[120..KEYMAP_LEN].copy_from_slice(&d6);
        Ok(KeyMapBlock::from_bytes(block))
    }

    fn handshake_step(&mut self, gap: std::time::Duration) -> Result<(), SessionError> {
        self.handshake()?;
        std::thread::sleep(gap);
        Ok(())
    }

    fn request_step(&mut self, request: &[u8; REPORT_LEN], gap: std::time::Duration) -> Result<(), SessionError> {
        self.transact(request)?;
        std::thread::sleep(gap);
        Ok(())
    }

    /// `op03` read of the 34-byte descriptor block.
    ///
    /// Wired sends one `34 @ 0` request. Receiver sends `opAA`, then the
    /// captured mode-2 chunks `24 @ 0`, `10 @ 24`.
    pub fn read_descriptor(&mut self) -> Result<DescriptorBlock, SessionError> {
        match self.kind {
            LinkKind::Wired => {
                Ok(DescriptorBlock::from_bytes(self.transact_array::<DESCRIPTOR_LEN>(&read_descriptor())?))
            }
            LinkKind::Receiver => {
                self.handshake()?;
                self.read_descriptor_chunks_receiver()
            }
        }
    }

    /// `op05` read of the 86-byte settings block.
    ///
    /// Wired sends chunks `1@0`, `56@0`, `30@56`. Receiver sends `opAA`, then
    /// the captured mode-2 chunks `1@0`, `24@0`, `24@24`, `24@48`, `14@72`.
    pub fn read_settings(&mut self) -> Result<SettingsBlock, SessionError> {
        match self.kind {
            LinkKind::Wired => {
                let reqs = read_settings_chunks();
                let d1 = self.transact_array::<1>(&reqs[0])?;
                let d2 = self.transact_array::<56>(&reqs[1])?;
                let d3 = self.transact_array::<30>(&reqs[2])?;
                let mut block = [0u8; SETTINGS_LEN];
                block[0] = d1[0];
                block[0..56].copy_from_slice(&d2);
                block[56..SETTINGS_LEN].copy_from_slice(&d3);
                Ok(SettingsBlock::from_bytes(block))
            }
            LinkKind::Receiver => {
                self.handshake()?;
                self.read_settings_chunks_receiver()
            }
        }
    }

    /// `op01` → `op07` chunks → `op02`.
    ///
    /// Wired sends `op07` `56@0`, `56@56`, `14@112`. Receiver sends `opAA`,
    /// `op01`, `op07` `24@0, 24@24, 24@48, 24@72, 24@96, 6@120`, `op02`.
    /// On a failed chunk the sequence is aborted immediately and `op02` is not
    /// sent (PROTOCOL.md section 6).
    pub fn read_keymap(&mut self) -> Result<KeyMapBlock, SessionError> {
        match self.kind {
            LinkKind::Wired => {
                let reqs = read_keymap_chunks();
                self.transact(&begin())?;
                let d1 = self.transact_array::<56>(&reqs[0])?;
                let d2 = self.transact_array::<56>(&reqs[1])?;
                let d3 = self.transact_array::<14>(&reqs[2])?;
                self.transact(&end())?;
                Ok(KeyMapBlock::from_bytes(assemble_keymap(&d1, &d2, &d3)))
            }
            LinkKind::Receiver => {
                self.handshake()?;
                self.transact(&begin())?;
                let keymap = self.read_keymap_chunks_receiver()?;
                self.transact(&end())?;
                Ok(keymap)
            }
        }
    }

    /// Full read sequence exactly as captured at app launch / page refresh.
    ///
    /// Wired: `op01`, `op03` (34 B), `op07` ×3 (126 B), `op02`, `op05` ×3
    /// (86 B). Receiver: `opAA`, `op01`, `op03` 24+10, `op07` 24×5+6, `op02`,
    /// `opAA`, `op05` `1+24+24+24+14`.
    pub fn read_all(&mut self) -> Result<Snapshot, SessionError> {
        match self.kind {
            LinkKind::Wired => {
                self.transact(&begin())?;
                let descriptor = self.read_descriptor()?;
                let keymap = {
                    let reqs = read_keymap_chunks();
                    let d1 = self.transact_array::<56>(&reqs[0])?;
                    let d2 = self.transact_array::<56>(&reqs[1])?;
                    let d3 = self.transact_array::<14>(&reqs[2])?;
                    KeyMapBlock::from_bytes(assemble_keymap(&d1, &d2, &d3))
                };
                self.transact(&end())?;
                let settings = self.read_settings()?;
                Ok(Snapshot { settings, keymap, descriptor })
            }
            LinkKind::Receiver => {
                self.handshake()?;
                self.transact(&begin())?;
                let descriptor = self.read_descriptor_chunks_receiver()?;
                let keymap = self.read_keymap_chunks_receiver()?;
                self.transact(&end())?;
                self.handshake()?;
                let settings = self.read_settings_chunks_receiver()?;
                Ok(Snapshot { settings, keymap, descriptor })
            }
        }
    }

    /// Write the 86-byte settings block.
    ///
    /// Wired: `op01`, `op06` `56@0`, `op06` `30@56`, `op02`. Receiver:
    /// `opAA`, `op01`, `opAA`, `op06` `24@0, 24@24, 24@48, 14@72`, `opAA`,
    /// `op02` (captured in `receiver_write_2g`).
    ///
    /// Uses [`SettingsBlock::write_bytes`], i.e. applies the captured write
    /// template (`03 03` at bytes 61-62 and 70-71) and preserves every other
    /// byte. The wire packets are zero-padded and checksummed over all 64
    /// bytes. On any failed chunk the sequence is aborted; `op02` is not sent.
    pub fn write_settings(&mut self, block: &SettingsBlock) -> Result<(), SessionError> {
        match self.kind {
            LinkKind::Wired => {
                let chunks = write_settings_chunks(&block.write_bytes());
                self.transact(&begin())?;
                self.transact(&chunks[0])?;
                self.transact(&chunks[1])?;
                self.transact(&end())?;
                Ok(())
            }
            LinkKind::Receiver => {
                let chunks = write_settings_chunks_for(&block.write_bytes(), TransferMode::Receiver);
                self.handshake()?;
                self.transact(&begin())?;
                self.handshake()?;
                for chunk in &chunks {
                    self.transact(chunk)?;
                }
                self.handshake()?;
                self.transact(&end())?;
                Ok(())
            }
        }
    }

    /// Write the 126-byte key map.
    ///
    /// Wired replicates the captured `08_button_map` save flow: `op03` read
    /// x2, `op01`, `op09` `56@0`, `56@56`, `14@112`, `op02`. Receiver sends
    /// `opAA`, `op03` 24+10, `opAA`, `op03` 24+10, `opAA`, `op01`, `opAA`,
    /// `op09` `24@0, 24@24, 24@48, 24@72, 24@96, 6@120`, `opAA`, `op02`
    /// (captured in `receiver_keymap_2g`). On any failed step the sequence is
    /// aborted; `op02` is not sent.
    ///
    /// Live testing on wired on 2026-12-25 confirmed the write takes effect on
    /// the mouse and persists across a USB reconnect, but the device's `op07`
    /// key-map read keeps returning the pre-write block afterwards (even from
    /// a fresh process after reconnecting). Whether the receiver has the same
    /// stale read-back is UNKNOWN (no `op07` after `op09` in the receiver
    /// capture). Callers cannot use `op07` read-back alone to verify a
    /// key-map write; see `classify_keymap_readback` in the CLI.
    ///
    /// The captured app left 25-40 ms between a reply and the next request in
    /// this flow; we mirror that gap (40 ms) for both links. Whether the delay
    /// is strictly required was not isolated.
    pub fn write_keymap(&mut self, block: &KeyMapBlock) -> Result<(), SessionError> {
        let gap = std::time::Duration::from_millis(KEYMAP_WRITE_GAP_MS);
        match self.kind {
            LinkKind::Wired => {
                let chunks = write_keymap_chunks(block.as_bytes());
                // The captured app reads the descriptor twice before every
                // key-map write (frames 13753..13779).
                self.read_descriptor()?;
                std::thread::sleep(gap);
                self.read_descriptor()?;
                std::thread::sleep(gap);
                self.transact(&begin())?;
                std::thread::sleep(gap);
                self.transact(&chunks[0])?;
                std::thread::sleep(gap);
                self.transact(&chunks[1])?;
                std::thread::sleep(gap);
                self.transact(&chunks[2])?;
                std::thread::sleep(gap);
                self.transact(&end())?;
                std::thread::sleep(gap);
                Ok(())
            }
            LinkKind::Receiver => {
                let chunks = write_keymap_chunks_for(block.as_bytes(), TransferMode::Receiver);
                let desc_chunks = read_descriptor_for(TransferMode::Receiver);
                self.handshake_step(gap)?;
                self.request_step(&desc_chunks[0], gap)?;
                self.request_step(&desc_chunks[1], gap)?;
                self.handshake_step(gap)?;
                self.request_step(&desc_chunks[0], gap)?;
                self.request_step(&desc_chunks[1], gap)?;
                self.handshake_step(gap)?;
                self.request_step(&begin(), gap)?;
                self.handshake_step(gap)?;
                for chunk in &chunks {
                    self.request_step(chunk, gap)?;
                }
                self.handshake_step(gap)?;
                self.request_step(&end(), gap)?;
                Ok(())
            }
        }
    }

    /// Upload the whole stored macro list with `op15` (PROTOCOL.md 5.5).
    ///
    /// Receiver chunks are 24 bytes (`m04`, `m08`): `opAA`, `op03` `24@0` +
    /// `10@24`, `opAA`, `op01`, `opAA`, `op15` chunks, `opAA`, `op02`, with the
    /// same 40 ms inter-step gap as [`Link::write_keymap`]. Wired sends the
    /// single captured packet shape (`28_btn_macro`): `op03` 34 B, `op01`,
    /// `op15` (at most 56 bytes), `op02`; larger payloads are refused for
    /// wired before any packet is sent because multi-packet wired chunking was
    /// never observed. On any failed step the sequence is aborted and `op02`
    /// is not sent.
    ///
    /// This only uploads the list; assigning a macro also rewrites the key map
    /// with [`Link::write_keymap`] in the same session (see the GUI worker).
    pub fn upload_macros(&mut self, payload: &[u8]) -> Result<(), SessionError> {
        let chunks = write_macro_chunks_for(payload, self.kind.transfer_mode())
            .map_err(SessionError::Macro)?;
        let gap = std::time::Duration::from_millis(KEYMAP_WRITE_GAP_MS);
        match self.kind {
            LinkKind::Wired => {
                self.read_descriptor()?;
                std::thread::sleep(gap);
                self.transact(&begin())?;
                std::thread::sleep(gap);
                for chunk in &chunks {
                    self.transact(chunk)?;
                    std::thread::sleep(gap);
                }
                self.transact(&end())?;
                std::thread::sleep(gap);
                Ok(())
            }
            LinkKind::Receiver => {
                self.handshake_step(gap)?;
                let desc_chunks = read_descriptor_for(TransferMode::Receiver);
                self.request_step(&desc_chunks[0], gap)?;
                self.request_step(&desc_chunks[1], gap)?;
                self.handshake_step(gap)?;
                self.request_step(&begin(), gap)?;
                self.handshake_step(gap)?;
                for chunk in &chunks {
                    self.request_step(chunk, gap)?;
                }
                self.handshake_step(gap)?;
                self.request_step(&end(), gap)?;
                Ok(())
            }
        }
    }

    /// Send the captured receiver-only `opAA` wake handshake and require reply
    /// byte 8 to be `0xFF` (captured awake value; `0x00` was captured while
    /// the receiver was asleep, see `battery_A_wake_probe_2g.pcap`).
    pub fn handshake(&mut self) -> Result<(), SessionError> {
        let reply = self.exchange_raw(&handshake())?;
        if reply[8] == 0xFF {
            Ok(())
        } else {
            Err(SessionError::HandshakeRejected { reply: reply[8] })
        }
    }

    /// `op1A` battery/status poll: returns battery percentage and power state.
    pub fn poll(&mut self) -> Result<[u8; POLL_DATA_LEN], SessionError> {
        self.transact_array::<POLL_DATA_LEN>(&poll())
    }

    /// One battery read without the wake retry loop: receiver sends `opAA`
    /// then `op1A`; wired sends only `op1A` (as captured).
    pub fn read_battery_once(&mut self, link: LinkKind) -> Result<BatteryReading, SessionError> {
        if link.requires_handshake() {
            self.handshake()?;
        }
        let data = self.poll()?;
        BatteryReading::decode(&data).map_err(SessionError::Battery)
    }
}

/// True when a failed operation over `kind` may be retried because a
/// wireless mouse/receiver is asleep. Wired never retries; receiver retries
/// only the captured asleep-handshake rejection and reply timeouts.
pub fn is_wake_retryable(kind: LinkKind, err: &SessionError) -> bool {
    matches!(kind, LinkKind::Receiver)
        && matches!(err, SessionError::HandshakeRejected { .. } | SessionError::Timeout)
}

/// Retry one whole operation while `kind` can still wake before `deadline`.
///
/// `op` is called at least once. When it fails with a wake-retryable error
/// (see [`is_wake_retryable`]) and `deadline` has not been reached, `on_retry`
/// is called with the error, then the thread sleeps for `pause` and `op` runs
/// again. Any other error, or an expired deadline, returns immediately without
/// sleeping.
pub fn retry_while_waking<T, F>(
    kind: LinkKind,
    deadline: std::time::Instant,
    pause: std::time::Duration,
    mut on_retry: impl FnMut(&SessionError),
    mut op: F,
) -> Result<T, SessionError>
where
    F: FnMut() -> Result<T, SessionError>,
{
    loop {
        match op() {
            Ok(value) => return Ok(value),
            Err(err) => {
                if !is_wake_retryable(kind, &err) || std::time::Instant::now() >= deadline {
                    return Err(err);
                }
                on_retry(&err);
                std::thread::sleep(pause);
            }
        }
    }
}

fn assemble_keymap(d1: &[u8; 56], d2: &[u8; 56], d3: &[u8; 14]) -> [u8; KEYMAP_LEN] {
    let mut block = [0u8; KEYMAP_LEN];
    block[0..56].copy_from_slice(d1);
    block[56..112].copy_from_slice(d2);
    block[112..KEYMAP_LEN].copy_from_slice(d3);
    block
}
