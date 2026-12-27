//! 64-byte report framing: checksum, request builder/parser, reply validator.
//!
//! Reference: `PROTOCOL.md` section 2 and Appendix A.

use crate::{MAX_PAYLOAD, REPORT_ID, REPORT_LEN};

/// Errors from building or parsing an outgoing request report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProtocolError {
    /// Payload passed to [`build_request`] longer than 56 bytes.
    PayloadTooLong { len: usize, max: usize },
    /// Report byte 0 is not the captured report ID `0x04`.
    BadReportId { actual: u8 },
    /// Report byte 7 is not `0x00` (it was `0x00` in every captured request).
    ReservedByteNonZero { actual: u8 },
    /// A request's declared payload length is over 56 bytes.
    PayloadLengthTooLarge { len: u8, max: u8 },
    /// Request checksum (bytes 1..2 LE) does not match bytes 3..63.
    ChecksumMismatch { stored: u16, computed: u16 },
}

/// Errors from validating a device reply against its request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplyError {
    /// Reply byte 0 is not `0x04`.
    BadReportId { actual: u8 },
    /// Reply byte 7 is non-zero. In captures it was always `0x00`; static
    /// analysis reports `0xFF`/`0xFE` as failures (GUESSED, safe default is to
    /// treat any non-zero status as failure).
    DeviceStatus { status: u8 },
    /// Reply bytes 1..6 do not echo the request header byte-for-byte.
    HeaderMismatch { byte: usize, expected: u8, actual: u8 },
}

/// A parsed outgoing request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Request<'a> {
    pub opcode: u8,
    pub offset: u16,
    pub len: u8,
    /// The `len` payload bytes (request bytes `8 .. 8+len`).
    pub payload: &'a [u8],
}

/// Request checksum: `sum(report[3..64]) & 0xFFFF`.
///
/// This includes payload bytes and any padding actually present in the
/// 64-byte report, as captured (PROTOCOL.md section 2.1).
pub fn checksum(report: &[u8; REPORT_LEN]) -> u16 {
    let sum: u32 = report[3..REPORT_LEN].iter().map(|&b| b as u32).sum();
    (sum & 0xFFFF) as u16
}

/// Build a 64-byte request report.
///
/// - `opcode`, `offset` (u16 LE at bytes 5..6), and `payload` (at bytes 8..)
///   are written as given; `len` = `payload.len()` (max 56).
/// - All bytes after the payload are zero-filled.
/// - The checksum is computed over the complete final report (bytes 3..63).
///
/// For read requests the caller passes `len` zero bytes as `payload`, which
/// reproduces the captured requests (header `len` set, payload region zero).
pub fn build_request(opcode: u8, offset: u16, payload: &[u8]) -> Result<[u8; REPORT_LEN], ProtocolError> {
    if payload.len() > MAX_PAYLOAD {
        return Err(ProtocolError::PayloadTooLong { len: payload.len(), max: MAX_PAYLOAD });
    }
    let mut report = [0u8; REPORT_LEN];
    report[0] = REPORT_ID;
    report[3] = opcode;
    report[4] = payload.len() as u8;
    report[5..7].copy_from_slice(&offset.to_le_bytes());
    report[7] = 0x00;
    report[8..8 + payload.len()].copy_from_slice(payload);
    let c = checksum(&report);
    report[1..3].copy_from_slice(&c.to_le_bytes());
    Ok(report)
}

/// Parse and validate an outgoing request report (defense in depth before
/// sending anything to the device).
///
/// Checks, in order: report ID, checksum, reserved byte 7, payload length.
/// Padding bytes beyond `8 + len` are not required to be zero: the captured
/// 30-byte `op06` chunk contained stale non-zero bytes there that were part of
/// the checksum (PROTOCOL.md section 2.3).
pub fn parse_request(report: &[u8; REPORT_LEN]) -> Result<Request<'_>, ProtocolError> {
    if report[0] != REPORT_ID {
        return Err(ProtocolError::BadReportId { actual: report[0] });
    }
    let stored = u16::from_le_bytes([report[1], report[2]]);
    let computed = checksum(report);
    if stored != computed {
        return Err(ProtocolError::ChecksumMismatch { stored, computed });
    }
    if report[7] != 0x00 {
        return Err(ProtocolError::ReservedByteNonZero { actual: report[7] });
    }
    let len = report[4];
    if len as usize > MAX_PAYLOAD {
        return Err(ProtocolError::PayloadLengthTooLarge { len, max: MAX_PAYLOAD as u8 });
    }
    let offset = u16::from_le_bytes([report[5], report[6]]);
    Ok(Request { opcode: report[3], offset, len, payload: &report[8..8 + len as usize] })
}

/// Validate a reply against the request it answers and return its data
/// (`reply[8 .. 8+len]`).
///
/// The device echoes request bytes `0..7` exactly in the reply, so bytes 1..2
/// of a reply are the **request's** checksum, not a checksum of the reply.
/// Never validate reply bytes 1..2 with [`checksum`].
///
/// Rejects: wrong report ID, non-zero status byte 7 (failure statuses not
/// observed live; treated as failure per PROTOCOL.md section 2.2), and any
/// mismatch in echoed bytes 1..6. Data beyond `8+len` is ignored.
pub fn validate_reply<'a>(request: &[u8; REPORT_LEN], reply: &'a [u8; REPORT_LEN]) -> Result<&'a [u8], ReplyError> {
    if reply[0] != REPORT_ID {
        return Err(ReplyError::BadReportId { actual: reply[0] });
    }
    if reply[7] != 0x00 {
        return Err(ReplyError::DeviceStatus { status: reply[7] });
    }
    for byte in 1..7 {
        if reply[byte] != request[byte] {
            return Err(ReplyError::HeaderMismatch { byte, expected: request[byte], actual: reply[byte] });
        }
    }
    let len = (request[4] as usize).min(MAX_PAYLOAD);
    Ok(&reply[8..8 + len])
}
