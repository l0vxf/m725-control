//! Operation/chunk builders must reproduce the captured wire shapes exactly
//! (PROTOCOL.md section 3 and Appendix A). Only confirmed opcodes exist.

use m725_protocol::*;

fn hex(s: &str) -> Vec<u8> {
    let s: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    assert!(s.len() % 2 == 0);
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

fn frame(s: &str) -> [u8; 64] {
    let v = hex(s);
    assert!(v.len() <= 64);
    let mut out = [0u8; 64];
    out[..v.len()].copy_from_slice(&v);
    out
}

fn fixed<const N: usize>(s: &str) -> [u8; N] {
    hex(s).try_into().unwrap_or_else(|v: Vec<u8>| panic!("expected {N} bytes, got {}", v.len()))
}

const OP01: &str = "04010001000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000";
const OP02: &str = "04020002000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000";
const POLL: &str = "041C001A020000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000";
const HANDSHAKE: &str = "04AA00AA000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000";
const OP03: &str = "04250003220000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000";
const OP05_1: &str = "04060005010000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000";
const OP05_56: &str = "043D0005380000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000";
const OP05_30: &str = "045B00051E3800000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000";
const OP07_1: &str = "043F0007380000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000";
const OP07_2: &str = "04770007383800000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000";
const OP07_3: &str = "048500070E7000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000";
const OP06_1: &str = "044F09063800000000010402000100FF000000030200010007079001FF000001000F0F20030000FF01001F1F400600FF0001002F2F800C00FFFF01004F4F0019";
const OP09_1: &str = "045D020938000000100100100400100200130300100800130300A03000A031000000000000000000000000000000000000000000000000000000000000000000";
const OP09_2: &str = "04790009383800000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000";
const OP09_3: &str = "048700090E7000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000";

const WRITE_BLOCK: &str = "00010402000100FF000000030200010007079001FF000001000F0F20030000FF01001F1F400600FF0001002F2F800C00FFFF01004F4F0019FF00FF000003030000000000000003030000000000030A030A0100000000";

#[test]
fn begin_end_poll_match_captured_requests() {
    assert_eq!(begin(), frame(OP01));
    assert_eq!(end(), frame(OP02));
    assert_eq!(poll(), frame(POLL));
    assert_eq!(poll()[3], OP_POLL);
    assert_eq!(poll()[4], 2);
    assert_eq!(&poll()[8..10], &[0x00, 0x00]);
}

#[test]
fn handshake_matches_captured_receiver_requests() {
    // battery_A_high_2g frames 1, 5, 9, 49, 73, ... (PID 0x226F):
    // OUT 04 aa 00 aa 00 00 00 00 + 56 zero bytes.
    assert_eq!(handshake(), frame(HANDSHAKE));
    let hs = handshake();
    let req = parse_request(&hs).unwrap();
    assert_eq!((req.opcode, req.len, req.offset), (OP_HANDSHAKE, 0, 0));
    // Checksum 0x00AA is opcode 0xAA + len 0 + offset 0.
    assert_eq!(&hs[1..3], &[0xAA, 0x00]);
}

#[test]
fn read_descriptor_matches_captured_request() {
    assert_eq!(read_descriptor(), frame(OP03));
}

#[test]
fn read_settings_chunks_match_captured_requests() {
    let chunks = read_settings_chunks();
    assert_eq!(chunks[0], frame(OP05_1));
    assert_eq!(chunks[1], frame(OP05_56));
    assert_eq!(chunks[2], frame(OP05_30));
    for (i, c) in chunks.iter().enumerate() {
        let req = parse_request(c).unwrap_or_else(|e| panic!("chunk {i}: {e:?}"));
        assert_eq!(req.opcode, OP_READ_SETTINGS);
    }
    assert_eq!((chunks[0][4], chunks[0][5], chunks[0][6]), (1, 0, 0));
    assert_eq!((chunks[1][4], chunks[1][5], chunks[1][6]), (56, 0, 0));
    assert_eq!((chunks[2][4], chunks[2][5], chunks[2][6]), (30, 56, 0));
}

#[test]
fn write_settings_chunks_preserve_block_bytes_and_zero_fill_padding() {
    let block = fixed::<86>(WRITE_BLOCK);
    let chunks = write_settings_chunks(&block);
    assert_eq!(chunks[0], frame(OP06_1));

    let c2 = chunks[1];
    // Header and payload as captured, but padding 38..63 is zero-filled, so
    // the checksum is recomputed over the whole zero-padded report.
    assert_eq!(&c2[..8], &[0x04, 0x81, 0x02, 0x06, 0x1E, 0x38, 0x00, 0x00]);
    assert_eq!(&c2[8..38], &block[56..86]);
    assert!(c2[38..].iter().all(|&b| b == 0));
    let req = parse_request(&c2).unwrap();
    assert_eq!(req.opcode, OP_WRITE_SETTINGS);
    assert_eq!(req.offset, 56);
    assert_eq!(req.len, 30);
    assert_eq!(req.payload, &block[56..86]);
}

#[test]
fn write_settings_full_block_layout_is_first_56_then_last_30() {
    let mut block = [0u8; 86];
    for (i, b) in block.iter_mut().enumerate() {
        *b = i as u8;
    }
    let chunks = write_settings_chunks(&block);
    let r1 = parse_request(&chunks[0]).unwrap();
    let r2 = parse_request(&chunks[1]).unwrap();
    assert_eq!((r1.opcode, r1.offset, r1.len), (OP_WRITE_SETTINGS, 0, 56));
    assert_eq!((r2.opcode, r2.offset, r2.len), (OP_WRITE_SETTINGS, 56, 30));
    assert_eq!(r1.payload, &block[..56]);
    assert_eq!(r2.payload, &block[56..]);
    let mut joined = Vec::new();
    joined.extend_from_slice(r1.payload);
    joined.extend_from_slice(r2.payload);
    assert_eq!(joined, block);
}

#[test]
fn read_keymap_chunks_match_captured_requests() {
    let chunks = read_keymap_chunks();
    assert_eq!(chunks[0], frame(OP07_1));
    assert_eq!(chunks[1], frame(OP07_2));
    assert_eq!(chunks[2], frame(OP07_3));
    for c in &chunks {
        assert_eq!(parse_request(c).unwrap().opcode, OP_READ_KEYMAP);
    }
}

#[test]
fn write_keymap_chunks_match_captured_requests_for_remapped_block() {
    // Captured write: launch keymap with record 3 replaced by DPI Cycle.
    let mut v = hex("100100100400100200130300100800130300A03000A03100");
    v.resize(126, 0);
    let block: [u8; 126] = v.try_into().unwrap();
    let chunks = write_keymap_chunks(&block);
    assert_eq!(chunks[0], frame(OP09_1));
    assert_eq!(chunks[1], frame(OP09_2));
    assert_eq!(chunks[2], frame(OP09_3));
}

#[test]
fn write_keymap_chunks_preserve_all_126_bytes_and_zero_fill() {
    let mut block = [0u8; 126];
    for (i, b) in block.iter_mut().enumerate() {
        *b = (i as u8).wrapping_mul(3).wrapping_add(1);
    }
    let chunks = write_keymap_chunks(&block);
    let reqs: Vec<Request<'_>> = chunks.iter().map(|c| parse_request(c).unwrap()).collect();
    assert_eq!((reqs[0].offset, reqs[0].len), (0, 56));
    assert_eq!((reqs[1].offset, reqs[1].len), (56, 56));
    assert_eq!((reqs[2].offset, reqs[2].len), (112, 14));
    for r in &reqs {
        assert_eq!(r.opcode, OP_WRITE_KEYMAP);
    }
    let mut joined = Vec::new();
    for r in &reqs {
        joined.extend_from_slice(r.payload);
    }
    assert_eq!(joined, block);
    for c in &chunks {
        assert!(c[8 + (c[4] as usize)..].iter().all(|&b| b == 0));
        assert_eq!(checksum(c), u16::from_le_bytes([c[1], c[2]]));
    }
}

#[test]
fn receiver_read_builders_match_captured_headers_and_order() {
    let header = |c: &[u8; 64]| c[..8].to_vec();

    let desc = read_descriptor_for(TransferMode::Receiver);
    assert_eq!(desc.len(), 2);
    assert_eq!(header(&desc[0]), [0x04, 0x1b, 0x00, 0x03, 0x18, 0x00, 0x00, 0x00]);
    assert_eq!(header(&desc[1]), [0x04, 0x25, 0x00, 0x03, 0x0a, 0x18, 0x00, 0x00]);

    let settings = read_settings_chunks_for(TransferMode::Receiver);
    assert_eq!(settings.len(), 5);
    for (chunk, expected) in settings.iter().zip([
        [0x04, 0x06, 0x00, 0x05, 0x01, 0x00, 0x00, 0x00],
        [0x04, 0x1d, 0x00, 0x05, 0x18, 0x00, 0x00, 0x00],
        [0x04, 0x35, 0x00, 0x05, 0x18, 0x18, 0x00, 0x00],
        [0x04, 0x4d, 0x00, 0x05, 0x18, 0x30, 0x00, 0x00],
        [0x04, 0x5b, 0x00, 0x05, 0x0e, 0x48, 0x00, 0x00],
    ]) {
        assert_eq!(header(chunk), expected);
    }

    let keymap = read_keymap_chunks_for(TransferMode::Receiver);
    assert_eq!(keymap.len(), 6);
    for (chunk, expected) in keymap.iter().zip([
        [0x04, 0x1f, 0x00, 0x07, 0x18, 0x00, 0x00, 0x00],
        [0x04, 0x37, 0x00, 0x07, 0x18, 0x18, 0x00, 0x00],
        [0x04, 0x4f, 0x00, 0x07, 0x18, 0x30, 0x00, 0x00],
        [0x04, 0x67, 0x00, 0x07, 0x18, 0x48, 0x00, 0x00],
        [0x04, 0x7f, 0x00, 0x07, 0x18, 0x60, 0x00, 0x00],
        [0x04, 0x85, 0x00, 0x07, 0x06, 0x78, 0x00, 0x00],
    ]) {
        assert_eq!(header(chunk), expected);
    }

    for chunk in desc.iter().chain(&settings).chain(&keymap) {
        let req = parse_request(chunk).unwrap();
        assert_eq!(req.payload.iter().all(|&b| b == 0), true);
        assert!(chunk[8 + req.len as usize..].iter().all(|&b| b == 0));
        assert_eq!(checksum(chunk), u16::from_le_bytes([chunk[1], chunk[2]]));
    }
}

#[test]
fn receiver_write_settings_chunks_match_captured_first_write_with_zero_padding() {
    // First captured receiver settings write (`receiver_write_2g` frames
    // 6763-6797): block byte 11 = 03 (1000 Hz). The rest of the block differs
    // from WRITE_BLOCK in the DPI/colour bytes, so use the exact captured
    // chunks.
    const CAPTURED_BLOCK: &str = concat!(
        "00010402000100ff000000030200010007079001ff000001",
        "000e0e20030000ff01001f1f400600ff0001002f2f800c00",
        "ffff010050500019ff00ff00000303000000000000000303",
        "0000000000030a030a0000000000",
    );
    let block = fixed::<86>(CAPTURED_BLOCK);
    assert_eq!(block[11], 0x03);
    let chunks = write_settings_chunks_for(&block, TransferMode::Receiver);
    assert_eq!(chunks.len(), 4);
    let expected_headers: [[u8; 8]; 4] = [
        [0x04, 0xca, 0x02, 0x06, 0x18, 0x00, 0x00, 0x00],
        [0x04, 0xe3, 0x03, 0x06, 0x18, 0x18, 0x00, 0x00],
        [0x04, 0x10, 0x05, 0x06, 0x18, 0x30, 0x00, 0x00],
        // Captured with stale padding was 04 7f 00 ...; zero-padded checksum 0x0076.
        [0x04, 0x76, 0x00, 0x06, 0x0e, 0x48, 0x00, 0x00],
    ];
    let expected_shapes = [(24u8, 0u16), (24, 24), (24, 48), (14, 72)];
    let mut joined = Vec::new();
    for (i, chunk) in chunks.iter().enumerate() {
        assert_eq!(&chunk[..8], &expected_headers[i], "chunk {i} header");
        let req = parse_request(chunk).unwrap();
        assert_eq!((req.len, req.offset), expected_shapes[i]);
        assert_eq!(req.opcode, OP_WRITE_SETTINGS);
        assert!(chunk[8 + req.len as usize..].iter().all(|&b| b == 0));
        assert_eq!(checksum(chunk), u16::from_le_bytes([chunk[1], chunk[2]]));
        joined.extend_from_slice(req.payload);
    }
    assert_eq!(joined, block);

    // Second captured write restores byte 11 = 02; only chunk 0 changes.
    let mut restored = block;
    restored[11] = 0x02;
    let restored_chunks = write_settings_chunks_for(&restored, TransferMode::Receiver);
    assert_eq!(&restored_chunks[0][..8], &[0x04, 0xc9, 0x02, 0x06, 0x18, 0x00, 0x00, 0x00]);
    for i in 1..4 {
        assert_eq!(restored_chunks[i], chunks[i]);
    }
}

#[test]
fn receiver_write_keymap_chunks_match_captured_writes() {
    let with_record3 = |record: &str| -> [u8; 126] {
        let prefix = format!("100100100400100200{record}100800130300a03000a03100");
        let mut v = hex(&prefix);
        assert_eq!(v.len(), 24);
        v.resize(126, 0);
        v.try_into().unwrap()
    };

    let write1 = with_record3("100100");
    let chunks = write_keymap_chunks_for(&write1, TransferMode::Receiver);
    assert_eq!(chunks.len(), 6);
    let expected_headers: [[u8; 8]; 6] = [
        [0x04, 0x38, 0x02, 0x09, 0x18, 0x00, 0x00, 0x00],
        [0x04, 0x39, 0x00, 0x09, 0x18, 0x18, 0x00, 0x00],
        [0x04, 0x51, 0x00, 0x09, 0x18, 0x30, 0x00, 0x00],
        [0x04, 0x69, 0x00, 0x09, 0x18, 0x48, 0x00, 0x00],
        [0x04, 0x81, 0x00, 0x09, 0x18, 0x60, 0x00, 0x00],
        [0x04, 0x87, 0x00, 0x09, 0x06, 0x78, 0x00, 0x00],
    ];
    let expected_shapes = [(24u8, 0u16), (24, 24), (24, 48), (24, 72), (24, 96), (6, 120)];
    let mut joined = Vec::new();
    for (i, chunk) in chunks.iter().enumerate() {
        assert_eq!(&chunk[..8], &expected_headers[i], "chunk {i} header");
        let req = parse_request(chunk).unwrap();
        assert_eq!((req.len, req.offset), expected_shapes[i]);
        assert_eq!(req.opcode, OP_WRITE_KEYMAP);
        assert!(chunk[8 + req.len as usize..].iter().all(|&b| b == 0));
        assert_eq!(checksum(chunk), u16::from_le_bytes([chunk[1], chunk[2]]));
        joined.extend_from_slice(req.payload);
    }
    assert_eq!(joined, write1);
    assert_eq!(
        &joined[..24],
        &hex("100100100400100200100100100800130300a03000a03100")[..]
    );
    assert!(joined[24..].iter().all(|&b| b == 0));

    // Second captured write restores Forward (10 10 00) in record 3.
    let write2 = with_record3("101000");
    let chunks2 = write_keymap_chunks_for(&write2, TransferMode::Receiver);
    assert_eq!(&chunks2[0][..8], &[0x04, 0x47, 0x02, 0x09, 0x18, 0x00, 0x00, 0x00]);
    assert_eq!(&chunks2[0][8..32], &hex("100100100400100200101000100800130300a03000a03100")[..]);
    for i in 1..6 {
        assert_eq!(chunks2[i], chunks[i]);
    }
}

#[test]
fn is_captured_shape_is_per_mode() {
    let wired_captured = [
        (OP_BEGIN, 0u8, 0u16),
        (OP_END, 0, 0),
        (OP_POLL, 2, 0),
        (OP_READ_DESCRIPTOR, 34, 0),
        (OP_READ_SETTINGS, 1, 0),
        (OP_READ_SETTINGS, 56, 0),
        (OP_READ_SETTINGS, 30, 56),
        (OP_WRITE_SETTINGS, 56, 0),
        (OP_WRITE_SETTINGS, 30, 56),
        (OP_READ_KEYMAP, 56, 0),
        (OP_READ_KEYMAP, 56, 56),
        (OP_READ_KEYMAP, 14, 112),
        (OP_WRITE_KEYMAP, 56, 0),
        (OP_WRITE_KEYMAP, 56, 56),
        (OP_WRITE_KEYMAP, 14, 112),
    ];
    for shape in wired_captured {
        assert!(
            is_captured_shape(TransferMode::Wired, shape.0, shape.1, shape.2),
            "wired should accept {shape:?}"
        );
    }

    let receiver_captured = [
        (OP_BEGIN, 0u8, 0u16),
        (OP_END, 0, 0),
        (OP_POLL, 2, 0),
        (OP_HANDSHAKE, 0, 0),
        (OP_READ_DESCRIPTOR, 24, 0),
        (OP_READ_DESCRIPTOR, 10, 24),
        (OP_READ_SETTINGS, 1, 0),
        (OP_READ_SETTINGS, 24, 0),
        (OP_READ_SETTINGS, 24, 24),
        (OP_READ_SETTINGS, 24, 48),
        (OP_READ_SETTINGS, 14, 72),
        (OP_WRITE_SETTINGS, 24, 0),
        (OP_WRITE_SETTINGS, 24, 24),
        (OP_WRITE_SETTINGS, 24, 48),
        (OP_WRITE_SETTINGS, 14, 72),
        (OP_READ_KEYMAP, 24, 0),
        (OP_READ_KEYMAP, 24, 24),
        (OP_READ_KEYMAP, 24, 48),
        (OP_READ_KEYMAP, 24, 72),
        (OP_READ_KEYMAP, 24, 96),
        (OP_READ_KEYMAP, 6, 120),
        (OP_WRITE_KEYMAP, 24, 0),
        (OP_WRITE_KEYMAP, 24, 24),
        (OP_WRITE_KEYMAP, 24, 48),
        (OP_WRITE_KEYMAP, 24, 72),
        (OP_WRITE_KEYMAP, 24, 96),
        (OP_WRITE_KEYMAP, 6, 120),
    ];
    for shape in receiver_captured {
        assert!(
            is_captured_shape(TransferMode::Receiver, shape.0, shape.1, shape.2),
            "receiver should accept {shape:?}"
        );
    }

    // Shapes shared by both links are valid in both modes; every other shape
    // is mode-specific and must be rejected on the other link.
    let common = |shape: (u8, u8, u16)| {
        matches!(
            shape,
            (OP_BEGIN, 0, 0) | (OP_END, 0, 0) | (OP_POLL, 2, 0) | (OP_READ_SETTINGS, 1, 0)
        )
    };
    for shape in receiver_captured {
        if common(shape) {
            assert!(
                is_captured_shape(TransferMode::Wired, shape.0, shape.1, shape.2),
                "wired should accept shared {shape:?}"
            );
        } else {
            assert!(
                !is_captured_shape(TransferMode::Wired, shape.0, shape.1, shape.2),
                "wired must reject receiver-only {shape:?}"
            );
        }
    }
    for shape in wired_captured {
        if common(shape) {
            assert!(
                is_captured_shape(TransferMode::Receiver, shape.0, shape.1, shape.2),
                "receiver should accept shared {shape:?}"
            );
        } else {
            assert!(
                !is_captured_shape(TransferMode::Receiver, shape.0, shape.1, shape.2),
                "receiver must reject wired-only {shape:?}"
            );
        }
    }

    let unseen = [
        (0x04u8, 34u8, 0u16),
        (0x05, 34, 0),
        (0x05, 56, 56),
        (0x05, 0, 0),
        (0x06, 56, 56),
        (0x06, 86, 0),
        (0x07, 1, 0),
        (0x07, 34, 0),
        (0x09, 14, 0),
        (0x09, 56, 112),
        (0x03, 56, 0),
        (OP_POLL, 0, 0),
        (OP_POLL, 2, 56),
        (OP_BEGIN, 1, 0),
        (OP_END, 0, 56),
        (0x0A, 56, 0),
        (0x0B, 56, 0),
        (0x12, 1, 0),
        (0x15, 0, 0),
        (0x15, 24, 1),
        (0x15, 24, 12),
        (0x17, 1, 0),
        (0x1B, 2, 0),
        (0x1C, 2, 0),
        (0xAA, 1, 0),
        (OP_HANDSHAKE, 0, 1),
        (OP_HANDSHAKE, 2, 0),
    ];
    for mode in [TransferMode::Wired, TransferMode::Receiver] {
        for shape in unseen {
            assert!(
                !is_captured_shape(mode, shape.0, shape.1, shape.2),
                "{mode:?} should reject {shape:?}"
            );
        }
    }
}

#[test]
fn op15_shapes_follow_captured_macro_chunking() {
    // Wired: one packet at offset 0, 1..=56 bytes (28_btn_macro sent 38 B).
    for len in 1u8..=56 {
        assert!(is_captured_shape(TransferMode::Wired, OP_WRITE_MACROS, len, 0));
    }
    assert!(!is_captured_shape(TransferMode::Wired, OP_WRITE_MACROS, 0, 0));
    assert!(!is_captured_shape(TransferMode::Wired, OP_WRITE_MACROS, 57, 0));
    for offset in [1u16, 24, 38, 56] {
        assert!(!is_captured_shape(TransferMode::Wired, OP_WRITE_MACROS, 24, offset));
    }
    // Receiver: 1..=24 bytes at 24-byte-aligned offsets (m04: 24@0, 24@24,
    // 4@48; m02: 24@0, 6@24).
    for offset in [0u16, 24, 48, 72, 65520] {
        for len in 1u8..=24 {
            assert!(is_captured_shape(TransferMode::Receiver, OP_WRITE_MACROS, len, offset), "{len}@{offset}");
        }
        assert!(!is_captured_shape(TransferMode::Receiver, OP_WRITE_MACROS, 0, offset));
    }
    for offset in [1u16, 2, 12, 23, 25, 36, 47, 49] {
        assert!(!is_captured_shape(TransferMode::Receiver, OP_WRITE_MACROS, 10, offset), "@{offset}");
    }
    assert!(!is_captured_shape(TransferMode::Receiver, OP_WRITE_MACROS, 25, 0));

    // Every other unobserved opcode stays rejected; only the captured len-0
    // handshake is allowed, and only in receiver mode.
    for opcode in [0x17u8, 0x1B, 0x1C, 0xAA] {
        for len in [0u8, 2, 38, 56] {
            for offset in [0u16, 56] {
                if opcode == OP_HANDSHAKE && len == 0 && offset == 0 {
                    assert!(is_captured_shape(TransferMode::Receiver, opcode, len, offset));
                    continue;
                }
                assert!(!is_captured_shape(TransferMode::Receiver, opcode, len, offset), "op {opcode:#04x} {len}@{offset}");
                assert!(!is_captured_shape(TransferMode::Wired, opcode, len, offset), "op {opcode:#04x} {len}@{offset}");
            }
        }
    }
    for len in [1u8, 2, 38, 56] {
        for offset in [0u16, 1, 56] {
            assert!(
                !is_captured_shape(TransferMode::Receiver, OP_HANDSHAKE, len, offset),
                "opAA {len}@{offset} must stay rejected"
            );
        }
    }
    assert!(!is_captured_shape(TransferMode::Wired, OP_HANDSHAKE, 0, 0));

    // Settings writes still use only OP_WRITE_SETTINGS.
    let settings = fixed::<86>(WRITE_BLOCK);
    let setting_chunks = write_settings_chunks(&settings);
    assert_eq!(setting_chunks.len(), 2);
    for chunk in &setting_chunks {
        let req = parse_request(chunk).unwrap();
        assert_eq!(req.opcode, OP_WRITE_SETTINGS);
        assert_ne!(req.opcode, 0x15);
    }

    // A key-map block carrying a macro reference (70 00 00) is only preserved
    // bytes inside op09 key-map writes; it is not a typed KeyAction.
    let mut keymap = KeyMapBlock::from_bytes([0u8; KEYMAP_LEN]);
    keymap.set_code(3, 0x700000).unwrap();
    let block = *keymap.as_bytes();
    let keymap_chunks = write_keymap_chunks(&block);
    assert_eq!(keymap_chunks.len(), 3);
    let mut joined = Vec::new();
    for chunk in &keymap_chunks {
        let req = parse_request(chunk).unwrap();
        assert_eq!(req.opcode, OP_WRITE_KEYMAP);
        assert_ne!(req.opcode, 0x15);
        joined.extend_from_slice(req.payload);
    }
    assert_eq!(joined, block);
    assert_eq!(&joined[9..12], &[0x70, 0x00, 0x00]);
    assert_eq!(KeyMapBlock::from_bytes(block).code(3), Ok(0x700000));
    assert_eq!(decode_key_action(0x700000), None);
}

#[test]
fn write_macro_chunks_match_captured_wired_and_receiver_packets() {
    // Wired 38-byte raw captured payload from 28_btn_macro (includes the
    // original app's uninitialized scratch bytes).
    let wired_payload = hex(
        "AA 55 26 00 01 00 5C 00 43 00 3A 00 5C 00 55 00 12 00 04 00 72 00 6D 00 81 01 A6 01 01 01 CB 00 81 02 00 00 01 02",
    );
    assert_eq!(wired_payload.len(), 38);
    let wired = write_macro_chunks_for(&wired_payload, TransferMode::Wired).unwrap();
    assert_eq!(wired.len(), 1);
    assert_eq!(
        wired[0],
        frame("04 5C 06 15 26 00 00 00 AA 55 26 00 01 00 5C 00 43 00 3A 00 5C 00 55 00 12 00 04 00 72 00 6D 00 81 01 A6 01 01 01 CB 00 81 02 00 00 01 02")
    );

    // Receiver 52-byte m04 payload (two macros, 6 events), 24-byte chunks.
    let rx_payload = hex(concat!(
        "AA 55 34 00 02 00 7A 04 00 00 00 00 00 00 00 00 14 00 20 00 02 00 7A 04 ",
        "C5 01 8A 04 AD 05 0A 04 04 00 00 00 7D 00 8A 05 07 04 0A 05 8C 00 8A 06 ",
        "00 00 0A 06"
    ));
    assert_eq!(rx_payload.len(), 52);
    let chunks = write_macro_chunks_for(&rx_payload, TransferMode::Receiver).unwrap();
    assert_eq!(chunks.len(), 3);
    assert_eq!((chunks[0][3], chunks[0][4], chunks[0][5], chunks[0][6]), (0x15, 24, 0, 0));
    assert_eq!((chunks[1][3], chunks[1][4], chunks[1][5], chunks[1][6]), (0x15, 24, 24, 0));
    assert_eq!((chunks[2][3], chunks[2][4], chunks[2][5], chunks[2][6]), (0x15, 4, 48, 0));
    // Headers/checksums from m04 frames 16343, 16349, 16353. The captured final
    // chunk had stale padding after its 4 payload bytes (checksum 0x035F over
    // that garbage); our builder zero-pads (PROTOCOL.md 5.5 / section 2.3).
    assert_eq!(&chunks[0][..8], &[0x04, 0x94, 0x02, 0x15, 0x18, 0x00, 0x00, 0x00]);
    assert_eq!(&chunks[1][..8], &[0x04, 0x9F, 0x04, 0x15, 0x18, 0x18, 0x00, 0x00]);
    assert_eq!(&chunks[2][..8], &[0x04, 0x59, 0x00, 0x15, 0x04, 0x30, 0x00, 0x00]);
    assert_eq!(checksum(&chunks[2]), 0x0059);
    let mut assembled = Vec::new();
    for chunk in &chunks {
        let req = parse_request(chunk).unwrap();
        assert_eq!(req.opcode, OP_WRITE_MACROS);
        assembled.extend_from_slice(req.payload);
    }
    assert_eq!(assembled, rx_payload);
    for chunk in &chunks {
        assert_eq!(chunk[8 + chunk[4] as usize..], [0u8; 64][8 + chunk[4] as usize..]);
    }

    // Limits: 30 B (m02/m08) is 24@0 + 6@24; wired > 56 B refused; empty refused.
    let thirty = vec![0u8; 30];
    let c30 = write_macro_chunks_for(&thirty, TransferMode::Receiver).unwrap();
    assert_eq!(c30.len(), 2);
    assert_eq!((c30[0][4], c30[0][5]), (24, 0));
    assert_eq!((c30[1][4], c30[1][5]), (6, 24));
    assert_eq!(write_macro_chunks_for(&[0u8; 57], TransferMode::Wired), Err(MacroChunkError::WiredTooLong { len: 57, max: 56 }));
    assert_eq!(write_macro_chunks_for(&[0u8; 56], TransferMode::Wired).unwrap().len(), 1);
    assert_eq!(write_macro_chunks_for(&[], TransferMode::Receiver), Err(MacroChunkError::Empty));
}
