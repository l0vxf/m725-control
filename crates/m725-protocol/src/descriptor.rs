//! 34-byte descriptor block (`op03` read only in all captures).
//!
//! Reference: `PROTOCOL.md` section 5.3. Field meanings beyond the magic are
//! UNKNOWN; there is no write path for this block (the write opcode was never
//! observed live).

use crate::ops::DESCRIPTOR_LEN;

/// Magic value in the first two bytes (`AA 55` on the wire, u16 LE).
pub const DESCRIPTOR_MAGIC: u16 = 0x55AA;

/// Read-only view of the 34-byte descriptor block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DescriptorBlock {
    bytes: [u8; DESCRIPTOR_LEN],
}

impl DescriptorBlock {
    pub fn from_bytes(bytes: [u8; DESCRIPTOR_LEN]) -> Self {
        Self { bytes }
    }

    pub fn as_bytes(&self) -> &[u8; DESCRIPTOR_LEN] {
        &self.bytes
    }

    /// First two bytes as u16 LE.
    pub fn magic(&self) -> u16 {
        u16::from_le_bytes([self.bytes[0], self.bytes[1]])
    }

    /// True when the first two bytes are the captured `AA 55` magic.
    pub fn magic_ok(&self) -> bool {
        self.magic() == DESCRIPTOR_MAGIC
    }
}
