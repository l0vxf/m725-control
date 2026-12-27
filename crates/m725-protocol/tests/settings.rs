//! 86-byte settings block: decoding, strict/experimental DPI writes, polling,
//! active preset, enable flags, RGB (experimental write), and the captured
//! read-vs-write tail template. Reference: PROTOCOL.md section 5.1.

use m725_protocol::*;

fn hex(s: &str) -> Vec<u8> {
    let s: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    assert!(s.len() % 2 == 0);
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

fn block86(s: &str) -> [u8; 86] {
    hex(s).try_into().expect("86 bytes")
}

/// Launch-read baseline from 01_app_launch (op05 replies 1@0 + 56@0 + 30@56).
const READ_BLOCK: &str = concat!(
    "00010402000100FF0000000202000100",
    "07079001FF000001000F0F20030000FF",
    "01001F1F400600FF0001002F2F800C00",
    "FFFF01004F4F0019FF00FF0000000000",
    "00000000000000000000000000030A03",
    "0A0100000000"
);

/// The tail every captured op06 write used (bytes 61-62 and 70-71 = 03 03).
const WRITE_BLOCK: &str = concat!(
    "00010402000100FF0000000202000100",
    "07079001FF000001000F0F20030000FF",
    "01001F1F400600FF0001002F2F800C00",
    "FFFF01004F4F0019FF00FF0000030300",
    "00000000000003030000000000030A03",
    "0A0100000000"
);

fn assert_only_changed(before: &[u8], after: &[u8], allowed: &[usize]) {
    assert_eq!(before.len(), after.len());
    for i in 0..before.len() {
        if before[i] != after[i] {
            assert!(allowed.contains(&i), "unexpected change at byte {i}: {:02X} -> {:02X}", before[i], after[i]);
        }
    }
}

fn assert_unchanged(before: &[u8], after: &[u8]) {
    assert_eq!(before, after);
}

#[test]
fn read_baseline_decodes_header_and_presets() {
    let b = SettingsBlock::from_bytes(block86(READ_BLOCK));
    assert_eq!(b.polling_raw(), 0x02);
    assert_eq!(b.polling(), Some(PollingRate::Hz500));
    assert_eq!(b.active_preset_index(), 2);
    assert_eq!(b.as_bytes(), &block86(READ_BLOCK));

    struct Expect {
        enabled: bool,
        dpi: u32,
        encoded: u16,
        second: u16,
        rgb: [u8; 3],
    }
    let expected = [
        Expect { enabled: true, dpi: 400, encoded: 0x0707, second: 400, rgb: [0xFF, 0x00, 0x00] },
        Expect { enabled: true, dpi: 800, encoded: 0x0F0F, second: 800, rgb: [0x00, 0x00, 0xFF] },
        Expect { enabled: true, dpi: 1600, encoded: 0x1F1F, second: 1600, rgb: [0x00, 0xFF, 0x00] },
        Expect { enabled: true, dpi: 2400, encoded: 0x2F2F, second: 3200, rgb: [0x00, 0xFF, 0xFF] },
        Expect { enabled: true, dpi: 4000, encoded: 0x4F4F, second: 6400, rgb: [0xFF, 0x00, 0xFF] },
    ];
    for (i, e) in expected.iter().enumerate() {
        let p = b.preset(i).unwrap();
        assert_eq!(p.is_enabled(), e.enabled, "preset {i}");
        assert_eq!(p.enabled_raw, 1, "preset {i}");
        assert_eq!(p.dpi, Some(e.dpi), "preset {i}");
        assert_eq!(p.dpi_encoded, e.encoded, "preset {i}");
        assert_eq!(p.second_raw, e.second, "preset {i}");
        assert_eq!(p.rgb, e.rgb, "preset {i}");
    }
    assert_eq!(b.preset(5), Err(SettingsError::InvalidPresetIndex(5)));
    assert_eq!(b.preset(usize::MAX), Err(SettingsError::InvalidPresetIndex(usize::MAX)));
}

#[test]
fn write_bytes_applies_the_captured_write_template_only() {
    let read = SettingsBlock::from_bytes(block86(READ_BLOCK));
    let write = read.write_bytes();
    assert_eq!(write, block86(WRITE_BLOCK));
    assert_only_changed(&block86(READ_BLOCK), &write, &[61, 62, 70, 71]);
    assert_eq!((write[61], write[62], write[70], write[71]), (0x03, 0x03, 0x03, 0x03));
    // The in-memory read block itself is not mutated by asking for write bytes.
    assert_eq!(read.as_bytes(), &block86(READ_BLOCK));

    // A block that already has the write template passes through unchanged.
    let already = SettingsBlock::from_bytes(block86(WRITE_BLOCK));
    assert_eq!(already.write_bytes(), block86(WRITE_BLOCK));

    // The captured baseline read block produces 03 at bytes 61, 62, 70, 71
    // and identical other bytes on the wire, including after sleep/debounce edits.
    let mut edited = read.clone();
    edited.set_debounce(Debounce::Ms12);
    edited.set_sleep_minutes(SleepField::BtLevel1, 15).unwrap();
    let w = edited.write_bytes();
    assert_eq!((w[61], w[62], w[70], w[71]), (0x03, 0x03, 0x03, 0x03));
    assert_only_changed(edited.as_bytes(), &w, &[61, 62, 70, 71]);
    assert_eq!((w[81], w[77]), (Debounce::Ms12.code(), 15));
}

#[test]
fn write_bytes_preserves_every_other_unknown_byte() {
    let mut raw = [0u8; 86];
    for (i, b) in raw.iter_mut().enumerate() {
        *b = (i as u8).wrapping_mul(37).wrapping_add(11);
    }
    let b = SettingsBlock::from_bytes(raw);
    let w = b.write_bytes();
    assert_only_changed(&raw, &w, &[61, 62, 70, 71]);
    assert_eq!((w[61], w[62], w[70], w[71]), (0x03, 0x03, 0x03, 0x03));
    assert_eq!(b.as_bytes(), &raw);
}

#[test]
fn read_modify_write_changes_only_the_dpi_field_of_the_target_preset() {
    let mut b = SettingsBlock::from_bytes(block86(READ_BLOCK));
    b.set_preset_dpi(1, 750).unwrap(); // Dpi2: 800 -> 750
    let after = *b.as_bytes();
    assert_only_changed(&block86(READ_BLOCK), &after, &[25, 26]);
    assert_eq!((after[25], after[26]), (0x0E, 0x0E));
    let p = b.preset(1).unwrap();
    assert_eq!(p.dpi, Some(750));
    assert_eq!(p.dpi_encoded, 0x0E0E);
    // Second u16 (StageDPIY) is left untouched.
    assert_eq!(p.second_raw, 800);
    assert_eq!(&after[27..29], &[0x20, 0x03]);

    // What goes on the wire differs from the read block only at DPI bytes and
    // the write-template bytes.
    let w = b.write_bytes();
    assert_only_changed(&block86(READ_BLOCK), &w, &[25, 26, 61, 62, 70, 71]);
    let p = SettingsBlock::from_bytes(w).preset(1).unwrap();
    assert_eq!(p.dpi, Some(750));
    assert_eq!(p.second_raw, 800);
}

#[test]
fn dpi_table_is_encoded_and_decoded_exactly_as_confirmed() {
    let table: &[(u32, u16)] = &[
        (400, 0x0707),
        (750, 0x0E0E),
        (800, 0x0F0F),
        (1200, 0x1717),
        (1600, 0x1F1F),
        (2000, 0x2727),
        (2400, 0x2F2F),
        (4000, 0x4F4F),
        (4050, 0x5050),
    ];
    for &(dpi, encoded) in table {
        assert_eq!(encode_dpi(dpi), Ok(encoded), "encode {dpi}");
        assert_eq!(decode_dpi(encoded), Some(dpi), "decode {encoded:#06x}");
        // On the wire the two bytes are identical.
        let bytes = encoded.to_le_bytes();
        assert_eq!(bytes[0], bytes[1]);
        assert_eq!(bytes[0] as u32, dpi / 50 - 1);
    }
}

#[test]
fn dpi_decode_rejects_values_whose_bytes_differ() {
    assert_eq!(decode_dpi(0x0708), None);
    assert_eq!(decode_dpi(0xFF00), None);
    assert_eq!(decode_dpi(0x0007), None);
    // Both bytes equal is the inverse formula for any k: 50*(k+1).
    assert_eq!(decode_dpi(0x0101), Some(100));
    assert_eq!(decode_dpi(0x0000), Some(50));
    assert_eq!(decode_dpi(0xFFFF), Some(12800));
}

#[test]
fn strict_dpi_write_rejects_unverified_and_invalid_values_without_mutating() {
    let original = SettingsBlock::from_bytes(block86(READ_BLOCK));
    let before = *original.as_bytes();

    let cases: &[(u32, DpiError)] = &[
        (425, DpiError::NotMultipleOf50(425)),
        (399, DpiError::NotMultipleOf50(399)),
        (0, DpiError::OutOfRange(0)),
        (20000, DpiError::OutOfRange(20000)),
        (350, DpiError::Unverified(350)),
        (4100, DpiError::Unverified(4100)),
        (6400, DpiError::Unverified(6400)),
        (10000, DpiError::Unverified(10000)),
    ];
    for &(dpi, ref err) in cases {
        let mut b = original.clone();
        assert_eq!(b.set_preset_dpi(2, dpi), Err(SettingsError::Dpi(err.clone())), "dpi {dpi}");
        assert_unchanged(&before, b.as_bytes());
    }

    let mut b = original.clone();
    assert_eq!(b.set_preset_dpi(5, 800), Err(SettingsError::InvalidPresetIndex(5)));
    assert_unchanged(&before, b.as_bytes());
}

#[test]
fn experimental_dpi_write_allows_the_formula_range_only() {
    let base = SettingsBlock::from_bytes(block86(READ_BLOCK));
    let mut b = base.clone();
    b.set_preset_dpi_unverified(0, 6400).unwrap();
    assert_eq!((b.as_bytes()[16], b.as_bytes()[17]), (0x7F, 0x7F));
    assert_only_changed(base.as_bytes(), b.as_bytes(), &[16, 17]);
    assert_eq!(b.preset(0).unwrap().dpi, Some(6400));

    b.set_preset_dpi_unverified(0, 10000).unwrap();
    assert_eq!((b.as_bytes()[16], b.as_bytes()[17]), (0xC7, 0xC7));

    b.set_preset_dpi_unverified(0, 12800).unwrap();
    assert_eq!((b.as_bytes()[16], b.as_bytes()[17]), (0xFF, 0xFF));

    for &(dpi, ref err) in &[
        (12850u32, DpiError::OutOfRange(12850)),
        (0u32, DpiError::OutOfRange(0)),
        (425u32, DpiError::NotMultipleOf50(425)),
    ] {
        let mut c = base.clone();
        assert_eq!(c.set_preset_dpi_unverified(0, dpi), Err(SettingsError::Dpi(err.clone())));
        assert_unchanged(base.as_bytes(), c.as_bytes());
    }

    // Confirmed values also work through the experimental setter.
    let mut c = base.clone();
    c.set_preset_dpi_unverified(1, 750).unwrap();
    assert_eq!((c.as_bytes()[25], c.as_bytes()[26]), (0x0E, 0x0E));
}

#[test]
fn dpi_setters_only_touch_the_first_value_in_the_record() {
    let base = SettingsBlock::from_bytes(block86(READ_BLOCK));
    for (i, dpi, lo, hi, base_off) in [
        (0usize, 1200u32, 0x17u8, 0x17u8, 16usize),
        (2, 2000, 0x27, 0x27, 34),
        (3, 4050, 0x50, 0x50, 43),
        (4, 400, 0x07, 0x07, 52),
    ] {
        let mut b = base.clone();
        b.set_preset_dpi(i, dpi).unwrap();
        assert_only_changed(base.as_bytes(), b.as_bytes(), &[base_off, base_off + 1]);
        assert_eq!((b.as_bytes()[base_off], b.as_bytes()[base_off + 1]), (lo, hi));
        // Second u16 at record+4 stays what it was.
        let before = base.preset(i).unwrap().second_raw;
        assert_eq!(b.preset(i).unwrap().second_raw, before);
    }
}

#[test]
fn preset_second_value_is_read_as_plain_little_endian_number() {
    let b = SettingsBlock::from_bytes(block86(READ_BLOCK));
    let seconds: Vec<u16> = (0..5).map(|i| b.preset(i).unwrap().second_raw).collect();
    assert_eq!(seconds, vec![400, 800, 1600, 3200, 6400]);
}

#[test]
fn polling_byte_decode_set_and_unknown_codes() {
    assert_eq!(PollingRate::Hz500.code(), 0x02);
    assert_eq!(PollingRate::Hz1000.code(), 0x03);
    assert_eq!(PollingRate::Hz500.hz(), 500);
    assert_eq!(PollingRate::Hz1000.hz(), 1000);
    assert_eq!(PollingRate::from_code(0x02), Some(PollingRate::Hz500));
    assert_eq!(PollingRate::from_code(0x03), Some(PollingRate::Hz1000));
    assert_eq!(PollingRate::from_code(0x01), Some(PollingRate::Hz250));
    assert_eq!(PollingRate::from_code(0x00), Some(PollingRate::Hz125));
    assert_eq!(PollingRate::from_code(0x04), None);

    let base = SettingsBlock::from_bytes(block86(READ_BLOCK));
    let mut b = base.clone();
    b.set_polling(PollingRate::Hz1000);
    assert_only_changed(base.as_bytes(), b.as_bytes(), &[11]);
    assert_eq!(b.as_bytes()[11], 0x03);
    assert_eq!(b.polling(), Some(PollingRate::Hz1000));
    b.set_polling(PollingRate::Hz500);
    assert_eq!(b.as_bytes(), base.as_bytes());

    // An unknown polling code is reported as None and preserved.
    let mut raw = *base.as_bytes();
    raw[11] = 0x04;
    let unknown = SettingsBlock::from_bytes(raw);
    assert_eq!(unknown.polling_raw(), 0x04);
    assert_eq!(unknown.polling(), None);
    let mut fixed = unknown.clone();
    fixed.set_polling(PollingRate::Hz500);
    assert_only_changed(&raw, fixed.as_bytes(), &[11]);
    assert_eq!(fixed.as_bytes()[11], 0x02);
}

#[test]
fn active_preset_read_set_and_bounds() {
    let base = SettingsBlock::from_bytes(block86(READ_BLOCK));
    assert_eq!(base.active_preset_index(), 2);

    for idx in 0u8..=4 {
        let mut b = base.clone();
        b.set_active_preset(idx).unwrap();
        assert_only_changed(base.as_bytes(), b.as_bytes(), &[12]);
        assert_eq!(b.as_bytes()[12], idx);
        assert_eq!(b.active_preset_index(), idx);
    }
    for bad in [5u8, 6, 0xFF] {
        let mut b = base.clone();
        assert_eq!(b.set_active_preset(bad), Err(SettingsError::InvalidActivePreset(bad)));
        assert_unchanged(base.as_bytes(), b.as_bytes());
    }
}

#[test]
fn preset_enable_flags_set_only_their_own_byte() {
    let base = SettingsBlock::from_bytes(block86(READ_BLOCK));
    for (i, abs) in [14usize, 23, 32, 41, 50].iter().enumerate() {
        let mut b = base.clone();
        b.set_preset_enabled(i, false).unwrap();
        assert_only_changed(base.as_bytes(), b.as_bytes(), &[*abs]);
        assert_eq!(b.as_bytes()[*abs], 0x00);
        let p = b.preset(i).unwrap();
        assert!(!p.is_enabled());
        assert_eq!(p.enabled_raw, 0);

        let mut b2 = b.clone();
        b2.set_preset_enabled(i, true).unwrap();
        assert_eq!(b2.as_bytes(), base.as_bytes());
        assert!(b2.preset(i).unwrap().is_enabled());
    }
    let mut b = base.clone();
    assert_eq!(b.set_preset_enabled(5, false), Err(SettingsError::InvalidPresetIndex(5)));
    assert_unchanged(base.as_bytes(), b.as_bytes());
}

#[test]
fn rgb_read_and_experimental_set_only_touch_three_bytes() {
    let base = SettingsBlock::from_bytes(block86(READ_BLOCK));
    let colours: Vec<[u8; 3]> = (0..5).map(|i| base.preset(i).unwrap().rgb).collect();
    assert_eq!(
        colours,
        vec![[0xFF, 0x00, 0x00], [0x00, 0x00, 0xFF], [0x00, 0xFF, 0x00], [0x00, 0xFF, 0xFF], [0xFF, 0x00, 0xFF]]
    );

    for (i, abs) in [20usize, 29, 38, 47, 56].iter().enumerate() {
        let mut b = base.clone();
        b.set_preset_rgb(i, [0x12, 0x34, 0x56]).unwrap();
        assert_only_changed(base.as_bytes(), b.as_bytes(), &[*abs, *abs + 1, *abs + 2]);
        assert_eq!(&b.as_bytes()[*abs..*abs + 3], &[0x12, 0x34, 0x56]);
        assert_eq!(b.preset(i).unwrap().rgb, [0x12, 0x34, 0x56]);
        // DPI and second values are untouched by an RGB change.
        assert_eq!(b.preset(i).unwrap().dpi, base.preset(i).unwrap().dpi);
        assert_eq!(b.preset(i).unwrap().second_raw, base.preset(i).unwrap().second_raw);
    }
    let mut b = base.clone();
    assert_eq!(b.set_preset_rgb(5, [1, 2, 3]), Err(SettingsError::InvalidPresetIndex(5)));
    assert_unchanged(base.as_bytes(), b.as_bytes());
}

#[test]
fn nonstandard_preset_bytes_are_reported_verbatim_and_preserved() {
    let mut raw = block86(READ_BLOCK);
    raw[14] = 0x00; // disabled
    raw[15] = 0x55; // unknown constant byte, must be preserved
    raw[16] = 0x01; // non-matching DPI bytes: not a valid encoding
    raw[17] = 0x02;
    raw[21] = 0x77; // custom RGB byte, preserved
    let b = SettingsBlock::from_bytes(raw);
    let p = b.preset(0).unwrap();
    assert!(!p.is_enabled());
    assert_eq!(p.enabled_raw, 0x00);
    assert_eq!(p.dpi_encoded, 0x0201);
    assert_eq!(p.dpi, None);
    assert_eq!(p.second_raw, 400);
    assert_eq!(p.rgb, [0xFF, 0x77, 0x00]);
    assert_eq!(b.as_bytes(), &raw);

    // Changing some *other* field keeps all nonstandard bytes verbatim.
    let mut edited = b.clone();
    edited.set_polling(PollingRate::Hz1000);
    assert_only_changed(&raw, edited.as_bytes(), &[11]);
    assert_eq!(edited.write_bytes()[15], 0x55);
    assert_eq!(edited.write_bytes()[21], 0x77);

    // Non-0/1 enable code: reported raw, not treated as enabled.
    raw[14] = 0x02;
    let p = SettingsBlock::from_bytes(raw).preset(0).unwrap();
    assert_eq!(p.enabled_raw, 2);
    assert!(!p.is_enabled());
}

/// Spec table: field, byte offset, label, full UI option list, captured options.
fn sleep_table() -> [(SleepField, usize, &'static str, &'static [u8], &'static [u8]); 4] {
    [
        (SleepField::BtLevel1, 77, "Bluetooth Level 1", &[1, 2, 3, 5, 10, 15], &[3, 5, 10, 15]),
        (SleepField::BtLevel2, 78, "Bluetooth Level 2", &[1, 2, 3, 5, 10, 15, 30], &[10, 15, 30]),
        (SleepField::G24Level1, 79, "2.4G Level 1", &[1, 2, 3, 5, 10, 15], &[3, 5]),
        (SleepField::G24Level2, 80, "2.4G Level 2", &[1, 2, 3, 5, 10, 15, 30], &[10, 15]),
    ]
}

#[test]
fn polling_rates_round_trip_four_codes_and_unknown_is_none() {
    let table: [(PollingRate, u8, u16); 4] = [
        (PollingRate::Hz125, 0x00, 125),
        (PollingRate::Hz250, 0x01, 250),
        (PollingRate::Hz500, 0x02, 500),
        (PollingRate::Hz1000, 0x03, 1000),
    ];
    for &(rate, code, hz) in &table {
        assert_eq!(rate.code(), code, "{rate:?}");
        assert_eq!(rate.hz(), hz, "{rate:?}");
        assert_eq!(PollingRate::from_code(code), Some(rate), "code {code:#04x}");
    }
    for unknown in [0x04u8, 0x05, 0x7F, 0xFE, 0xFF] {
        assert_eq!(PollingRate::from_code(unknown), None, "code {unknown:#04x}");
    }

    let base = SettingsBlock::from_bytes(block86(READ_BLOCK));
    for &(rate, code, _) in &table {
        let mut b = base.clone();
        b.set_polling(rate);
        assert_only_changed(base.as_bytes(), b.as_bytes(), &[11]);
        assert_eq!(b.polling_raw(), code);
        assert_eq!(b.as_bytes()[11], code);
        assert_eq!(b.polling(), Some(rate));
    }
}

#[test]
fn debounce_round_trips_and_set_changes_only_byte_81() {
    let table: [(Debounce, u8, u16); 3] = [
        (Debounce::Ms6, 0x00, 6),
        (Debounce::Ms8, 0x01, 8),
        (Debounce::Ms12, 0x02, 12),
    ];
    for &(d, code, ms) in &table {
        assert_eq!(d.code(), code);
        assert_eq!(d.ms(), ms);
        assert_eq!(Debounce::from_code(code), Some(d));
    }
    for unknown in [0x03u8, 0x04, 0x7F, 0xFF] {
        assert_eq!(Debounce::from_code(unknown), None, "code {unknown:#04x}");
    }

    let base = SettingsBlock::from_bytes(block86(READ_BLOCK));
    assert_eq!(base.debounce_raw(), 0x01);
    assert_eq!(base.debounce(), Some(Debounce::Ms8));

    for &(d, code, _) in &table {
        let mut b = base.clone();
        b.set_debounce(d);
        assert_only_changed(base.as_bytes(), b.as_bytes(), &[81]);
        assert_eq!(b.as_bytes()[81], code);
        assert_eq!(b.debounce_raw(), code);
        assert_eq!(b.debounce(), Some(d));
    }
}

#[test]
fn unknown_debounce_raw_is_preserved_until_explicitly_replaced() {
    let mut raw = block86(READ_BLOCK);
    raw[81] = 0x07;
    let b = SettingsBlock::from_bytes(raw);
    assert_eq!(b.debounce_raw(), 0x07);
    assert_eq!(b.debounce(), None);

    // Edits to other fields keep the unknown debounce byte verbatim.
    let mut edited = b.clone();
    edited.set_polling(PollingRate::Hz125);
    edited.set_sleep_minutes(SleepField::BtLevel1, 15).unwrap();
    edited.set_preset_dpi(0, 750).unwrap();
    assert_only_changed(&raw, edited.as_bytes(), &[11, 16, 17, 77]);
    assert_eq!(edited.as_bytes()[81], 0x07);
    assert_eq!(edited.debounce_raw(), 0x07);
    assert_eq!(edited.debounce(), None);
    let w = edited.write_bytes();
    assert_eq!(w[81], 0x07);
    assert_only_changed(edited.as_bytes(), &w, &[61, 62, 70, 71]);

    // Explicit replacement changes only byte 81.
    let mut fixed = edited.clone();
    fixed.set_debounce(Debounce::Ms12);
    assert_only_changed(edited.as_bytes(), fixed.as_bytes(), &[81]);
    assert_eq!(fixed.as_bytes()[81], 0x02);
    assert_eq!(fixed.debounce(), Some(Debounce::Ms12));
}

#[test]
fn sleep_fields_map_to_bytes_77_through_80_and_preserve_other_bytes() {
    assert_eq!(SLEEP_BT_L1_OFFSET, 77);
    assert_eq!(SLEEP_BT_L2_OFFSET, 78);
    assert_eq!(SLEEP_G24_L1_OFFSET, 79);
    assert_eq!(SLEEP_G24_L2_OFFSET, 80);
    assert_eq!(DEBOUNCE_OFFSET, 81);
    assert_eq!(
        SleepField::ALL,
        [SleepField::BtLevel1, SleepField::BtLevel2, SleepField::G24Level1, SleepField::G24Level2]
    );

    let table = sleep_table();
    for (i, &(field, offset, label, options, _)) in table.iter().enumerate() {
        assert_eq!(SleepField::ALL[i], field);
        assert_eq!(field.offset(), offset, "{field:?}");
        assert_eq!(field.label(), label, "{field:?}");
        let listed: Vec<u8> = sleep_options(field).iter().map(|o| o.minutes).collect();
        assert_eq!(listed, options, "{field:?}");

        let base = SettingsBlock::from_bytes(block86(READ_BLOCK));
        for &minutes in options {
            let mut b = base.clone();
            b.set_sleep_minutes_unverified(field, minutes).unwrap();
            assert_only_changed(base.as_bytes(), b.as_bytes(), &[offset]);
            assert_eq!(b.as_bytes()[offset], minutes);
            assert_eq!(b.sleep_minutes(field), minutes);
            // The in-memory read block keeps 61-62, 70-71 as read (00 here).
            assert_eq!(
                (b.as_bytes()[61], b.as_bytes()[62], b.as_bytes()[70], b.as_bytes()[71]),
                (0x00, 0x00, 0x00, 0x00)
            );
            // On the wire only those four template bytes may change.
            let w = b.write_bytes();
            assert_only_changed(b.as_bytes(), &w, &[61, 62, 70, 71]);
            assert_eq!((w[61], w[62], w[70], w[71]), (0x03, 0x03, 0x03, 0x03));
            assert_eq!(w[offset], minutes);
            for &unlisted in &[59usize, 60, 63, 64, 65, 66, 67, 68, 69, 72, 73, 74, 75, 76, 82, 83, 84, 85] {
                assert_eq!(b.as_bytes()[unlisted], base.as_bytes()[unlisted], "{field:?} byte {unlisted}");
            }
        }
    }
}

#[test]
fn sleep_setters_accept_only_captured_or_original_options() {
    for &(field, offset, _, options, confirmed) in &sleep_table() {
        let base = SettingsBlock::from_bytes(block86(READ_BLOCK));
        let opts = sleep_options(field);
        assert_eq!(opts.len(), options.len(), "{field:?}");
        for (opt, &minutes) in opts.iter().zip(options.iter()) {
            assert_eq!(opt.minutes, minutes, "{field:?}");
            assert_eq!(opt.confirmed, confirmed.contains(&minutes), "{field:?} {minutes} min");
        }

        // Confirmed options succeed through the verified setter.
        for &minutes in confirmed {
            let mut b = base.clone();
            assert_eq!(b.set_sleep_minutes(field, minutes), Ok(()), "{field:?} {minutes}");
            assert_only_changed(base.as_bytes(), b.as_bytes(), &[offset]);
            assert_eq!(b.as_bytes()[offset], minutes);
            assert_eq!(b.sleep_minutes(field), minutes);
        }

        // Uncaptured but listed options are rejected without mutating.
        for &minutes in options {
            if confirmed.contains(&minutes) {
                continue;
            }
            let mut b = base.clone();
            let err = SettingsError::Sleep(SleepError::NotCaptured { field, minutes });
            assert_eq!(b.set_sleep_minutes(field, minutes), Err(err), "{field:?} {minutes}");
            assert_unchanged(base.as_bytes(), b.as_bytes());
        }

        // The unverified setter accepts every listed option in the field.
        for &minutes in options {
            let mut b = base.clone();
            assert_eq!(b.set_sleep_minutes_unverified(field, minutes), Ok(()), "{field:?} {minutes}");
            assert_only_changed(base.as_bytes(), b.as_bytes(), &[offset]);
            assert_eq!(b.as_bytes()[offset], minutes);
            assert_eq!(b.sleep_minutes(field), minutes);
        }

        // Values outside the field's option list are rejected by both setters.
        for bad in [0u8, 4, 99, 255] {
            let mut b = base.clone();
            let err = SettingsError::Sleep(SleepError::NotAnOption { field, minutes: bad });
            assert_eq!(b.set_sleep_minutes(field, bad), Err(err.clone()), "{field:?} {bad}");
            assert_unchanged(base.as_bytes(), b.as_bytes());
            assert_eq!(b.set_sleep_minutes_unverified(field, bad), Err(err), "{field:?} {bad}");
            assert_unchanged(base.as_bytes(), b.as_bytes());
        }
    }

    // From<SleepError> for SettingsError.
    let err: SettingsError = SleepError::NotAnOption { field: SleepField::G24Level1, minutes: 4 }.into();
    assert_eq!(err, SettingsError::Sleep(SleepError::NotAnOption { field: SleepField::G24Level1, minutes: 4 }));
}

#[test]
fn sleep_unlisted_raw_value_is_preserved_until_replaced() {
    let mut raw = block86(READ_BLOCK);
    raw[SLEEP_BT_L1_OFFSET] = 0x07;
    raw[SLEEP_G24_L2_OFFSET] = 0x07;
    let b = SettingsBlock::from_bytes(raw);
    assert_eq!(b.sleep_minutes(SleepField::BtLevel1), 7);
    assert_eq!(b.sleep_minutes(SleepField::G24Level2), 7);

    // Replacing another sleep field leaves the unlisted values verbatim.
    let mut edited = b.clone();
    edited.set_sleep_minutes(SleepField::BtLevel2, 30).unwrap();
    assert_only_changed(&raw, edited.as_bytes(), &[SLEEP_BT_L2_OFFSET]);
    assert_eq!(edited.as_bytes()[SLEEP_BT_L1_OFFSET], 0x07);
    assert_eq!(edited.as_bytes()[SLEEP_G24_L2_OFFSET], 0x07);
    assert_eq!(edited.sleep_minutes(SleepField::BtLevel1), 7);
    assert_eq!(edited.sleep_minutes(SleepField::G24Level2), 7);
    let w = edited.write_bytes();
    assert_only_changed(edited.as_bytes(), &w, &[61, 62, 70, 71]);
    assert_eq!((w[SLEEP_BT_L1_OFFSET], w[SLEEP_G24_L2_OFFSET]), (0x07, 0x07));

    // Explicitly setting each field changes only that byte.
    let mut fixed_bt = edited.clone();
    fixed_bt.set_sleep_minutes(SleepField::BtLevel1, 15).unwrap();
    assert_only_changed(edited.as_bytes(), fixed_bt.as_bytes(), &[SLEEP_BT_L1_OFFSET]);
    assert_eq!(fixed_bt.as_bytes()[SLEEP_BT_L1_OFFSET], 15);
    assert_eq!(fixed_bt.sleep_minutes(SleepField::BtLevel1), 15);
    assert_eq!(fixed_bt.as_bytes()[SLEEP_G24_L2_OFFSET], 0x07);
    assert_eq!(fixed_bt.sleep_minutes(SleepField::G24Level2), 7);

    let mut fixed_g24 = edited.clone();
    fixed_g24.set_sleep_minutes(SleepField::G24Level2, 10).unwrap();
    assert_only_changed(edited.as_bytes(), fixed_g24.as_bytes(), &[SLEEP_G24_L2_OFFSET]);
    assert_eq!(fixed_g24.as_bytes()[SLEEP_G24_L2_OFFSET], 10);
    assert_eq!(fixed_g24.sleep_minutes(SleepField::G24Level2), 10);
    assert_eq!(fixed_g24.as_bytes()[SLEEP_BT_L1_OFFSET], 0x07);
    assert_eq!(fixed_g24.sleep_minutes(SleepField::BtLevel1), 7);
}
