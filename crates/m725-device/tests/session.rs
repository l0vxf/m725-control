//! Session-layer tests using a scripted in-memory transport and the captured
//! frames from PROTOCOL.md Appendix A. No hardware is touched.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use m725_device::{
    is_wake_retryable, retry_while_waking, Link, LinkKind, SessionError, Transport, TransportError,
};
use m725_protocol::*;

fn hex(s: &str) -> Vec<u8> {
    let s: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    assert!(s.len() % 2 == 0);
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

/// Parse a captured frame prefix (up to the last non-zero byte) and zero-pad
/// it to a full 64-byte report. Captured frames have zero bytes after that.
fn frame(prefix: &str) -> [u8; 64] {
    let v = hex(prefix);
    assert!(v.len() <= 64, "frame prefix longer than 64 bytes");
    let mut out = [0u8; 64];
    out[..v.len()].copy_from_slice(&v);
    out
}

/// Device reply = request header echo + data, zero-padded.
fn reply_with(req: &[u8; 64], data: &[u8]) -> [u8; 64] {
    assert!(data.len() <= 56);
    let mut out = [0u8; 64];
    out[..8].copy_from_slice(&req[..8]);
    out[8..8 + data.len()].copy_from_slice(data);
    out
}

const OP01: &str = "0401000100000000";
const OP02: &str = "0402000200000000";
const POLL_REQ: &str = "041C001A02000000";
const POLL_RSP: &str = "041C001A020000006402";
const OP03_REQ: &str = "0425000322000000";
const OP03_RSP: &str = "0425000322000000AA550000202A1803012589269500E4000005";
const OP05_1_REQ: &str = "0406000501000000";
const OP05_2_REQ: &str = "043D000538000000";
const OP05_3_REQ: &str = "045B00051E380000";
const OP07_1_REQ: &str = "043F000738000000";
const OP07_1_RSP: &str = "043F000738000000100100100400100200101000100800130300A03000A03100";
const OP07_2_REQ: &str = "0477000738380000";
const OP07_3_REQ: &str = "048500070E700000";
const OP09_1: &str = "045D020938000000100100100400100200130300100800130300A03000A03100";
const OP09_2: &str = "0479000938380000";
const OP09_3: &str = "048700090E700000";
const HANDSHAKE_REQ: &str = "04AA00AA00000000";
const HANDSHAKE_RSP_AWAKE: &str = "04AA00AA00000000FF";
const HANDSHAKE_RSP_ASLEEP: &str = "04AA00AA0000000000";
const POLL_RSP_RECEIVER_97: &str = "041C001A020000006100";

// Captured receiver request headers (mode 2), PROTOCOL.md 5.6 and
// battery_A_high_2g.
const RX_OP03_24: &str = "041B000318000000";
const RX_OP03_10_24: &str = "042500030A180000";
const RX_OP05_1: &str = "0406000501000000";
const RX_OP05_24_0: &str = "041D000518000000";
const RX_OP05_24_24: &str = "0435000518180000";
const RX_OP05_24_48: &str = "044D000518300000";
const RX_OP05_14_72: &str = "045B00050E480000";
const RX_OP07_24_0: &str = "041F000718000000";
const RX_OP07_24_24: &str = "0437000718180000";
const RX_OP07_24_48: &str = "044F000718300000";
const RX_OP07_24_72: &str = "0467000718480000";
const RX_OP07_24_96: &str = "047F000718600000";
const RX_OP07_6_120: &str = "0485000706780000";

/// 86-byte settings block from the first captured receiver write
/// (`receiver_write_2g`); bytes 61-62 and 70-71 already hold the `03 03` write
/// template, so `write_bytes()` leaves it unchanged.
const RX_WRITE_BLOCK: &str = concat!(
    "00010402000100ff000000030200010007079001ff000001",
    "000e0e20030000ff01001f1f400600ff0001002f2f800c00",
    "ffff010050500019ff00ff00000303000000000000000303",
    "0000000000030a030a0000000000",
);

fn rx_write_block() -> [u8; 86] {
    hex(RX_WRITE_BLOCK).try_into().expect("86 bytes")
}

/// Launch-read 86-byte block (01_app_launch op05 replies).
const READ86: &str = concat!(
    "00010402000100FF0000000202000100",
    "07079001FF000001000F0F20030000FF",
    "01001F1F400600FF0001002F2F800C00",
    "FFFF01004F4F0019FF00FF0000000000",
    "00000000000000000000000000030A03",
    "0A0100000000"
);

fn read_block() -> [u8; 86] {
    hex(READ86).try_into().expect("86 bytes")
}

fn keymap_read_block() -> [u8; 126] {
    let mut v = hex("100100100400100200101000100800130300A03000A03100");
    v.resize(126, 0);
    v.try_into().unwrap()
}

fn descriptor() -> [u8; 34] {
    hex("AA550000202A1803012589269500E400000500000000000000000000000000000000")
        .try_into()
        .expect("34 bytes")
}

#[derive(Default)]
struct ScriptedTransport {
    reads: VecDeque<Result<[u8; 64], TransportError>>,
    writes: Vec<[u8; 64]>,
    timeouts: Vec<i32>,
    write_error: Option<TransportError>,
}

impl ScriptedTransport {
    fn new() -> Self {
        Self::default()
    }

    fn reply(mut self, rsp: [u8; 64]) -> Self {
        self.reads.push_back(Ok(rsp));
        self
    }

    fn fail_read(mut self, e: TransportError) -> Self {
        self.reads.push_back(Err(e));
        self
    }
}

impl Transport for ScriptedTransport {
    fn write_report(&mut self, report: &[u8; 64]) -> Result<(), TransportError> {
        if let Some(e) = self.write_error.take() {
            return Err(e);
        }
        self.writes.push(*report);
        Ok(())
    }

    fn read_report(&mut self, timeout_ms: i32) -> Result<[u8; 64], TransportError> {
        self.timeouts.push(timeout_ms);
        self.reads.pop_front().expect("script ran out of queued reads")
    }
}

/// Script for one full captured launch read sequence.
fn launch_read_script() -> ScriptedTransport {
    let read = read_block();
    let mut t = ScriptedTransport::new();
    t = t.reply(frame(OP01));
    t = t.reply(frame(OP03_RSP));
    t = t.reply(frame(OP07_1_RSP));
    t = t.reply(frame(OP07_2_REQ));
    t = t.reply(frame(OP07_3_REQ));
    t = t.reply(frame(OP02));
    t = t.reply(frame(OP05_1_REQ));
    t = t.reply(reply_with(&frame(OP05_2_REQ), &read[0..56]));
    t = t.reply(reply_with(&frame(OP05_3_REQ), &read[56..86]));
    t
}

#[test]
fn read_all_follows_captured_launch_recipe_and_assembles_blocks() {
    let mut link = Link::new(launch_read_script());
    let snap = link.read_all().unwrap();

    assert_eq!(snap.settings.as_bytes(), &read_block());
    assert_eq!(snap.keymap.as_bytes(), &keymap_read_block());
    assert_eq!(snap.descriptor.as_bytes(), &descriptor());
    assert!(snap.descriptor.magic_ok());

    let expected_writes = [
        frame(OP01),
        frame(OP03_REQ),
        frame(OP07_1_REQ),
        frame(OP07_2_REQ),
        frame(OP07_3_REQ),
        frame(OP02),
        frame(OP05_1_REQ),
        frame(OP05_2_REQ),
        frame(OP05_3_REQ),
    ];
    assert_eq!(link.transport().writes, expected_writes);
    assert_eq!(link.transport().timeouts, vec![1000; 9]);
    assert!(link.transport().reads.is_empty(), "all scripted replies consumed");
}

#[test]
fn read_settings_sends_the_three_captured_op05_chunks() {
    let read = read_block();
    let t = ScriptedTransport::new()
        .reply(frame(OP05_1_REQ))
        .reply(reply_with(&frame(OP05_2_REQ), &read[0..56]))
        .reply(reply_with(&frame(OP05_3_REQ), &read[56..86]));
    let mut link = Link::new(t);
    assert_eq!(link.read_settings().unwrap().as_bytes(), &read);
    assert_eq!(
        link.transport().writes,
        vec![frame(OP05_1_REQ), frame(OP05_2_REQ), frame(OP05_3_REQ)]
    );
}

#[test]
fn read_keymap_is_bracketed_by_begin_end_and_assembles_126_bytes() {
    let t = ScriptedTransport::new()
        .reply(frame(OP01))
        .reply(frame(OP07_1_RSP))
        .reply(frame(OP07_2_REQ))
        .reply(frame(OP07_3_REQ))
        .reply(frame(OP02));
    let mut link = Link::new(t);
    assert_eq!(link.read_keymap().unwrap().as_bytes(), &keymap_read_block());
    assert_eq!(
        link.transport().writes,
        vec![
            frame(OP01),
            frame(OP07_1_REQ),
            frame(OP07_2_REQ),
            frame(OP07_3_REQ),
            frame(OP02)
        ]
    );
}

#[test]
fn read_descriptor_sends_one_op03_and_returns_34_bytes() {
    let t = ScriptedTransport::new().reply(frame(OP03_RSP));
    let mut link = Link::new(t);
    let d = link.read_descriptor().unwrap();
    assert_eq!(d.as_bytes(), &descriptor());
    assert!(d.magic_ok());
    assert_eq!(link.transport().writes, vec![frame(OP03_REQ)]);
}

#[test]
fn write_settings_emits_begin_two_chunks_end_and_zero_pads_second_chunk() {
    // Launch settings with Dpi2 (index 1) changed 800 -> 750.
    let mut block = SettingsBlock::from_bytes(read_block());
    block.set_preset_dpi(1, 750).unwrap();

    let wire = block.write_bytes();
    assert_eq!((wire[25], wire[26]), (0x0E, 0x0E));
    assert_eq!((wire[61], wire[62], wire[70], wire[71]), (3, 3, 3, 3));
    let chunks = write_settings_chunks(&wire);
    assert_eq!(&chunks[1][..8], &[0x04, 0x81, 0x02, 0x06, 0x1E, 0x38, 0x00, 0x00]);
    assert_eq!(&chunks[1][8..38], &wire[56..86]);

    let t = ScriptedTransport::new()
        .reply(frame(OP01))
        .reply(chunks[0])
        .reply(chunks[1])
        .reply(frame(OP02));
    let mut link = Link::new(t);
    link.write_settings(&block).unwrap();

    assert_eq!(
        link.transport().writes,
        vec![frame(OP01), chunks[0], chunks[1], frame(OP02)]
    );
    // The DPI change is in chunk 1's payload; chunk 2 carries the write
    // template bytes 03 03 at absolute 61-62 and 70-71 and zero padding after
    // the 30-byte payload.
    assert_eq!(&link.transport().writes[1][8 + 25..8 + 27], &[0x0E, 0x0E]);
    let c2 = &link.transport().writes[2];
    assert_eq!((c2[8 + 5], c2[8 + 6], c2[8 + 14], c2[8 + 15]), (3, 3, 3, 3));
    assert!(c2[38..].iter().all(|&b| b == 0));
    assert_eq!(link.transport().timeouts, vec![1000; 4]);
}

#[test]
fn write_keymap_emits_captured_two_descriptor_reads_then_begin_chunks_end() {
    // 08_button_map save flow (frames 13753..13779, repeated at 17121.. and
    // 18121..): op03 read x2 -> op01 -> op09 56@0, 56@56, 14@112 -> op02.
    let mut km = KeyMapBlock::from_bytes(keymap_read_block());
    km.set_code(3, 0x130300).unwrap();
    let chunks = write_keymap_chunks(km.as_bytes());
    assert_eq!(chunks[0], frame(OP09_1));
    assert_eq!(chunks[1], frame(OP09_2));
    assert_eq!(chunks[2], frame(OP09_3));

    let t = ScriptedTransport::new()
        .reply(frame(OP03_RSP))
        .reply(frame(OP03_RSP))
        .reply(frame(OP01))
        .reply(chunks[0])
        .reply(chunks[1])
        .reply(chunks[2])
        .reply(frame(OP02));
    let mut link = Link::new(t);
    link.write_keymap(&km).unwrap();

    assert_eq!(
        link.transport().writes,
        vec![
            frame(OP03_REQ),
            frame(OP03_REQ),
            frame(OP01),
            frame(OP09_1),
            frame(OP09_2),
            frame(OP09_3),
            frame(OP02)
        ]
    );
}

#[test]
fn failed_descriptor_read_in_keymap_prelude_aborts_before_begin() {
    let km = KeyMapBlock::from_bytes(keymap_read_block());
    let mut failed = frame(OP03_RSP);
    failed[7] = 0xFF;
    let t = ScriptedTransport::new()
        .reply(frame(OP03_RSP))
        .reply(failed)
        .reply(frame(OP01));
    let mut link = Link::new(t);
    assert_eq!(link.write_keymap(&km), Err(SessionError::DeviceStatus { status: 0xFF }));
    assert_eq!(link.transport().writes, vec![frame(OP03_REQ), frame(OP03_REQ)]);
    assert!(!link.transport().writes.contains(&frame(OP01)));
}

#[test]
fn failed_chunk_retries_three_times_then_aborts_without_sending_end() {
    let block = SettingsBlock::from_bytes(read_block());
    let chunks = write_settings_chunks(&block.write_bytes());
    let t = ScriptedTransport::new()
        .reply(frame(OP01))
        .reply(chunks[0])
        .fail_read(TransportError::Timeout)
        .fail_read(TransportError::Timeout)
        .fail_read(TransportError::Timeout);
    let mut link = Link::new(t);
    assert_eq!(link.write_settings(&block), Err(SessionError::Timeout));

    let writes = &link.transport().writes;
    assert_eq!(writes.len(), 5, "begin + chunk1 + three attempts of chunk2");
    assert_eq!(writes[0], frame(OP01));
    assert_eq!(writes[1], chunks[0]);
    for w in &writes[2..] {
        assert_eq!(w, &chunks[1]);
    }
    assert!(!writes.contains(&frame(OP02)), "op02 must not be sent after a failed chunk");
}

#[test]
fn retries_after_header_mismatch_and_succeeds_on_second_attempt() {
    // First reply is an op01 echo (wrong opcode for our op03 request).
    let t = ScriptedTransport::new()
        .reply(frame(OP01))
        .reply(frame(OP03_RSP));
    let mut link = Link::new(t);
    assert_eq!(link.read_descriptor().unwrap().as_bytes(), &descriptor());
    assert_eq!(link.transport().writes, vec![frame(OP03_REQ), frame(OP03_REQ)]);
}

#[test]
fn gives_up_after_three_mismatched_replies_with_the_last_error() {
    // Same echoed header as the op03 request except the opcode byte.
    let mut wrong_opcode = frame(OP03_RSP);
    wrong_opcode[3] = OP_BEGIN;
    let t = ScriptedTransport::new()
        .reply(wrong_opcode)
        .reply(wrong_opcode)
        .reply(wrong_opcode);
    let mut link = Link::new(t);
    assert_eq!(
        link.read_descriptor(),
        Err(SessionError::HeaderMismatch { byte: 3, expected: OP_READ_DESCRIPTOR, actual: OP_BEGIN })
    );
    assert_eq!(link.transport().writes.len(), 3);
}

#[test]
fn nonzero_status_byte_aborts_immediately_without_retry() {
    let mut failed = frame(OP03_RSP);
    failed[7] = 0xFF;
    let t = ScriptedTransport::new().reply(failed).reply(frame(OP03_RSP));
    let mut link = Link::new(t);
    assert_eq!(link.read_descriptor(), Err(SessionError::DeviceStatus { status: 0xFF }));
    assert_eq!(link.transport().writes.len(), 1, "must not retry or continue after a failure status");
}

#[test]
fn timeouts_are_retried_then_reported() {
    let t = ScriptedTransport::new()
        .fail_read(TransportError::Timeout)
        .fail_read(TransportError::Timeout)
        .fail_read(TransportError::Timeout);
    let mut link = Link::new(t);
    assert_eq!(link.read_descriptor(), Err(SessionError::Timeout));
    assert_eq!(link.transport().writes, vec![frame(OP03_REQ); 3]);
}

#[test]
fn timeout_and_attempt_count_are_configurable() {
    let t = ScriptedTransport::new()
        .fail_read(TransportError::Timeout)
        .fail_read(TransportError::Timeout);
    let mut link = Link::new(t).with_timeout(250).with_max_attempts(2);
    assert_eq!(link.timeout_ms(), 250);
    assert_eq!(link.max_attempts(), 2);
    assert_eq!(link.read_descriptor(), Err(SessionError::Timeout));
    assert_eq!(link.transport().writes.len(), 2);
    assert_eq!(link.transport().timeouts, vec![250, 250]);
}

#[test]
fn io_error_on_write_aborts_without_retry() {
    let mut t = ScriptedTransport::new();
    t.write_error = Some(TransportError::Io("device gone".into()));
    let mut link = Link::new(t);
    assert_eq!(link.read_descriptor(), Err(SessionError::TransportIo("device gone".into())));
    assert!(link.transport().writes.is_empty());
    assert!(link.transport().reads.is_empty());
}

#[test]
fn write_timeout_is_retried() {
    let mut t = ScriptedTransport::new().reply(frame(OP01));
    t.write_error = Some(TransportError::Timeout);
    let mut link = Link::new(t);
    assert_eq!(link.transact(&begin()).unwrap(), Vec::<u8>::new());
    assert_eq!(link.transport().writes, vec![frame(OP01)]);
}

#[test]
fn read_all_aborts_without_end_or_settings_when_descriptor_fails() {
    let t = ScriptedTransport::new()
        .reply(frame(OP01))
        .fail_read(TransportError::Timeout)
        .fail_read(TransportError::Timeout)
        .fail_read(TransportError::Timeout);
    let mut link = Link::new(t);
    assert_eq!(link.read_all(), Err(SessionError::Timeout));

    let writes = &link.transport().writes;
    assert_eq!(
        writes,
        &vec![frame(OP01), frame(OP03_REQ), frame(OP03_REQ), frame(OP03_REQ)]
    );
    assert!(!writes.contains(&frame(OP02)), "op02 must not be sent after a failed read");
    assert!(writes.iter().all(|w| w[3] != OP_READ_SETTINGS), "settings must not be read after abort");
}

#[test]
fn read_all_stops_before_end_and_settings_if_a_keymap_chunk_fails() {
    let mut bad_status = frame(OP07_2_REQ);
    bad_status[7] = 0xFF; // failure status byte
    let t = ScriptedTransport::new()
        .reply(frame(OP01))
        .reply(frame(OP03_RSP))
        .reply(frame(OP07_1_RSP))
        .reply(bad_status);
    let mut link = Link::new(t);
    assert_eq!(link.read_all(), Err(SessionError::DeviceStatus { status: 0xFF }));

    let writes = &link.transport().writes;
    assert_eq!(writes.len(), 4, "begin, op03, op07 chunk 1, op07 chunk 2 (once)");
    assert_eq!(writes[3], frame(OP07_2_REQ));
    assert!(!writes.contains(&frame(OP02)), "op02 must not be sent after a failed chunk");
    assert!(writes.iter().all(|w| w[3] != OP_READ_SETTINGS), "settings must not be read after abort");
}

#[test]
fn mismatched_keymap_write_chunk_retries_three_times_without_continuing() {
    let km = KeyMapBlock::from_bytes(keymap_read_block());
    let chunks = write_keymap_chunks(km.as_bytes());
    // op07 reply does not echo the op09 chunk, so every attempt mismatches.
    let t = ScriptedTransport::new()
        .reply(frame(OP03_RSP))
        .reply(frame(OP03_RSP))
        .reply(frame(OP01))
        .reply(frame(OP07_1_RSP))
        .reply(frame(OP07_1_RSP))
        .reply(frame(OP07_1_RSP));
    let mut link = Link::new(t);
    assert!(matches!(
        link.write_keymap(&km),
        Err(SessionError::HeaderMismatch { .. })
    ));

    let writes = &link.transport().writes;
    assert_eq!(writes.len(), 6, "two op03 reads + begin + three attempts of the first chunk");
    assert_eq!(writes[0], frame(OP03_REQ));
    assert_eq!(writes[1], frame(OP03_REQ));
    assert_eq!(writes[2], frame(OP01));
    for w in &writes[3..] {
        assert_eq!(w, &chunks[0]);
    }
    assert!(!writes.contains(&chunks[1]));
    assert!(!writes.contains(&chunks[2]));
    assert!(!writes.contains(&frame(OP02)), "op02 must not be sent after a failed chunk");
}

#[test]
fn transact_rejects_invalid_or_never_captured_requests_before_touching_transport() {
    // Bad checksum.
    let mut bad = build_request(OP_READ_SETTINGS, 0, &[0u8; 56]).unwrap();
    bad[8] ^= 0x01;
    let mut link = Link::new(ScriptedTransport::new());
    let stored = u16::from_le_bytes([bad[1], bad[2]]);
    let computed = checksum(&bad);
    assert_eq!(
        link.transact(&bad),
        Err(SessionError::InvalidRequest(ProtocolError::ChecksumMismatch { stored, computed }))
    );
    assert!(link.transport().writes.is_empty());
    assert!(link.transport().reads.is_empty());

    // Static-only / unknown opcode (0x04 = descriptor write, never observed).
    let unseen_op = build_request(0x04, 0, &[0u8; 34]).unwrap();
    let mut link = Link::new(ScriptedTransport::new());
    assert_eq!(
        link.transact(&unseen_op),
        Err(SessionError::UnsupportedShape { opcode: 0x04, len: 34, offset: 0 })
    );
    assert!(link.transport().writes.is_empty());

    // Confirmed opcode but a chunk shape that was never captured.
    for (op, off, len) in [
        (OP_READ_SETTINGS, 56u16, 56u8),
        (OP_WRITE_SETTINGS, 0, 30),
        (OP_WRITE_SETTINGS, 56, 56),
        (OP_WRITE_KEYMAP, 0, 14),
        (OP_POLL, 56, 2),
    ] {
        let req = build_request(op, off, &vec![0u8; len as usize]).unwrap();
        let mut link = Link::new(ScriptedTransport::new());
        assert_eq!(
            link.transact(&req),
            Err(SessionError::UnsupportedShape { opcode: op, len, offset: off }),
            "op {op:#x} len {len} off {off}"
        );
        assert!(link.transport().writes.is_empty());
    }
}

#[test]
fn poll_sends_captured_request_and_returns_two_status_bytes() {
    let t = ScriptedTransport::new().reply(frame(POLL_RSP));
    let mut link = Link::new(t);
    assert_eq!(link.poll().unwrap(), [0x64, 0x02]);
    assert_eq!(link.transport().writes, vec![frame(POLL_REQ)]);
}

#[test]
fn wired_battery_read_sends_only_the_captured_poll_and_decodes_64_02() {
    let t = ScriptedTransport::new().reply(frame(POLL_RSP));
    let mut link = Link::new(t);
    let reading = link.read_battery_once(LinkKind::Wired).unwrap();
    assert_eq!(reading, BatteryReading { percent: 100, power: PowerState::FullyCharged });
    assert_eq!(link.transport().writes, vec![frame(POLL_REQ)]);
}

#[test]
fn receiver_battery_read_sends_handshake_then_poll_and_decodes_61_00() {
    // battery_A_high_2g: 04 AA ... -> FF; 04 1C 00 1A 02 ... -> 61 00.
    let t = ScriptedTransport::new()
        .reply(frame(HANDSHAKE_RSP_AWAKE))
        .reply(frame(POLL_RSP_RECEIVER_97));
    let mut link = Link::for_link(t, LinkKind::Receiver);
    let reading = link.read_battery_once(LinkKind::Receiver).unwrap();
    assert_eq!(reading, BatteryReading { percent: 97, power: PowerState::NotCharging });
    assert_eq!(link.transport().writes, vec![frame(HANDSHAKE_REQ), frame(POLL_REQ)]);
}

#[test]
fn asleep_receiver_handshake_is_rejected_and_does_not_send_the_poll() {
    // battery_A_wake_probe_2g: asleep handshake reply echoes the header with
    // payload[0] = 0x00; the app does not poll until the handshake returns FF.
    let t = ScriptedTransport::new().reply(frame(HANDSHAKE_RSP_ASLEEP));
    let mut link = Link::for_link(t, LinkKind::Receiver);
    assert_eq!(
        link.read_battery_once(LinkKind::Receiver),
        Err(SessionError::HandshakeRejected { reply: 0x00 })
    );
    assert_eq!(link.transport().writes, vec![frame(HANDSHAKE_REQ)]);
    assert!(link.transport().reads.is_empty(), "poll reply was not requested");
}

#[test]
fn receiver_wake_is_retried_by_calling_again_after_asleep_reply() {
    let t = ScriptedTransport::new()
        .reply(frame(HANDSHAKE_RSP_ASLEEP))
        .reply(frame(HANDSHAKE_RSP_AWAKE))
        .reply(frame(POLL_RSP_RECEIVER_97));
    let mut link = Link::for_link(t, LinkKind::Receiver);
    assert_eq!(
        link.read_battery_once(LinkKind::Receiver),
        Err(SessionError::HandshakeRejected { reply: 0x00 })
    );
    let reading = link.read_battery_once(LinkKind::Receiver).unwrap();
    assert_eq!(reading.percent, 97);
    assert_eq!(link.transport().writes, vec![frame(HANDSHAKE_REQ), frame(HANDSHAKE_REQ), frame(POLL_REQ)]);
}

#[test]
fn receiver_poll_with_unknown_battery_reply_is_an_error() {
    let t = ScriptedTransport::new()
        .reply(frame(HANDSHAKE_RSP_AWAKE))
        .reply(frame("041C001A020000006103"));
    let mut link = Link::for_link(t, LinkKind::Receiver);
    assert_eq!(
        link.read_battery_once(LinkKind::Receiver),
        Err(SessionError::Battery(BatteryDecodeError::UnknownPowerState { code: 3 }))
    );
}

#[test]
fn receiver_link_uses_5000ms_timeout_and_wired_uses_1000ms() {
    let wired = Link::new(ScriptedTransport::new());
    assert_eq!(wired.kind(), LinkKind::Wired);
    assert_eq!(wired.timeout_ms(), 1000);

    let receiver = Link::for_link(ScriptedTransport::new(), LinkKind::Receiver);
    assert_eq!(receiver.kind(), LinkKind::Receiver);
    assert_eq!(receiver.timeout_ms(), 5000);
    assert_eq!(receiver.with_timeout(250).timeout_ms(), 250);
    assert_eq!(Link::new(ScriptedTransport::new()).with_timeout(250).timeout_ms(), 250);
    assert_eq!(LinkKind::Wired.transfer_mode(), TransferMode::Wired);
    assert_eq!(LinkKind::Receiver.transfer_mode(), TransferMode::Receiver);
}

#[test]
fn receiver_standalone_reads_send_handshake_then_captured_chunks() {
    // Descriptor: opAA -> op03 24@0, 10@24.
    let desc = descriptor();
    let t = ScriptedTransport::new()
        .reply(frame(HANDSHAKE_RSP_AWAKE))
        .reply(reply_with(&frame(RX_OP03_24), &desc[0..24]))
        .reply(reply_with(&frame(RX_OP03_10_24), &desc[24..34]));
    let mut link = Link::for_link(t, LinkKind::Receiver);
    assert_eq!(link.read_descriptor().unwrap().as_bytes(), &desc);
    assert_eq!(
        link.transport().writes,
        vec![frame(HANDSHAKE_REQ), frame(RX_OP03_24), frame(RX_OP03_10_24)]
    );
    assert!(link.transport().reads.is_empty());

    // Settings: opAA -> op05 1@0, 24@0, 24@24, 24@48, 14@72.
    let read = read_block();
    let t = ScriptedTransport::new()
        .reply(frame(HANDSHAKE_RSP_AWAKE))
        .reply(reply_with(&frame(RX_OP05_1), &read[0..1]))
        .reply(reply_with(&frame(RX_OP05_24_0), &read[0..24]))
        .reply(reply_with(&frame(RX_OP05_24_24), &read[24..48]))
        .reply(reply_with(&frame(RX_OP05_24_48), &read[48..72]))
        .reply(reply_with(&frame(RX_OP05_14_72), &read[72..86]));
    let mut link = Link::for_link(t, LinkKind::Receiver);
    assert_eq!(link.read_settings().unwrap().as_bytes(), &read);
    assert_eq!(
        link.transport().writes,
        vec![
            frame(HANDSHAKE_REQ),
            frame(RX_OP05_1),
            frame(RX_OP05_24_0),
            frame(RX_OP05_24_24),
            frame(RX_OP05_24_48),
            frame(RX_OP05_14_72)
        ]
    );
    assert!(link.transport().reads.is_empty());

    // Key map: opAA -> op01 -> op07 24@0, 24@24, 24@48, 24@72, 24@96, 6@120 -> op02.
    let km = keymap_read_block();
    let t = ScriptedTransport::new()
        .reply(frame(HANDSHAKE_RSP_AWAKE))
        .reply(frame(OP01))
        .reply(reply_with(&frame(RX_OP07_24_0), &km[0..24]))
        .reply(reply_with(&frame(RX_OP07_24_24), &km[24..48]))
        .reply(reply_with(&frame(RX_OP07_24_48), &km[48..72]))
        .reply(reply_with(&frame(RX_OP07_24_72), &km[72..96]))
        .reply(reply_with(&frame(RX_OP07_24_96), &km[96..120]))
        .reply(reply_with(&frame(RX_OP07_6_120), &km[120..126]))
        .reply(frame(OP02));
    let mut link = Link::for_link(t, LinkKind::Receiver);
    assert_eq!(link.read_keymap().unwrap().as_bytes(), &km);
    assert_eq!(
        link.transport().writes,
        vec![
            frame(HANDSHAKE_REQ),
            frame(OP01),
            frame(RX_OP07_24_0),
            frame(RX_OP07_24_24),
            frame(RX_OP07_24_48),
            frame(RX_OP07_24_72),
            frame(RX_OP07_24_96),
            frame(RX_OP07_6_120),
            frame(OP02)
        ]
    );
    assert!(link.transport().reads.is_empty());
}

#[test]
fn receiver_read_all_sends_captured_mode2_sequence() {
    let desc = descriptor();
    let km = keymap_read_block();
    let read = read_block();
    let t = ScriptedTransport::new()
        .reply(frame(HANDSHAKE_RSP_AWAKE))
        .reply(frame(OP01))
        .reply(reply_with(&frame(RX_OP03_24), &desc[0..24]))
        .reply(reply_with(&frame(RX_OP03_10_24), &desc[24..34]))
        .reply(reply_with(&frame(RX_OP07_24_0), &km[0..24]))
        .reply(reply_with(&frame(RX_OP07_24_24), &km[24..48]))
        .reply(reply_with(&frame(RX_OP07_24_48), &km[48..72]))
        .reply(reply_with(&frame(RX_OP07_24_72), &km[72..96]))
        .reply(reply_with(&frame(RX_OP07_24_96), &km[96..120]))
        .reply(reply_with(&frame(RX_OP07_6_120), &km[120..126]))
        .reply(frame(OP02))
        .reply(frame(HANDSHAKE_RSP_AWAKE))
        .reply(reply_with(&frame(RX_OP05_1), &read[0..1]))
        .reply(reply_with(&frame(RX_OP05_24_0), &read[0..24]))
        .reply(reply_with(&frame(RX_OP05_24_24), &read[24..48]))
        .reply(reply_with(&frame(RX_OP05_24_48), &read[48..72]))
        .reply(reply_with(&frame(RX_OP05_14_72), &read[72..86]));
    let mut link = Link::for_link(t, LinkKind::Receiver);
    let snap = link.read_all().unwrap();

    assert_eq!(snap.descriptor.as_bytes(), &desc);
    assert_eq!(snap.keymap.as_bytes(), &km);
    assert_eq!(snap.settings.as_bytes(), &read);

    let expected_writes = vec![
        frame(HANDSHAKE_REQ),
        frame(OP01),
        frame(RX_OP03_24),
        frame(RX_OP03_10_24),
        frame(RX_OP07_24_0),
        frame(RX_OP07_24_24),
        frame(RX_OP07_24_48),
        frame(RX_OP07_24_72),
        frame(RX_OP07_24_96),
        frame(RX_OP07_6_120),
        frame(OP02),
        frame(HANDSHAKE_REQ),
        frame(RX_OP05_1),
        frame(RX_OP05_24_0),
        frame(RX_OP05_24_24),
        frame(RX_OP05_24_48),
        frame(RX_OP05_14_72),
    ];
    assert_eq!(link.transport().writes, expected_writes);
    assert_eq!(link.transport().timeouts, vec![5000; 17]);
    assert!(link.transport().reads.is_empty(), "all scripted replies consumed");
}

#[test]
fn receiver_write_settings_sends_captured_handshake_groups() {
    let block = SettingsBlock::from_bytes(rx_write_block());
    assert_eq!(block.write_bytes(), rx_write_block());
    let chunks = [
        frame(concat!(
            "04ca020618000000",
            "00010402000100ff000000030200010007079001ff000001"
        )),
        frame(concat!(
            "04e3030618180000",
            "000e0e20030000ff01001f1f400600ff0001002f2f800c00"
        )),
        frame(concat!(
            "0410050618300000",
            "ffff010050500019ff00ff00000303000000000000000303"
        )),
        frame(concat!(
            "047600060e480000",
            "0000000000030a030a0000000000"
        )),
    ];
    let t = ScriptedTransport::new()
        .reply(frame(HANDSHAKE_RSP_AWAKE))
        .reply(frame(OP01))
        .reply(frame(HANDSHAKE_RSP_AWAKE))
        .reply(chunks[0])
        .reply(chunks[1])
        .reply(chunks[2])
        .reply(chunks[3])
        .reply(frame(HANDSHAKE_RSP_AWAKE))
        .reply(frame(OP02));
    let mut link = Link::for_link(t, LinkKind::Receiver);
    link.write_settings(&block).unwrap();

    assert_eq!(
        link.transport().writes,
        vec![
            frame(HANDSHAKE_REQ),
            frame(OP01),
            frame(HANDSHAKE_REQ),
            chunks[0],
            chunks[1],
            chunks[2],
            chunks[3],
            frame(HANDSHAKE_REQ),
            frame(OP02)
        ]
    );
    assert_eq!(link.transport().timeouts, vec![5000; 9]);
    assert!(link.transport().reads.is_empty());
}

#[test]
fn receiver_write_keymap_sends_two_descriptor_preludes_and_six_chunks() {
    let mut km = KeyMapBlock::from_bytes(keymap_read_block());
    km.set_code(3, 0x100100).unwrap();
    assert_eq!(&km.as_bytes()[9..12], &[0x10, 0x01, 0x00]);
    let chunks = [
        frame(concat!(
            "0438020918000000",
            "100100100400100200100100100800130300a03000a03100"
        )),
        frame("0439000918180000"),
        frame("0451000918300000"),
        frame("0469000918480000"),
        frame("0481000918600000"),
        frame("0487000906780000"),
    ];
    let desc = descriptor();
    let t = ScriptedTransport::new()
        .reply(frame(HANDSHAKE_RSP_AWAKE))
        .reply(reply_with(&frame(RX_OP03_24), &desc[0..24]))
        .reply(reply_with(&frame(RX_OP03_10_24), &desc[24..34]))
        .reply(frame(HANDSHAKE_RSP_AWAKE))
        .reply(reply_with(&frame(RX_OP03_24), &desc[0..24]))
        .reply(reply_with(&frame(RX_OP03_10_24), &desc[24..34]))
        .reply(frame(HANDSHAKE_RSP_AWAKE))
        .reply(frame(OP01))
        .reply(frame(HANDSHAKE_RSP_AWAKE))
        .reply(chunks[0])
        .reply(chunks[1])
        .reply(chunks[2])
        .reply(chunks[3])
        .reply(chunks[4])
        .reply(chunks[5])
        .reply(frame(HANDSHAKE_RSP_AWAKE))
        .reply(frame(OP02));
    let mut link = Link::for_link(t, LinkKind::Receiver);
    link.write_keymap(&km).unwrap();

    let expected_writes = vec![
        frame(HANDSHAKE_REQ),
        frame(RX_OP03_24),
        frame(RX_OP03_10_24),
        frame(HANDSHAKE_REQ),
        frame(RX_OP03_24),
        frame(RX_OP03_10_24),
        frame(HANDSHAKE_REQ),
        frame(OP01),
        frame(HANDSHAKE_REQ),
        chunks[0],
        chunks[1],
        chunks[2],
        chunks[3],
        chunks[4],
        chunks[5],
        frame(HANDSHAKE_REQ),
        frame(OP02),
    ];
    assert_eq!(link.transport().writes, expected_writes);
    assert_eq!(link.transport().timeouts, vec![5000; 17]);
    assert!(link.transport().reads.is_empty());

    let mut joined = Vec::new();
    for w in &link.transport().writes[9..15] {
        let req = parse_request(w).unwrap();
        joined.extend_from_slice(req.payload);
    }
    assert_eq!(joined, km.as_bytes().to_vec());
}

#[test]
fn receiver_asleep_handshake_stops_before_any_command() {
    let expected = SessionError::HandshakeRejected { reply: 0x00 };

    let mut link = Link::for_link(
        ScriptedTransport::new().reply(frame(HANDSHAKE_RSP_ASLEEP)),
        LinkKind::Receiver,
    );
    assert_eq!(link.read_descriptor().unwrap_err(), expected);
    assert_eq!(link.transport().writes, vec![frame(HANDSHAKE_REQ)]);
    assert!(link.transport().reads.is_empty());

    let mut link = Link::for_link(
        ScriptedTransport::new().reply(frame(HANDSHAKE_RSP_ASLEEP)),
        LinkKind::Receiver,
    );
    assert_eq!(link.read_settings().unwrap_err(), expected);
    assert_eq!(link.transport().writes, vec![frame(HANDSHAKE_REQ)]);
    assert!(link.transport().reads.is_empty());

    let mut link = Link::for_link(
        ScriptedTransport::new().reply(frame(HANDSHAKE_RSP_ASLEEP)),
        LinkKind::Receiver,
    );
    assert_eq!(link.read_keymap().unwrap_err(), expected);
    assert_eq!(link.transport().writes, vec![frame(HANDSHAKE_REQ)]);
    assert!(link.transport().reads.is_empty());

    let mut link = Link::for_link(
        ScriptedTransport::new().reply(frame(HANDSHAKE_RSP_ASLEEP)),
        LinkKind::Receiver,
    );
    assert_eq!(link.read_all().unwrap_err(), expected);
    assert_eq!(link.transport().writes, vec![frame(HANDSHAKE_REQ)]);
    assert!(link.transport().reads.is_empty());

    let block = SettingsBlock::from_bytes(read_block());
    let mut link = Link::for_link(
        ScriptedTransport::new().reply(frame(HANDSHAKE_RSP_ASLEEP)),
        LinkKind::Receiver,
    );
    assert_eq!(link.write_settings(&block).unwrap_err(), expected);
    assert_eq!(link.transport().writes, vec![frame(HANDSHAKE_REQ)]);
    assert!(link.transport().reads.is_empty());

    let km = KeyMapBlock::from_bytes(keymap_read_block());
    let mut link = Link::for_link(
        ScriptedTransport::new().reply(frame(HANDSHAKE_RSP_ASLEEP)),
        LinkKind::Receiver,
    );
    assert_eq!(link.write_keymap(&km).unwrap_err(), expected);
    assert_eq!(link.transport().writes, vec![frame(HANDSHAKE_REQ)]);
    assert!(link.transport().reads.is_empty());
}

#[test]
fn receiver_failed_write_chunk_aborts_without_later_handshake_or_end() {
    let block = SettingsBlock::from_bytes(rx_write_block());
    let chunks = write_settings_chunks_for(&block.write_bytes(), TransferMode::Receiver);
    let t = ScriptedTransport::new()
        .reply(frame(HANDSHAKE_RSP_AWAKE))
        .reply(frame(OP01))
        .reply(frame(HANDSHAKE_RSP_AWAKE))
        .reply(chunks[0])
        .fail_read(TransportError::Timeout)
        .fail_read(TransportError::Timeout)
        .fail_read(TransportError::Timeout);
    let mut link = Link::for_link(t, LinkKind::Receiver);
    assert_eq!(link.write_settings(&block), Err(SessionError::Timeout));

    let writes = &link.transport().writes;
    assert_eq!(writes.len(), 7, "handshake, begin, handshake, chunk1, three attempts of chunk2");
    assert_eq!(writes[0], frame(HANDSHAKE_REQ));
    assert_eq!(writes[1], frame(OP01));
    assert_eq!(writes[2], frame(HANDSHAKE_REQ));
    assert_eq!(writes[3], chunks[0]);
    for w in &writes[4..] {
        assert_eq!(w, &chunks[1]);
    }
    assert!(!writes.contains(&frame(OP02)), "op02 must not be sent after a failed chunk");
    assert!(!writes.contains(&chunks[2]));
    assert!(!writes.contains(&chunks[3]));
    assert_eq!(writes.iter().filter(|w| **w == frame(HANDSHAKE_REQ)).count(), 2);
    assert!(link.transport().reads.is_empty());
}

#[test]
fn receiver_failed_keymap_chunk_aborts_without_later_handshake_or_end() {
    let mut km = KeyMapBlock::from_bytes(keymap_read_block());
    km.set_code(3, 0x100100).unwrap();
    let chunks = write_keymap_chunks_for(km.as_bytes(), TransferMode::Receiver);
    let desc = descriptor();
    let t = ScriptedTransport::new()
        .reply(frame(HANDSHAKE_RSP_AWAKE))
        .reply(reply_with(&frame(RX_OP03_24), &desc[0..24]))
        .reply(reply_with(&frame(RX_OP03_10_24), &desc[24..34]))
        .reply(frame(HANDSHAKE_RSP_AWAKE))
        .reply(reply_with(&frame(RX_OP03_24), &desc[0..24]))
        .reply(reply_with(&frame(RX_OP03_10_24), &desc[24..34]))
        .reply(frame(HANDSHAKE_RSP_AWAKE))
        .reply(frame(OP01))
        .reply(frame(HANDSHAKE_RSP_AWAKE))
        .reply(chunks[0])
        .fail_read(TransportError::Timeout)
        .fail_read(TransportError::Timeout)
        .fail_read(TransportError::Timeout);
    let mut link = Link::for_link(t, LinkKind::Receiver);
    assert_eq!(link.write_keymap(&km), Err(SessionError::Timeout));

    let writes = &link.transport().writes;
    assert_eq!(writes.len(), 13, "9-step prelude + chunk1 + three attempts of chunk2");
    for (i, chunk) in [RX_OP03_24, RX_OP03_10_24, RX_OP03_24, RX_OP03_10_24].iter().enumerate() {
        let expected_index = [1usize, 2, 4, 5][i];
        assert_eq!(writes[expected_index], frame(chunk));
    }
    assert_eq!(writes[0], frame(HANDSHAKE_REQ));
    assert_eq!(writes[3], frame(HANDSHAKE_REQ));
    assert_eq!(writes[6], frame(HANDSHAKE_REQ));
    assert_eq!(writes[7], frame(OP01));
    assert_eq!(writes[8], frame(HANDSHAKE_REQ));
    assert_eq!(writes[9], chunks[0]);
    for w in &writes[10..] {
        assert_eq!(w, &chunks[1]);
    }
    assert!(!writes.contains(&chunks[2]));
    assert!(!writes.contains(&frame(OP02)), "op02 must not be sent after a failed chunk");
    assert_eq!(writes.iter().filter(|w| **w == frame(HANDSHAKE_REQ)).count(), 4);
    assert!(link.transport().reads.is_empty());
}

#[test]
fn receiver_link_rejects_wired_mode1_shapes_and_wired_link_rejects_opaa() {
    // Wired descriptor read (op03 34@0) is not a receiver shape.
    let mut receiver = Link::for_link(ScriptedTransport::new(), LinkKind::Receiver);
    assert_eq!(
        receiver.transact(&read_descriptor()),
        Err(SessionError::UnsupportedShape { opcode: 0x03, len: 34, offset: 0 })
    );
    assert!(receiver.transport().writes.is_empty());
    assert!(receiver.transport().reads.is_empty());

    // Wired settings chunk (op05 56@0) is not a receiver shape.
    let wired_settings = read_settings_chunks();
    assert_eq!(
        receiver.transact(&wired_settings[1]),
        Err(SessionError::UnsupportedShape { opcode: 0x05, len: 56, offset: 0 })
    );
    assert!(receiver.transport().writes.is_empty());

    // opAA is receiver-only.
    let mut wired = Link::new(ScriptedTransport::new());
    assert_eq!(
        wired.transact(&handshake()),
        Err(SessionError::UnsupportedShape { opcode: 0xAA, len: 0, offset: 0 })
    );
    assert!(wired.transport().writes.is_empty());
    assert!(wired.transport().reads.is_empty());

    // Receiver descriptor chunk (op03 24@0) is not a wired shape.
    let receiver_desc = read_descriptor_for(TransferMode::Receiver);
    assert_eq!(
        wired.transact(&receiver_desc[0]),
        Err(SessionError::UnsupportedShape { opcode: 0x03, len: 24, offset: 0 })
    );
    assert!(wired.transport().writes.is_empty());
}

#[test]
fn retry_while_waking_retries_only_receiver_wake_errors_until_deadline() {
    // Receiver: HandshakeRejected retries, then succeeds; on_retry notified once.
    let mut calls = 0;
    let mut retries = Vec::new();
    let out: Result<u8, SessionError> = retry_while_waking(
        LinkKind::Receiver,
        Instant::now() + Duration::from_secs(5),
        Duration::ZERO,
        |err| retries.push(err.clone()),
        || {
            calls += 1;
            if calls == 1 {
                Err(SessionError::HandshakeRejected { reply: 0x00 })
            } else {
                Ok(7)
            }
        },
    );
    assert_eq!(out, Ok(7));
    assert_eq!(calls, 2);
    assert_eq!(retries, vec![SessionError::HandshakeRejected { reply: 0x00 }]);

    // Receiver: Timeout is also wake-retryable.
    let mut calls = 0;
    let out: Result<u8, SessionError> = retry_while_waking(
        LinkKind::Receiver,
        Instant::now() + Duration::from_secs(5),
        Duration::ZERO,
        |_| {},
        || {
            calls += 1;
            if calls == 1 {
                Err(SessionError::Timeout)
            } else {
                Ok(9)
            }
        },
    );
    assert_eq!(out, Ok(9));
    assert_eq!(calls, 2);

    // Wired: a HandshakeRejected or Timeout error is returned immediately.
    for err in [
        SessionError::HandshakeRejected { reply: 0x00 },
        SessionError::Timeout,
    ] {
        let mut calls = 0;
        let mut retries = 0;
        let scripted = err.clone();
        let out: Result<u8, SessionError> = retry_while_waking(
            LinkKind::Wired,
            Instant::now() + Duration::from_secs(5),
            Duration::ZERO,
            |_| retries += 1,
            || {
                calls += 1;
                Err(scripted.clone())
            },
        );
        assert_eq!(out, Err(err));
        assert_eq!((calls, retries), (1, 0));
    }

    // Receiver: DeviceStatus is not a wake error.
    let mut calls = 0;
    let mut retries = 0;
    let out: Result<u8, SessionError> = retry_while_waking(
        LinkKind::Receiver,
        Instant::now() + Duration::from_secs(5),
        Duration::ZERO,
        |_| retries += 1,
        || {
            calls += 1;
            Err(SessionError::DeviceStatus { status: 0xFF })
        },
    );
    assert_eq!(out, Err(SessionError::DeviceStatus { status: 0xFF }));
    assert_eq!((calls, retries), (1, 0));

    // Receiver: an already-reached deadline returns the error without retrying.
    let mut calls = 0;
    let mut retries = 0;
    let out: Result<u8, SessionError> = retry_while_waking(
        LinkKind::Receiver,
        Instant::now(),
        Duration::from_millis(1),
        |_| retries += 1,
        || {
            calls += 1;
            if calls == 1 {
                Err(SessionError::HandshakeRejected { reply: 0x00 })
            } else {
                Ok(99)
            }
        },
    );
    assert_eq!(out, Err(SessionError::HandshakeRejected { reply: 0x00 }));
    assert_eq!((calls, retries), (1, 0));

    assert!(is_wake_retryable(LinkKind::Receiver, &SessionError::HandshakeRejected { reply: 0 }));
    assert!(is_wake_retryable(LinkKind::Receiver, &SessionError::Timeout));
    assert!(!is_wake_retryable(LinkKind::Receiver, &SessionError::DeviceStatus { status: 1 }));
    assert!(!is_wake_retryable(LinkKind::Wired, &SessionError::HandshakeRejected { reply: 0 }));
    assert!(!is_wake_retryable(LinkKind::Wired, &SessionError::Timeout));
}

// ---- op15 macro upload (PROTOCOL.md 5.5, captures 2026-12-27) ----

const WIRED_MACRO_PAYLOAD: &str = "AA 55 26 00 01 00 5C 00 43 00 3A 00 5C 00 55 00 12 00 04 00 72 00 6D 00 81 01 A6 01 01 01 CB 00 81 02 00 00 01 02";
const M04_MACRO_PAYLOAD: &str = concat!(
    "AA 55 34 00 02 00 7A 04 00 00 00 00 00 00 00 00 14 00 20 00 02 00 7A 04 ",
    "C5 01 8A 04 AD 05 0A 04 04 00 00 00 7D 00 8A 05 07 04 0A 05 8C 00 8A 06 ",
    "00 00 0A 06"
);

#[test]
fn wired_upload_macros_sends_captured_single_packet_sequence() {
    let payload = hex(WIRED_MACRO_PAYLOAD);
    let chunks = write_macro_chunks_for(&payload, TransferMode::Wired).unwrap();
    let expected_frame = frame(concat!(
        "04 5C 06 15 26 00 00 00 ",
        "AA 55 26 00 01 00 5C 00 43 00 3A 00 5C 00 55 00 12 00 04 00 72 00 6D 00 81 01 A6 01 01 01 CB 00 81 02 00 00 01 02"
    ));
    assert_eq!(chunks[0], expected_frame);
    let t = ScriptedTransport::new()
        .reply(frame(OP03_RSP))
        .reply(frame(OP01))
        .reply(expected_frame)
        .reply(frame(OP02));
    let mut link = Link::new(t);
    link.upload_macros(&payload).unwrap();
    assert_eq!(
        link.transport().writes,
        vec![frame(OP03_REQ), frame(OP01), expected_frame, frame(OP02)]
    );
    assert_eq!(link.transport().timeouts, vec![1000; 4]);
    assert!(link.transport().reads.is_empty());
}

#[test]
fn receiver_upload_macros_sends_captured_24_byte_chunk_sequence() {
    let payload = hex(M04_MACRO_PAYLOAD);
    assert_eq!(payload.len(), 52);
    let chunks = write_macro_chunks_for(&payload, TransferMode::Receiver).unwrap();
    assert_eq!(chunks.len(), 3);
    // Captured headers for m04 frames 16343/16349; the final chunk zero-pads
    // (capture had stale padding, checksum 0x035F there).
    assert_eq!(&chunks[0][..8], &[0x04, 0x94, 0x02, 0x15, 0x18, 0x00, 0x00, 0x00]);
    assert_eq!(&chunks[1][..8], &[0x04, 0x9F, 0x04, 0x15, 0x18, 0x18, 0x00, 0x00]);
    assert_eq!(&chunks[2][..8], &[0x04, 0x59, 0x00, 0x15, 0x04, 0x30, 0x00, 0x00]);
    let desc = descriptor();
    let t = ScriptedTransport::new()
        .reply(frame(HANDSHAKE_RSP_AWAKE))
        .reply(reply_with(&frame(RX_OP03_24), &desc[0..24]))
        .reply(reply_with(&frame(RX_OP03_10_24), &desc[24..34]))
        .reply(frame(HANDSHAKE_RSP_AWAKE))
        .reply(frame(OP01))
        .reply(frame(HANDSHAKE_RSP_AWAKE))
        .reply(chunks[0])
        .reply(chunks[1])
        .reply(chunks[2])
        .reply(frame(HANDSHAKE_RSP_AWAKE))
        .reply(frame(OP02));
    let mut link = Link::for_link(t, LinkKind::Receiver);
    link.upload_macros(&payload).unwrap();
    let expected = vec![
        frame(HANDSHAKE_REQ),
        frame(RX_OP03_24),
        frame(RX_OP03_10_24),
        frame(HANDSHAKE_REQ),
        frame(OP01),
        frame(HANDSHAKE_REQ),
        chunks[0],
        chunks[1],
        chunks[2],
        frame(HANDSHAKE_REQ),
        frame(OP02),
    ];
    assert_eq!(link.transport().writes, expected);
    assert_eq!(link.transport().timeouts, vec![5000; 11]);
    assert!(link.transport().reads.is_empty());
}

#[test]
fn upload_macros_limits_are_refused_before_any_io() {
    let mut wired = Link::new(ScriptedTransport::new());
    assert_eq!(
        wired.upload_macros(&[0u8; 57]),
        Err(SessionError::Macro(MacroChunkError::WiredTooLong { len: 57, max: 56 }))
    );
    assert!(wired.transport().writes.is_empty());
    assert!(wired.transport().reads.is_empty());

    let mut receiver = Link::for_link(ScriptedTransport::new(), LinkKind::Receiver);
    assert_eq!(receiver.upload_macros(&[]), Err(SessionError::Macro(MacroChunkError::Empty)));
    assert!(receiver.transport().writes.is_empty());
    assert_eq!(wired.upload_macros(&[]), Err(SessionError::Macro(MacroChunkError::Empty)));
    assert!(wired.transport().writes.is_empty());
}

#[test]
fn receiver_failed_macro_chunk_aborts_without_later_handshake_or_end() {
    let payload = hex(M04_MACRO_PAYLOAD);
    let chunks = write_macro_chunks_for(&payload, TransferMode::Receiver).unwrap();
    let desc = descriptor();
    let t = ScriptedTransport::new()
        .reply(frame(HANDSHAKE_RSP_AWAKE))
        .reply(reply_with(&frame(RX_OP03_24), &desc[0..24]))
        .reply(reply_with(&frame(RX_OP03_10_24), &desc[24..34]))
        .reply(frame(HANDSHAKE_RSP_AWAKE))
        .reply(frame(OP01))
        .reply(frame(HANDSHAKE_RSP_AWAKE))
        .reply(chunks[0])
        .fail_read(TransportError::Timeout)
        .fail_read(TransportError::Timeout)
        .fail_read(TransportError::Timeout);
    let mut link = Link::for_link(t, LinkKind::Receiver);
    assert_eq!(link.upload_macros(&payload), Err(SessionError::Timeout));
    let writes = &link.transport().writes;
    assert_eq!(writes.len(), 10, "6 prelude writes + chunk1 + three attempts of chunk2");
    assert_eq!(writes[6], chunks[0]);
    for w in &writes[7..] {
        assert_eq!(w, &chunks[1]);
    }
    assert!(!writes.contains(&chunks[2]));
    assert!(!writes.contains(&frame(OP02)), "op02 must not be sent after a failed chunk");
    assert_eq!(writes.iter().filter(|w| **w == frame(HANDSHAKE_REQ)).count(), 3);
    assert!(link.transport().reads.is_empty());
}

#[test]
fn receiver_asleep_handshake_stops_upload_before_op03() {
    let payload = hex(M04_MACRO_PAYLOAD);
    let mut link = Link::for_link(
        ScriptedTransport::new().reply(frame(HANDSHAKE_RSP_ASLEEP)),
        LinkKind::Receiver,
    );
    assert_eq!(link.upload_macros(&payload), Err(SessionError::HandshakeRejected { reply: 0x00 }));
    assert_eq!(link.transport().writes, vec![frame(HANDSHAKE_REQ)]);
    assert!(link.transport().reads.is_empty());
}
