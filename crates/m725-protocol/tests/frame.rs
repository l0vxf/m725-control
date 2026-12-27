//! Frame-level tests: checksum, request building/parsing, reply validation.
//! Expected bytes come from the captures listed in PROTOCOL.md Appendix A.

use m725_protocol::*;

fn hex(s: &str) -> Vec<u8> {
    let s: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    assert!(s.len() % 2 == 0, "odd hex length");
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

/// Parse up to 64 bytes of hex and zero-pad to one 64-byte report.
fn frame(s: &str) -> [u8; 64] {
    let v = hex(s);
    assert!(v.len() <= 64, "report longer than 64 bytes");
    let mut out = [0u8; 64];
    out[..v.len()].copy_from_slice(&v);
    out
}

fn fix_checksum(report: &mut [u8; 64]) {
    let sum: u32 = report[3..64].iter().map(|&b| b as u32).sum();
    let c = (sum & 0xFFFF) as u16;
    report[1..3].copy_from_slice(&c.to_le_bytes());
}

// Captured frames (full 128 hex chars) from captures/*.config.txt.
const OP01: &str = "04010001000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000";
const OP02: &str = "04020002000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000";
const POLL_REQ: &str = "041C001A020000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000";
const POLL_RSP: &str = "041C001A0200000064020000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000";
const OP03_REQ: &str = "04250003220000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000";
const OP03_RSP: &str = "0425000322000000AA550000202A1803012589269500E40000050000000000000000000000000000000000000000000000000000000000000000000000000000";
const OP05_1_REQ: &str = "04060005010000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000";
const OP05_56_REQ: &str = "043D0005380000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000";
const OP05_56_RSP: &str = "043D00053800000000010402000100FF000000020200010007079001FF000001000F0F20030000FF01001F1F400600FF0001002F2F800C00FFFF01004F4F0019";
const OP05_30_REQ: &str = "045B00051E3800000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000";
const OP05_30_RSP: &str = "045B00051E380000FF00FF000000000000000000000000000000000000030A030A01000000000000000000000000000000000000000000000000000000000000";
const OP07_56_REQ: &str = "043F0007380000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000";
const OP07_56_RSP: &str = "043F000738000000100100100400100200101000100800130300A03000A031000000000000000000000000000000000000000000000000000000000000000000";
const OP06_C1_REQ: &str = "044F09063800000000010402000100FF000000030200010007079001FF000001000F0F20030000FF01001F1F400600FF0001002F2F800C00FFFF01004F4F0019";
// Second chunk as captured: report bytes 38..63 contain stale non-zero bytes that
// are included in the checksum.
const OP06_C2_REQ: &str = "04A508061E380000FF00FF000003030000000000000003030000000000030A030A010000000000FF01001F1F400600FF0001002F2F800C00FFFF01004F4F0019";
const OP09_C1_REQ: &str = "045D020938000000100100100400100200130300100800130300A03000A031000000000000000000000000000000000000000000000000000000000000000000";
const OP09_C2_REQ: &str = "04790009383800000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000";
const OP09_C3_REQ: &str = "048700090E7000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000";

#[test]
fn checksum_matches_every_captured_request_header() {
    let cases: &[(&str, &str)] = &[
        ("op01", OP01),
        ("op02", OP02),
        ("poll", POLL_REQ),
        ("op03", OP03_REQ),
        ("op05 1@0", OP05_1_REQ),
        ("op05 56@0", OP05_56_REQ),
        ("op05 30@56", OP05_30_REQ),
        ("op07 56@0", OP07_56_REQ),
        ("op06 56@0", OP06_C1_REQ),
        ("op06 30@56 (garbage padding)", OP06_C2_REQ),
        ("op09 56@0", OP09_C1_REQ),
        ("op09 56@56", OP09_C2_REQ),
        ("op09 14@112", OP09_C3_REQ),
    ];
    for (name, raw) in cases {
        let f = frame(raw);
        let stored = u16::from_le_bytes([f[1], f[2]]);
        assert_eq!(checksum(&f), stored, "checksum mismatch for {name}");
        assert_eq!(f[0], REPORT_ID, "{name}: report id");
    }
}

#[test]
fn checksum_covers_payload_and_padding_of_the_whole_report() {
    let captured = frame(OP06_C2_REQ);
    assert_eq!(checksum(&captured), 0x08A5);

    let payload = &captured[8..8 + 30];
    let rebuilt = build_request(OP_WRITE_SETTINGS, 56, payload).unwrap();

    // Zero-fill changes the checksum because the captured report had stale
    // bytes at 38..63; that is expected and documented.
    assert_eq!(checksum(&rebuilt), 0x0281);
    assert_eq!(&rebuilt[..8], &[0x04, 0x81, 0x02, 0x06, 0x1E, 0x38, 0x00, 0x00]);
    assert!(rebuilt[38..].iter().all(|&b| b == 0));
    assert_eq!(&rebuilt[8..38], &captured[8..38]);

    let captured_pad_sum: u32 = captured[38..].iter().map(|&b| b as u32).sum();
    assert_eq!(0x08A5 - 0x0281, captured_pad_sum);
}

#[test]
fn build_request_matches_captured_empty_payload_requests() {
    assert_eq!(build_request(OP_BEGIN, 0, &[]).unwrap(), frame(OP01));
    assert_eq!(build_request(OP_END, 0, &[]).unwrap(), frame(OP02));
    assert_eq!(build_request(OP_POLL, 0, &[0, 0]).unwrap(), frame(POLL_REQ));
    assert_eq!(build_request(OP_READ_DESCRIPTOR, 0, &[0u8; 34]).unwrap(), frame(OP03_REQ));
    assert_eq!(build_request(OP_READ_SETTINGS, 0, &[0u8; 1]).unwrap(), frame(OP05_1_REQ));
    assert_eq!(build_request(OP_READ_SETTINGS, 0, &[0u8; 56]).unwrap(), frame(OP05_56_REQ));
    assert_eq!(build_request(OP_READ_SETTINGS, 56, &[0u8; 30]).unwrap(), frame(OP05_30_REQ));
    assert_eq!(build_request(OP_READ_KEYMAP, 0, &[0u8; 56]).unwrap(), frame(OP07_56_REQ));
}

#[test]
fn build_request_matches_captured_keymap_write_chunks() {
    let keymap_write = {
        let mut v = hex("100100100400100200130300100800130300A03000A03100");
        v.resize(126, 0);
        v
    };
    assert_eq!(build_request(OP_WRITE_KEYMAP, 0, &keymap_write[0..56]).unwrap(), frame(OP09_C1_REQ));
    assert_eq!(build_request(OP_WRITE_KEYMAP, 56, &keymap_write[56..112]).unwrap(), frame(OP09_C2_REQ));
    assert_eq!(build_request(OP_WRITE_KEYMAP, 112, &keymap_write[112..126]).unwrap(), frame(OP09_C3_REQ));
}

#[test]
fn build_request_matches_captured_first_write_chunk() {
    let payload = &frame(OP06_C1_REQ)[8..64];
    assert_eq!(build_request(OP_WRITE_SETTINGS, 0, payload).unwrap(), frame(OP06_C1_REQ));
}

#[test]
fn build_request_layout_and_offset_encoding() {
    let f = build_request(OP_WRITE_SETTINGS, 0x1234, &[0x11, 0x22, 0x33]).unwrap();
    assert_eq!(f[0], REPORT_ID);
    assert_eq!(f[3], OP_WRITE_SETTINGS);
    assert_eq!(f[4], 3);
    assert_eq!(&f[5..7], &[0x34, 0x12]);
    assert_eq!(f[7], 0);
    assert_eq!(&f[8..11], &[0x11, 0x22, 0x33]);
    assert!(f[11..].iter().all(|&b| b == 0));
    let stored = u16::from_le_bytes([f[1], f[2]]);
    assert_eq!(stored, checksum(&f));
    let expected: u16 = 0x06 + 3 + 0x34 + 0x12 + 0x11 + 0x22 + 0x33;
    assert_eq!(stored, expected);
}

#[test]
fn build_request_accepts_56_bytes_and_rejects_more() {
    assert!(build_request(OP_WRITE_SETTINGS, 0, &[0xAA; 56]).is_ok());
    assert_eq!(
        build_request(OP_WRITE_SETTINGS, 0, &[0u8; 57]),
        Err(ProtocolError::PayloadTooLong { len: 57, max: 56 })
    );
    assert_eq!(
        build_request(OP_WRITE_SETTINGS, 0, &[0u8; 64]),
        Err(ProtocolError::PayloadTooLong { len: 64, max: 56 })
    );
}

#[test]
fn parse_request_round_trips_and_slices_payload() {
    let payload = [0xA5u8; 30];
    let f = build_request(OP_WRITE_SETTINGS, 56, &payload).unwrap();
    let req = parse_request(&f).unwrap();
    assert_eq!(req.opcode, OP_WRITE_SETTINGS);
    assert_eq!(req.offset, 56);
    assert_eq!(req.len, 30);
    assert_eq!(req.payload, &payload[..]);
}

#[test]
fn parse_request_ignores_padding_beyond_declared_length() {
    let captured = frame(OP06_C2_REQ);
    assert!(captured[38..].iter().any(|&b| b != 0), "capture has non-zero padding");
    let req = parse_request(&captured).unwrap();
    assert_eq!(req.opcode, OP_WRITE_SETTINGS);
    assert_eq!(req.len, 30);
    assert_eq!(req.offset, 56);
    assert_eq!(req.payload, &captured[8..38]);
}

#[test]
fn parse_request_rejects_bad_report_id_and_nonzero_reserved_byte() {
    let mut f = frame(OP01);
    f[0] = 0x03;
    assert_eq!(parse_request(&f), Err(ProtocolError::BadReportId { actual: 0x03 }));

    let mut f = frame(OP01);
    f[7] = 0x01;
    fix_checksum(&mut f);
    assert_eq!(parse_request(&f), Err(ProtocolError::ReservedByteNonZero { actual: 0x01 }));
}

#[test]
fn parse_request_rejects_bad_checksum() {
    let f = frame(OP03_REQ);
    let mut bad = f;
    bad[8] = 0x01; // payload byte changed after checksum was computed
    let stored = u16::from_le_bytes([bad[1], bad[2]]);
    let computed = checksum(&bad);
    assert_eq!(
        parse_request(&bad),
        Err(ProtocolError::ChecksumMismatch { stored, computed })
    );

    let mut bad = f;
    bad[1] ^= 0xFF;
    assert!(matches!(parse_request(&bad), Err(ProtocolError::ChecksumMismatch { .. })));
}

#[test]
fn parse_request_rejects_declared_length_over_56() {
    let mut f = frame(OP05_56_REQ);
    f[4] = 57;
    fix_checksum(&mut f);
    assert_eq!(
        parse_request(&f),
        Err(ProtocolError::PayloadLengthTooLarge { len: 57, max: 56 })
    );
}

#[test]
fn validate_reply_accepts_captured_pairs_and_slices_declared_data() {
    let (req, rsp) = (frame(OP03_REQ), frame(OP03_RSP));
    let data = validate_reply(&req, &rsp).unwrap();
    assert_eq!(data.len(), 34);
    assert_eq!(&data[..2], &[0xAA, 0x55]);

    let (req, rsp) = (frame(OP05_56_REQ), frame(OP05_56_RSP));
    let data = validate_reply(&req, &rsp).unwrap();
    assert_eq!(data.len(), 56);

    let (req, rsp) = (frame(OP05_30_REQ), frame(OP05_30_RSP));
    let data = validate_reply(&req, &rsp).unwrap();
    assert_eq!(data.len(), 30);

    let (req, rsp) = (frame(OP07_56_REQ), frame(OP07_56_RSP));
    let data = validate_reply(&req, &rsp).unwrap();
    assert_eq!(data.len(), 56);
    assert_eq!(&data[..3], &[0x10, 0x01, 0x00]);

    let (req, rsp) = (frame(POLL_REQ), frame(POLL_RSP));
    assert_eq!(validate_reply(&req, &rsp).unwrap(), &[0x64, 0x02]);

    // A captured write request is echoed back identically as its reply.
    let req = frame(OP06_C2_REQ);
    let data = validate_reply(&req, &req).unwrap();
    assert_eq!(data, &req[8..38]);
    assert_eq!(data.len(), 30);
}

#[test]
fn reply_bytes_1_to_2_are_the_request_checksum_echo_not_a_reply_checksum() {
    let rsp = frame(OP03_RSP);
    let echoed = u16::from_le_bytes([rsp[1], rsp[2]]);
    assert_eq!(echoed, 0x0025);
    assert_ne!(checksum(&rsp), echoed);
    // ...and validation still succeeds because it must not checksum the reply.
    assert!(validate_reply(&frame(OP03_REQ), &rsp).is_ok());
}

#[test]
fn validate_reply_rejects_bad_report_id() {
    let req = frame(OP01);
    let mut rsp = frame(OP01);
    rsp[0] = 0x05;
    assert_eq!(validate_reply(&req, &rsp), Err(ReplyError::BadReportId { actual: 0x05 }));
}

#[test]
fn validate_reply_reports_nonzero_status_byte_as_device_status() {
    let req = frame(OP01);
    for status in [0xFFu8, 0xFE, 0x01, 0x7F] {
        let mut rsp = frame(OP01);
        rsp[7] = status;
        assert_eq!(
            validate_reply(&req, &rsp),
            Err(ReplyError::DeviceStatus { status }),
            "status {status:#04x}"
        );
    }
}

#[test]
fn validate_reply_rejects_header_mismatch() {
    let req = frame(OP03_REQ);
    let rsp = frame(OP03_RSP);

    let check = |byte: usize, expected: u8, actual: u8| {
        let mut rsp = rsp;
        rsp[byte] = actual;
        assert_eq!(
            validate_reply(&req, &rsp),
            Err(ReplyError::HeaderMismatch { byte, expected, actual }),
            "byte {byte}"
        );
    };
    check(1, rsp[1], rsp[1] ^ 0x01); // echoed checksum low
    check(2, rsp[2], rsp[2] ^ 0x01); // echoed checksum high
    check(3, OP_READ_DESCRIPTOR, 0x05); // opcode
    check(4, 34, 30); // length
    check(5, 0, 56); // offset low
    check(6, 0, 1); // offset high
}

#[test]
fn reply_validation_ignores_data_bytes_beyond_the_echoed_header() {
    // Only header echo (id, opcode, length, offset, status) matters for
    // accepting a reply; data content is whatever the device returned.
    // Take the captured op05 56-byte reply and re-label its header to match
    // the captured op03 request.
    let req = frame(OP03_REQ);
    let mut rsp = frame(OP05_56_RSP);
    rsp[3] = OP_READ_DESCRIPTOR;
    rsp[4] = 34;
    rsp[5] = 0;
    rsp[6] = 0;
    rsp[1] = req[1];
    rsp[2] = req[2];
    // Header now echoes the request, so it is accepted; only opcode/len/offset/
    // id/status matter, not the data content.
    assert!(validate_reply(&req, &rsp).is_ok());
}
