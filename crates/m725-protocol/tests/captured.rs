//! End-to-end captured wire vectors from PROTOCOL.md Appendix A, embedded
//! byte for byte from `captures/*.config.txt`.
//!
//! These tests tie the individual pieces together: captured requests parse,
//! captured replies validate against their requests, the chunked reads
//! assemble into whole blocks, and read-modify-write of those blocks reproduces
//! the packets the original app actually sent.

use m725_protocol::*;

fn hex(s: &str) -> Vec<u8> {
    let s: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    assert!(s.len() % 2 == 0, "odd hex length");
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

/// Parse a captured 64-byte report. Trailing zero bytes may be omitted because
/// every captured frame has zero padding after its last non-zero byte.
fn frame(prefix_hex: &str) -> [u8; 64] {
    let v = hex(prefix_hex);
    assert!(v.len() <= 64, "report longer than 64 bytes");
    let mut out = [0u8; 64];
    out[..v.len()].copy_from_slice(&v);
    out
}

// --- A.4 `op03` reply (01_app_launch frame 14399) -------------------------
const A4_RSP: &str = concat!(
    "0425000322000000AA550000202A1803",
    "012589269500E4000005000000000000",
    "00000000000000000000000000000000",
    "00000000000000000000000000000000"
);

// --- A.5 `op05` replies, chunks 56@0 and 30@56 (frames 14503, 14539) ------
const A5_2_RSP: &str = concat!(
    "043D00053800000000010402000100FF",
    "000000020200010007079001FF000001",
    "000F0F20030000FF01001F1F400600FF",
    "0001002F2F800C00FFFF01004F4F0019"
);

const A5_3_RSP: &str = concat!(
    "045B00051E380000FF00FF0000000000",
    "00000000000000000000000000030A03",
    "0A010000000000000000000000000000",
    "00000000000000000000000000000000"
);

// --- A.6 `op06` write, polling 500 -> 1000 Hz (frames 5451, 5455) ---------
// Both captured replies were byte-identical to their requests.
const A6_0: &str = concat!(
    "044F09063800000000010402000100FF",
    "000000030200010007079001FF000001",
    "000F0F20030000FF01001F1F400600FF",
    "0001002F2F800C00FFFF01004F4F0019"
);

const A6_1: &str = concat!(
    "04A508061E380000FF00FF0000030300",
    "00000000000003030000000000030A03",
    "0A010000000000FF01001F1F400600FF",
    "0001002F2F800C00FFFF01004F4F0019"
);

// --- A.7 `op07` read 126 B chunk 56@0 reply (frame 14403) -----------------
const A7_0_RSP: &str = concat!(
    "043F0007380000001001001004001002",
    "00101000100800130300A03000A03100",
    "00000000000000000000000000000000",
    "00000000000000000000000000000000"
);

// --- A.8 `op09` write 126 B, first write: Forward -> DPI Cycle (frame 13765)
const A8_0: &str = concat!(
    "045D0209380000001001001004001002",
    "00130300100800130300A03000A03100",
    "00000000000000000000000000000000",
    "00000000000000000000000000000000"
);

fn op01_pair() -> ([u8; 64], [u8; 64]) {
    // 04_polling frame 5447 / 5449 (captured reply echoes the request).
    (frame("0401000100000000"), frame("0401000100000000"))
}

fn op02_pair() -> ([u8; 64], [u8; 64]) {
    // 04_polling frame 5459 / 5461.
    (frame("0402000200000000"), frame("0402000200000000"))
}

/// Launch `op05` requests and replies (14463/14467, 14499/14503, 14535/14539).
fn a5_pairs() -> [([u8; 64], [u8; 64]); 3] {
    [
        (frame("0406000501000000"), frame("0406000501000000")),
        (frame("043D000538000000"), frame(A5_2_RSP)),
        (frame("045B00051E380000"), frame(A5_3_RSP)),
    ]
}

/// Assemble the 86-byte settings block from captured A.5 replies.
fn launch_settings() -> [u8; SETTINGS_LEN] {
    let pairs = a5_pairs();
    let d1 = validate_reply(&pairs[0].0, &pairs[0].1).unwrap();
    let d2 = validate_reply(&pairs[1].0, &pairs[1].1).unwrap();
    let d3 = validate_reply(&pairs[2].0, &pairs[2].1).unwrap();
    assert_eq!((d1.len(), d2.len(), d3.len()), (1, 56, 30));
    assert_eq!(d1[0], d2[0], "chunk 1@0 repeats byte 0 of chunk 56@0");

    let mut raw = [0u8; SETTINGS_LEN];
    raw[0] = d1[0];
    raw[0..56].copy_from_slice(d2);
    raw[56..SETTINGS_LEN].copy_from_slice(d3);
    raw
}

/// Assemble the 126-byte key map from captured A.7 replies.
fn launch_keymap() -> [u8; KEYMAP_LEN] {
    let pairs = [
        // 14401/14403
        (frame("043F000738000000"), frame(A7_0_RSP)),
        // 14417/14419
        (frame("0477000738380000"), frame("0477000738380000")),
        // 14427/14429
        (frame("048500070E700000"), frame("048500070E700000")),
    ];
    assert_eq!(
        [
            pairs[0].0,
            pairs[1].0,
            pairs[2].0
        ],
        read_keymap_chunks()
    );
    let mut raw = [0u8; KEYMAP_LEN];
    let mut offset = 0usize;
    for (req, rsp) in &pairs {
        let data = validate_reply(req, rsp).unwrap();
        raw[offset..offset + data.len()].copy_from_slice(data);
        offset += data.len();
    }
    assert_eq!(offset, KEYMAP_LEN);
    raw
}

#[test]
fn a1_a2_begin_and_end_match_builders_and_echo_exactly() {
    let (req, rsp) = op01_pair();
    assert_eq!(req, begin());
    let parsed = parse_request(&req).unwrap();
    assert_eq!((parsed.opcode, parsed.len, parsed.offset), (OP_BEGIN, 0, 0));
    assert!(parsed.payload.is_empty());
    assert!(validate_reply(&req, &rsp).unwrap().is_empty());

    let (req, rsp) = op02_pair();
    assert_eq!(req, end());
    let parsed = parse_request(&req).unwrap();
    assert_eq!((parsed.opcode, parsed.len, parsed.offset), (OP_END, 0, 0));
    assert!(validate_reply(&req, &rsp).unwrap().is_empty());
}

#[test]
fn a3_poll_request_reply_and_two_data_bytes() {
    // 04_polling frame 1 / 3.
    let req = frame("041C001A020000000000");
    let rsp = frame("041C001A020000006402");
    assert_eq!(req, poll());
    let parsed = parse_request(&req).unwrap();
    assert_eq!((parsed.opcode, parsed.len, parsed.offset), (OP_POLL, 2, 0));
    assert_eq!(parsed.payload, &[0x00, 0x00]);
    assert_eq!(validate_reply(&req, &rsp).unwrap(), &[0x64, 0x02]);
}

#[test]
fn a4_descriptor_read_request_reply_and_magic() {
    // 01_app_launch frame 14395 / 14399 (request identical in all captures).
    let req = frame("0425000322000000");
    let rsp = frame(A4_RSP);
    assert_eq!(req, read_descriptor());
    let parsed = parse_request(&req).unwrap();
    assert_eq!(
        (parsed.opcode, parsed.len, parsed.offset),
        (OP_READ_DESCRIPTOR, 34, 0)
    );
    let data = validate_reply(&req, &rsp).unwrap();
    assert_eq!(data.len(), DESCRIPTOR_LEN);
    let raw: [u8; DESCRIPTOR_LEN] = data.try_into().unwrap();
    let descriptor = DescriptorBlock::from_bytes(raw);
    assert_eq!(&raw[..2], &[0xAA, 0x55]);
    assert_eq!(descriptor.magic(), 0x55AA);
    assert!(descriptor.magic_ok());
    // The 18 bytes after the magic are whatever the device returned; only the
    // first 18 bytes of the 34-byte payload are non-zero in the capture.
    assert!(raw[18..].iter().all(|&b| b == 0));
}

#[test]
fn a5_read_settings_chunks_assemble_the_launch_block() {
    let pairs = a5_pairs();
    let reqs = [pairs[0].0, pairs[1].0, pairs[2].0];
    assert_eq!(reqs, read_settings_chunks());

    let raw = launch_settings();
    let block = SettingsBlock::from_bytes(raw);
    assert_eq!(block.polling_raw(), 0x02);
    assert_eq!(block.polling(), Some(PollingRate::Hz500));
    assert_eq!(block.active_preset_index(), 2);

    // (decoded DPI, encoded u16, second u16, RGB) for Dpi1..Dpi5.
    let expected: [(u32, u16, u16, [u8; 3]); 5] = [
        (400, 0x0707, 0x0190, [0xFF, 0x00, 0x00]),
        (800, 0x0F0F, 0x0320, [0x00, 0x00, 0xFF]),
        (1600, 0x1F1F, 0x0640, [0x00, 0xFF, 0x00]),
        (2400, 0x2F2F, 0x0C80, [0x00, 0xFF, 0xFF]),
        (4000, 0x4F4F, 0x1900, [0xFF, 0x00, 0xFF]),
    ];
    for (i, (dpi, encoded, second, rgb)) in expected.into_iter().enumerate() {
        let p = block.preset(i).unwrap();
        assert!(p.is_enabled(), "Dpi{} enabled", i + 1);
        assert_eq!(p.dpi_encoded, encoded, "Dpi{} encoded", i + 1);
        assert_eq!(p.dpi, Some(dpi), "Dpi{} DPI", i + 1);
        assert_eq!(p.second_raw, second, "Dpi{} second u16", i + 1);
        assert_eq!(p.rgb, rgb, "Dpi{} RGB", i + 1);
    }

    // At launch the four write-template bytes read back as zero.
    assert_eq!((raw[61], raw[62], raw[70], raw[71]), (0, 0, 0, 0));
}

#[test]
fn a6_polling_change_500_to_1000_reproduces_the_captured_write_chunks() {
    let c0 = frame(A6_0);
    let c1 = frame(A6_1);
    // Capture: each op06 reply was byte-identical to its request.
    for req in [&c0, &c1] {
        let parsed = parse_request(req).unwrap();
        assert_eq!(parsed.opcode, OP_WRITE_SETTINGS);
        let data = validate_reply(req, req).unwrap();
        assert_eq!(data.len(), parsed.len as usize);
        assert_eq!(data, &req[8..8 + parsed.len as usize]);
    }
    let p0 = parse_request(&c0).unwrap();
    assert_eq!((p0.len, p0.offset), (56, 0));
    let p1 = parse_request(&c1).unwrap();
    assert_eq!((p1.len, p1.offset), (30, 56));

    // Captured chunk 2 carries stale non-zero padding at bytes 38..63, folded
    // into its checksum (A5 08).
    assert_eq!((c1[1], c1[2]), (0xA5, 0x08));
    assert!(c1[38..].iter().any(|&b| b != 0));

    // Reassemble the 86 write bytes from the captured chunks.
    let mut wire = [0u8; SETTINGS_LEN];
    wire[0..56].copy_from_slice(&c0[8..64]);
    wire[56..SETTINGS_LEN].copy_from_slice(&c1[8..38]);
    assert_eq!(wire[11], 0x03);
    assert_eq!(
        (wire[61], wire[62], wire[70], wire[71]),
        (0x03, 0x03, 0x03, 0x03)
    );
    let wire_block = SettingsBlock::from_bytes(wire);
    assert_eq!(wire_block.polling(), Some(PollingRate::Hz1000));
    assert_eq!(wire_block.write_bytes(), wire, "write template already present");

    // Read-modify-write from the launch-read block: only polling and the
    // write template change, and the result is the poll capture's write.
    let mut block = SettingsBlock::from_bytes(launch_settings());
    block.set_polling(PollingRate::Hz1000);
    assert_eq!(block.as_bytes()[11], 0x03);
    let chunks = write_settings_chunks(&block.write_bytes());

    // Chunk 56@0 is byte-identical, checksum included (zero padding).
    assert_eq!(chunks[0], c0);
    // Chunk 30@56: header bytes 0 and 3..8 and the 30-byte payload match.
    assert_eq!(chunks[1][0], c1[0]);
    assert_eq!(chunks[1][3..8], c1[3..8]);
    assert_eq!(&chunks[1][8..38], &c1[8..38]);
    assert_eq!(&chunks[1][8..38], &wire[56..86]);
    // Our builder zero-fills bytes 38..63, so the checksum differs from the
    // captured 0x08A5 (which included the app's stale padding).
    assert!(chunks[1][38..].iter().all(|&b| b == 0));
    assert_eq!(u16::from_le_bytes([chunks[1][1], chunks[1][2]]), 0x0281);
    assert_ne!(&chunks[1][1..3], &c1[1..3]);
}

#[test]
fn a7_read_keymap_chunks_assemble_the_launch_keymap() {
    let raw = launch_keymap();
    let km = KeyMapBlock::from_bytes(raw);
    let expected: [u32; 8] = [
        0x100100, 0x100400, 0x100200, 0x101000, 0x100800, 0x130300, 0xA03000, 0xA03100,
    ];
    assert_eq!(&km.codes()[..8], &expected);
    assert!(km.codes()[8..].iter().all(|&c| c == 0));
    // In the launch capture only the first 8 records (24 bytes) are non-zero.
    assert!(raw[24..].iter().all(|&b| b == 0));
    // Record 3 is Forward (0x101000) at launch.
    assert_eq!(&raw[9..12], &[0x10, 0x10, 0x00]);
}

#[test]
fn a8_forward_to_dpi_cycle_reproduces_the_captured_keymap_write() {
    let launch = launch_keymap();
    let mut km = KeyMapBlock::from_bytes(launch);
    km.set_code(3, 0x130300).unwrap();
    assert_eq!(&km.as_bytes()[9..12], &[0x13, 0x03, 0x00]);
    // Only bytes 9 and 10 differ from launch (byte 11 was already 0x00).
    let changed: Vec<usize> = (0..KEYMAP_LEN)
        .filter(|&i| km.as_bytes()[i] != launch[i])
        .collect();
    assert_eq!(changed, vec![9, 10]);

    let reqs = write_keymap_chunks(km.as_bytes());
    assert_eq!(reqs[0], frame(A8_0));
    assert_eq!(reqs[1], frame("0479000938380000"));
    assert_eq!(reqs[2], frame("048700090E700000"));

    // Replies were byte-identical to requests; validate and reassemble.
    // (In the button-map capture the write was bracketed by the same op01 /
    // op02 frames, 13761/13763 and 13777/13779, as A.1 / A.2.)
    let mut assembled = [0u8; KEYMAP_LEN];
    let offsets = [0usize, 56, 112];
    for (i, req) in reqs.iter().enumerate() {
        let data = validate_reply(req, req).unwrap();
        assembled[offsets[i]..offsets[i] + data.len()].copy_from_slice(data);
    }
    assert_eq!(&assembled, km.as_bytes());
    assert_eq!(KeyMapBlock::from_bytes(assembled).code(3), Ok(0x130300));
}

#[test]
fn complete_launch_recipe_brackets_and_assembles_all_three_blocks() {
    // In capture order: op01 (A.1), op03 (A.4), op07 x3 (A.7), op02 (A.2),
    // op05 x3 (A.5). This is exactly the `Link::read_all` recipe.
    let mut transcript: Vec<([u8; 64], [u8; 64])> = Vec::new();
    transcript.push(op01_pair());
    transcript.push((frame("0425000322000000"), frame(A4_RSP)));
    transcript.push((frame("043F000738000000"), frame(A7_0_RSP)));
    transcript.push((frame("0477000738380000"), frame("0477000738380000")));
    transcript.push((frame("048500070E700000"), frame("048500070E700000")));
    transcript.push(op02_pair());
    transcript.extend(a5_pairs());

    let mut commands = Vec::new();
    let mut descriptor_data: Option<Vec<u8>> = None;
    let mut keymap_data: Option<Vec<u8>> = None;
    let mut settings_data: Option<Vec<u8>> = None;
    let mut current_keymap = [0u8; KEYMAP_LEN];
    let mut km_offset = 0usize;

    for (req, rsp) in &transcript {
        let parsed = parse_request(req).unwrap();
        assert!(
            is_captured_shape(TransferMode::Wired, parsed.opcode, parsed.len, parsed.offset),
            "all transcript requests are captured shapes"
        );
        let data = validate_reply(req, rsp).unwrap();
        assert_eq!(data.len(), parsed.len as usize);
        commands.push((parsed.opcode, parsed.len, parsed.offset));
        match parsed.opcode {
            OP_READ_DESCRIPTOR => descriptor_data = Some(data.to_vec()),
            OP_READ_KEYMAP => {
                current_keymap[km_offset..km_offset + data.len()].copy_from_slice(data);
                km_offset += data.len();
                if km_offset == KEYMAP_LEN {
                    keymap_data = Some(current_keymap.to_vec());
                }
            }
            OP_READ_SETTINGS => {
                if parsed.offset == 0 && parsed.len == 56 {
                    let mut raw = [0u8; SETTINGS_LEN];
                    raw[0..56].copy_from_slice(data);
                    settings_data = Some(raw.to_vec());
                } else if parsed.offset == 56 && parsed.len == 30 {
                    let raw = settings_data.as_mut().expect("56@0 chunk precedes 30@56");
                    raw[56..SETTINGS_LEN].copy_from_slice(data);
                }
            }
            _ => {}
        }
    }

    assert_eq!(
        commands,
        vec![
            (OP_BEGIN, 0, 0),
            (OP_READ_DESCRIPTOR, 34, 0),
            (OP_READ_KEYMAP, 56, 0),
            (OP_READ_KEYMAP, 56, 56),
            (OP_READ_KEYMAP, 14, 112),
            (OP_END, 0, 0),
            (OP_READ_SETTINGS, 1, 0),
            (OP_READ_SETTINGS, 56, 0),
            (OP_READ_SETTINGS, 30, 56),
        ]
    );

    let descriptor = DescriptorBlock::from_bytes(descriptor_data.unwrap().try_into().unwrap());
    assert!(descriptor.magic_ok());

    let keymap = KeyMapBlock::from_bytes(keymap_data.unwrap().try_into().unwrap());
    assert_eq!(keymap.as_bytes(), &launch_keymap());

    let settings_bytes: [u8; SETTINGS_LEN] = settings_data.unwrap().try_into().unwrap();
    assert_eq!(settings_bytes[0], 0x00, "1@0 chunk filled byte 0");
    let settings = SettingsBlock::from_bytes(settings_bytes);
    assert_eq!(settings, SettingsBlock::from_bytes(launch_settings()));
    assert_eq!(settings.polling(), Some(PollingRate::Hz500));
}
