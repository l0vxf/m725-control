//! 34-byte descriptor block (`op03` read only). Reference: PROTOCOL.md 5.3.

use m725_protocol::*;

fn hex(s: &str) -> Vec<u8> {
    let s: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

/// Captured `op03` reply data, identical in 01_app_launch and 08_button_map.
const DESCRIPTOR_HEX: &str = "AA550000202A1803012589269500E400000500000000000000000000000000000000";

#[test]
fn captured_descriptor_round_trips_and_has_valid_magic() {
    let raw: [u8; 34] = hex(DESCRIPTOR_HEX).try_into().unwrap();
    let d = DescriptorBlock::from_bytes(raw);
    assert_eq!(d.as_bytes(), &raw);
    assert_eq!(&raw[..2], &[0xAA, 0x55]);
    assert_eq!(d.magic(), 0x55AA);
    assert!(d.magic_ok());
}

#[test]
fn magic_is_little_endian_u16_of_first_two_bytes() {
    let mut raw = [0u8; 34];
    assert_eq!(DescriptorBlock::from_bytes(raw).magic(), 0);
    assert!(!DescriptorBlock::from_bytes(raw).magic_ok());

    raw[0] = 0xAA;
    raw[1] = 0x55;
    let d = DescriptorBlock::from_bytes(raw);
    assert_eq!(d.magic(), 0x55AA);
    assert!(d.magic_ok());

    raw[0] = 0x55;
    raw[1] = 0xAA;
    let d = DescriptorBlock::from_bytes(raw);
    assert_eq!(d.magic(), 0xAA55);
    assert!(!d.magic_ok());
}
