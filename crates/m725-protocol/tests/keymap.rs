//! 126-byte key-map block: 42 x 3-byte records, code encoding, read-modify-write
//! preservation, and the typed action codec with confirmed / live-tested /
//! experimental evidence levels. Reference: PROTOCOL.md section 5.2.

use m725_protocol::*;
use std::collections::HashSet;

fn hex(s: &str) -> Vec<u8> {
    let s: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    assert!(s.len() % 2 == 0);
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

/// Launch-read key map from 01_app_launch (op07 replies 56@0 + 56@56 + 14@112).
fn read_block() -> [u8; 126] {
    let mut v = hex("100100100400100200101000100800130300A03000A03100");
    v.resize(126, 0);
    v.try_into().unwrap()
}

/// Captured write block from 08_button_map (record 3 = DPI Cycle).
fn write_block() -> [u8; 126] {
    let mut v = hex("100100100400100200130300100800130300A03000A03100");
    v.resize(126, 0);
    v.try_into().unwrap()
}

#[test]
fn launch_block_decodes_all_42_records() {
    let km = KeyMapBlock::from_bytes(read_block());
    assert_eq!(km.as_bytes(), &read_block());
    let expected: [u32; 8] = [
        0x100100, 0x100400, 0x100200, 0x101000, 0x100800, 0x130300, 0xA03000, 0xA03100,
    ];
    for i in 0..8 {
        assert_eq!(km.code(i), Ok(expected[i]), "record {i}");
    }
    for i in 8..42 {
        assert_eq!(km.code(i), Ok(0), "record {i}");
    }
    assert_eq!(km.code(42), Err(KeyMapError::InvalidRecordIndex(42)));
    assert_eq!(km.codes()[..8], expected);
    assert!(km.codes()[8..].iter().all(|&c| c == 0));
}

#[test]
fn code_encoding_is_three_bytes_most_significant_first() {
    assert_eq!(decode_key_code([0x10, 0x01, 0x00]), 0x100100);
    assert_eq!(decode_key_code([0x13, 0x03, 0x00]), 0x130300);
    assert_eq!(decode_key_code([0x10, 0x10, 0x00]), 0x101000);
    assert_eq!(decode_key_code([0xA0, 0x31, 0x00]), 0xA03100);
    assert_eq!(decode_key_code([0xFF, 0xFF, 0xFF]), 0xFFFFFF);

    assert_eq!(encode_key_code(0x100100), Ok([0x10, 0x01, 0x00]));
    assert_eq!(encode_key_code(0x130300), Ok([0x13, 0x03, 0x00]));
    assert_eq!(encode_key_code(0x101000), Ok([0x10, 0x10, 0x00]));
    assert_eq!(encode_key_code(0xA03100), Ok([0xA0, 0x31, 0x00]));
    assert_eq!(encode_key_code(0x00ABCD), Ok([0x00, 0xAB, 0xCD]));
    assert_eq!(encode_key_code(0), Ok([0, 0, 0]));
    assert_eq!(encode_key_code(0xFFFFFF), Ok([0xFF, 0xFF, 0xFF]));
    assert_eq!(encode_key_code(0x1_000000), Err(KeyMapError::CodeOutOfRange(0x1_000000)));
}

#[test]
fn setting_record_3_to_dpi_cycle_reproduces_the_captured_write_block() {
    let original = read_block();
    let mut km = KeyMapBlock::from_bytes(original);
    km.set_code(3, 0x130300).unwrap();
    assert_eq!(km.as_bytes(), &write_block());
    // Only the bytes of record 3 that actually differ changed (byte 11 stays 00).
    let changed: Vec<usize> = (0..126).filter(|&i| original[i] != km.as_bytes()[i]).collect();
    assert_eq!(changed, vec![9, 10]);
    assert_eq!(&km.as_bytes()[9..12], &[0x13, 0x03, 0x00]);
    assert_eq!(km.code(3), Ok(0x130300));
    assert_eq!(km.code(5), Ok(0x130300), "record 5 already was DPI Cycle");

    // Setting it back to Forward reproduces the launch block.
    km.set_code(3, 0x101000).unwrap();
    assert_eq!(km.as_bytes(), &original);
}

#[test]
fn setting_each_record_changes_only_its_three_bytes() {
    let base = read_block();
    for index in 0..42usize {
        let mut km = KeyMapBlock::from_bytes(base);
        let new_code = 0x120000 | ((index as u32) << 8) | 0x42;
        km.set_code(index, new_code).unwrap();
        let allowed = [3 * index, 3 * index + 1, 3 * index + 2];
        for i in 0..126 {
            if !allowed.contains(&i) {
                assert_eq!(km.as_bytes()[i], base[i], "index {index}, byte {i}");
            }
        }
        assert_eq!(km.code(index), Ok(new_code));
    }
}

#[test]
fn invalid_index_or_code_is_rejected_without_mutating() {
    let base = read_block();
    let mut km = KeyMapBlock::from_bytes(base);
    assert_eq!(km.set_code(42, 0x100100), Err(KeyMapError::InvalidRecordIndex(42)));
    assert_eq!(km.set_code(usize::MAX, 0x100100), Err(KeyMapError::InvalidRecordIndex(usize::MAX)));
    assert_eq!(km.set_code(3, 0x1_000000), Err(KeyMapError::CodeOutOfRange(0x1_000000)));
    assert_eq!(km.set_code(3, u32::MAX), Err(KeyMapError::CodeOutOfRange(u32::MAX)));
    assert_eq!(km.as_bytes(), &base);
}

#[test]
fn unknown_bytes_in_other_records_are_preserved_verbatim() {
    let mut raw = [0u8; 126];
    for (i, b) in raw.iter_mut().enumerate() {
        *b = (i as u8).wrapping_mul(29).wrapping_add(5);
    }
    let mut km = KeyMapBlock::from_bytes(raw);
    km.set_code(7, 0x100800).unwrap();
    for i in 0..126 {
        if !(21..24).contains(&i) {
            assert_eq!(km.as_bytes()[i], raw[i], "byte {i}");
        }
    }
    assert_eq!(&km.as_bytes()[21..24], &[0x10, 0x08, 0x00]);
    assert_eq!(km.code(7), Ok(0x100800));
}

#[test]
fn fixed_action_names_displays_and_legacy_lookup_agree() {
    use FixedAction::*;
    let expected: [(FixedAction, &str, &str); 40] = [
        (LeftClick, "left-click", "Left click"),
        (MiddleClick, "middle-click", "Middle click"),
        (RightClick, "right-click", "Right click"),
        (Back, "back", "Back"),
        (Forward, "forward", "Forward"),
        (DpiPlus, "dpi-plus", "DPI +"),
        (DpiMinus, "dpi-minus", "DPI -"),
        (DpiCycle, "dpi-cycle", "DPI Cycle"),
        (OpenPlayer, "open-player", "Open Player"),
        (PlayPause, "play-pause", "Play/Pause"),
        (Stop, "stop", "Stop"),
        (PreTrack, "pre-track", "Pre Track"),
        (NextTrack, "next-track", "Next Track"),
        (VolumeMinus, "volume-minus", "Volume -"),
        (VolumePlus, "volume-plus", "Volume +"),
        (Mute, "mute", "Mute"),
        (WwwHome, "www-home", "WWW Home"),
        (WwwRefresh, "www-refresh", "WWW Refresh"),
        (WwwStop, "www-stop", "WWW Stop"),
        (WwwBack, "www-back", "WWW Back"),
        (WwwForward, "www-forward", "WWW Forward"),
        (WwwFavorites, "www-favorites", "WWW Favorites"),
        (WwwSearch, "www-search", "WWW Search"),
        (MyComputer, "my-computer", "My Computer"),
        (Calculator, "calculator", "Calculator"),
        (Email, "email", "Email"),
        (Sleep, "sleep", "Sleep"),
        (WakeUp, "wake-up", "Wake Up"),
        (Power, "power", "Power"),
        (Open, "open", "Open"),
        (New, "new", "New"),
        (Undo, "undo", "Undo"),
        (Save, "save", "Save"),
        (Copy, "copy", "Copy"),
        (Cut, "cut", "Cut"),
        (Paste, "paste", "Paste"),
        (Find, "find", "Find"),
        (SelectAll, "select-all", "Select All"),
        (ZoomOut, "zoom-out", "Zoom Out"),
        (ZoomIn, "zoom-in", "Zoom In"),
    ];
    assert_eq!(FixedAction::ALL.len(), expected.len());
    assert_eq!(KNOWN_KEY_CODES.len(), expected.len());
    for (action, name, display) in expected {
        assert_eq!(action.name(), name);
        assert_eq!(action.display(), display);
        let info = key_code_info(action.code()).unwrap();
        assert_eq!(info.code, action.code());
        assert_eq!(info.name, name);
        assert_eq!(info.support, action.support());
        assert_eq!(key_code_by_name(name).unwrap().code, action.code());
    }
    for i in 0..FixedAction::ALL.len() {
        assert_eq!(FixedAction::ALL[i], expected[i].0, "ALL order");
        for j in i + 1..FixedAction::ALL.len() {
            assert_ne!(FixedAction::ALL[i].name(), FixedAction::ALL[j].name());
            assert_ne!(FixedAction::ALL[i].code(), FixedAction::ALL[j].code());
        }
    }
    assert_eq!(
        KNOWN_KEY_CODES.iter().map(|k| k.code).collect::<Vec<_>>(),
        vec![
            0x100100, 0x100400, 0x100200, 0x100800, 0x101000, 0x130100, 0x130200, 0x130300,
            0x308301, 0x30CD00, 0x30B700, 0x30B600, 0x30B500, 0x30EA00, 0x30E900, 0x30E200,
            0x302302, 0x302702, 0x302602, 0x302402, 0x302502, 0x302A02, 0x302102, 0x309401,
            0x309201, 0x308A01, 0x400100, 0x400200, 0x400400, 0x201012, 0x201011, 0x20101D,
            0x201016, 0x201006, 0x20101B, 0x201019, 0x201009, 0x201004, 0x20102D, 0x20102E,
        ]
    );

    // Non-fixed shapes, macros and unknown codes have no legacy fixed-table entry.
    for code in [0x143202, 0x140A03, 0x200004, 0x200105, 0x700000, 0, 0x130400, 0xA03000, 0xFFFFFF] {
        assert!(key_code_info(code).is_none(), "code {code:#08x} should not be in KNOWN_KEY_CODES");
    }
    assert!(key_code_by_name("not-a-key").is_none());
    assert!(key_code_by_name("LEFT-CLICK").is_none(), "names are exact lowercase");
    assert!(key_code_by_name("a").is_none(), "keyboard keys are not fixed-action names");
}

#[test]
fn support_levels_distinguish_confirmed_live_tested_and_experimental() {
    use FixedAction::*;
    // Fixed classification: live-tested mouse buttons, experimental DPI+/- and
    // multimedia entries from the original app tables, experimental Office
    // entries from the original app table, and captured confirmed actions.
    assert_eq!(FixedAction::ALL.len(), 40);
    let experimental = [
        DpiPlus, DpiMinus, OpenPlayer, Stop, PreTrack, NextTrack, VolumeMinus, Mute, WwwHome,
        WwwRefresh, WwwStop, WwwBack, WwwForward, WwwFavorites, WwwSearch, MyComputer,
        Calculator, Email, Open, New, Save, Cut, Paste, Find, SelectAll, ZoomOut, ZoomIn,
    ];
    for action in FixedAction::ALL {
        let expected = if matches!(action, MiddleClick | RightClick | Back) {
            Support::LiveTested
        } else if experimental.contains(action) {
            Support::Experimental
        } else {
            Support::Confirmed
        };
        assert_eq!(action.support(), expected, "{action:?}");
        assert_eq!(action_support(KeyAction::Fixed(*action)), expected, "{action:?}");
    }
    for action in [MiddleClick, RightClick, Back] {
        assert_eq!(action.support(), Support::LiveTested);
    }
    for action in [LeftClick, Forward, DpiCycle, PlayPause, VolumePlus, Sleep, WakeUp, Power, Copy, Undo] {
        assert_eq!(action.support(), Support::Confirmed);
    }
    for action in experimental {
        assert_eq!(action.support(), Support::Experimental);
    }

    // Fire: only the two captured pairs are confirmed; every other pair is experimental.
    assert_eq!(action_support(KeyAction::Fire { interval_ms: 50, count: 2 }), Support::Confirmed);
    assert_eq!(action_support(KeyAction::Fire { interval_ms: 10, count: 3 }), Support::Confirmed);
    for (interval_ms, count) in [(50, 3), (10, 2), (25, 4), (1, 1), (255, 255)] {
        assert_eq!(
            action_support(KeyAction::Fire { interval_ms, count }),
            Support::Experimental,
            "Fire {interval_ms}/{count}"
        );
    }

    // Keyboard: the four captured actions are confirmed.
    let none = KeyboardModifiers::from_bits(0).unwrap();
    let a = keyboard_key_by_name("a").unwrap();
    let b = keyboard_key_by_name("b").unwrap();
    for (modifiers, key, label) in [
        (none, a, "none+A"),
        (KeyboardModifiers::CTRL, b, "Ctrl+B"),
        (KeyboardModifiers::SHIFT, b, "Shift+B"),
        (KeyboardModifiers::ALT, b, "Alt+B"),
    ] {
        assert_eq!(
            action_support(KeyAction::Keyboard { modifiers, key }),
            Support::Confirmed,
            "{label}"
        );
    }
    // Any other key/combo, including any Win combination, is experimental.
    for (modifiers, key, label) in [
        (none, b, "none+B"),
        (KeyboardModifiers::CTRL, a, "Ctrl+A"),
        (KeyboardModifiers::SHIFT, a, "Shift+A"),
        (KeyboardModifiers::ALT, a, "Alt+A"),
        (KeyboardModifiers::WIN, a, "Win+A"),
        (KeyboardModifiers::CTRL.union(KeyboardModifiers::SHIFT), b, "Ctrl+Shift+B"),
        (KeyboardModifiers::CTRL.union(KeyboardModifiers::WIN), b, "Ctrl+Win+B"),
        (KeyboardModifiers::from_bits(0).unwrap(), keyboard_key_by_name("z").unwrap(), "none+Z"),
    ] {
        assert_eq!(
            action_support(KeyAction::Keyboard { modifiers, key }),
            Support::Experimental,
            "{label}"
        );
    }
}

#[test]
fn captured_action_vectors_encode_and_decode_exactly() {
    use FixedAction::*;
    let none = KeyboardModifiers::from_bits(0).unwrap();
    let key = |name| keyboard_key_by_name(name).unwrap();
    let vectors: [(u32, KeyAction, Support); 19] = [
        (0x100100, KeyAction::Fixed(LeftClick), Support::Confirmed),
        (0x100400, KeyAction::Fixed(MiddleClick), Support::LiveTested),
        (0x100200, KeyAction::Fixed(RightClick), Support::LiveTested),
        (0x100800, KeyAction::Fixed(Back), Support::LiveTested),
        (0x101000, KeyAction::Fixed(Forward), Support::Confirmed),
        (0x130300, KeyAction::Fixed(DpiCycle), Support::Confirmed),
        (0x30CD00, KeyAction::Fixed(PlayPause), Support::Confirmed),
        (0x30E900, KeyAction::Fixed(VolumePlus), Support::Confirmed),
        (0x400100, KeyAction::Fixed(Sleep), Support::Confirmed),
        (0x400200, KeyAction::Fixed(WakeUp), Support::Confirmed),
        (0x400400, KeyAction::Fixed(Power), Support::Confirmed),
        (0x201006, KeyAction::Fixed(Copy), Support::Confirmed),
        (0x20101D, KeyAction::Fixed(Undo), Support::Confirmed),
        (0x143202, KeyAction::Fire { interval_ms: 50, count: 2 }, Support::Confirmed),
        (0x140A03, KeyAction::Fire { interval_ms: 10, count: 3 }, Support::Confirmed),
        (0x200004, KeyAction::Keyboard { modifiers: none, key: key("a") }, Support::Confirmed),
        (0x200105, KeyAction::Keyboard { modifiers: KeyboardModifiers::CTRL, key: key("b") }, Support::Confirmed),
        (0x200205, KeyAction::Keyboard { modifiers: KeyboardModifiers::SHIFT, key: key("b") }, Support::Confirmed),
        (0x200405, KeyAction::Keyboard { modifiers: KeyboardModifiers::ALT, key: key("b") }, Support::Confirmed),
    ];
    for (i, (code, action, support)) in vectors.into_iter().enumerate() {
        assert_eq!(encode_key_action(action), Ok(code), "vector {i} {action:?}");
        assert_eq!(decode_key_action(code), Some(action), "vector {i} 0x{code:06X}");
        assert_eq!(action_support(action), support, "vector {i} {action:?}");
        assert_eq!(
            encode_key_code(code),
            Ok([(code >> 16) as u8, (code >> 8) as u8, code as u8]),
            "vector {i} wire bytes"
        );
    }
}

#[test]
fn fire_decode_rejects_zero_and_support_requires_experimental_outside_captured_pairs() {
    for code in [0x140002, 0x143200, 0x140000] {
        assert_eq!(decode_key_action(code), None, "0x{code:06X}");
    }
    assert_eq!(
        encode_key_action(KeyAction::Fire { interval_ms: 0, count: 2 }),
        Err(KeyActionError::FireZeroInterval)
    );
    assert_eq!(
        encode_key_action(KeyAction::Fire { interval_ms: 50, count: 0 }),
        Err(KeyActionError::FireZeroCount)
    );
    assert_eq!(
        encode_key_action(KeyAction::Fire { interval_ms: 0, count: 0 }),
        Err(KeyActionError::FireZeroInterval)
    );

    let custom = KeyAction::Fire { interval_ms: 25, count: 4 };
    assert_eq!(encode_key_action(custom), Ok(0x141904));
    assert_eq!(decode_key_action(0x141904), Some(custom));
    assert_eq!(action_support(custom), Support::Experimental);

    let extremes = KeyAction::Fire { interval_ms: 255, count: 255 };
    assert_eq!(encode_key_action(extremes), Ok(0x14FFFF));
    assert_eq!(decode_key_action(0x14FFFF), Some(extremes));
    assert_eq!(action_support(extremes), Support::Experimental);
}

#[test]
fn keyboard_modifiers_and_hid_usages_round_trip_only_from_curated_table() {
    assert_eq!(KeyboardModifiers::CTRL.bits(), 0x01);
    assert_eq!(KeyboardModifiers::SHIFT.bits(), 0x02);
    assert_eq!(KeyboardModifiers::ALT.bits(), 0x04);
    assert_eq!(KeyboardModifiers::WIN.bits(), 0x08);
    for bits in 0..=0x0Fu8 {
        let modifiers = KeyboardModifiers::from_bits(bits).unwrap();
        assert_eq!(modifiers.bits(), bits);
    }
    for bits in [0x10u8, 0x11, 0x1F, 0x80, 0xFF] {
        assert_eq!(KeyboardModifiers::from_bits(bits), None, "bits {bits:#04x}");
    }

    let ctrl_shift = KeyboardModifiers::CTRL.union(KeyboardModifiers::SHIFT);
    assert_eq!(ctrl_shift.bits(), 0x03);
    assert!(ctrl_shift.contains(KeyboardModifiers::CTRL));
    assert!(ctrl_shift.contains(KeyboardModifiers::SHIFT));
    assert!(!ctrl_shift.contains(KeyboardModifiers::ALT));
    assert!(!ctrl_shift.contains(KeyboardModifiers::WIN));
    assert_eq!(
        KeyboardModifiers::SHIFT.union(KeyboardModifiers::CTRL),
        ctrl_shift,
        "union is commutative"
    );
    assert_eq!(KeyboardModifiers::CTRL.union(KeyboardModifiers::CTRL), KeyboardModifiers::CTRL);
    let all = ctrl_shift
        .union(KeyboardModifiers::ALT)
        .union(KeyboardModifiers::WIN);
    assert_eq!(all.bits(), 0x0F);
    for bit in [KeyboardModifiers::CTRL, KeyboardModifiers::SHIFT, KeyboardModifiers::ALT, KeyboardModifiers::WIN] {
        assert!(all.contains(bit));
    }

    let none = KeyboardModifiers::from_bits(0).unwrap();
    let single = [none, KeyboardModifiers::CTRL, KeyboardModifiers::SHIFT, KeyboardModifiers::ALT, KeyboardModifiers::WIN];
    for key in KEYBOARD_KEYS {
        // Every curated key with no modifier and with each single modifier.
        for modifiers in single {
            let action = KeyAction::Keyboard { modifiers, key: *key };
            let code = encode_key_action(action).unwrap();
            assert_eq!(decode_key_action(code), Some(action), "{} mods {:#04x}", key.name, modifiers.bits());
            assert_eq!(encode_key_code(code).unwrap(), [0x20, modifiers.bits(), key.usage]);
        }
        // Every modifier combination also encodes and decodes.
        for bits in 0..=0x0Fu8 {
            let modifiers = KeyboardModifiers::from_bits(bits).unwrap();
            let action = KeyAction::Keyboard { modifiers, key: *key };
            let code = encode_key_action(action).unwrap();
            assert_eq!(code, 0x200000 | ((bits as u32) << 8) | key.usage as u32);
            assert_eq!(decode_key_action(code), Some(action), "{} mods {bits:#04x}", key.name);
        }
    }

    // Usages outside the curated table are rejected.
    for usage in [0x00u8, 0x01, 0x66, 0xFF] {
        let bogus = KeyboardKey { usage, name: "bogus", label: "Bogus" };
        let action = KeyAction::Keyboard { modifiers: KeyboardModifiers::CTRL, key: bogus };
        assert_eq!(encode_key_action(action), Err(KeyActionError::KeyboardUsage(usage)));
        assert!(keyboard_key_by_usage(usage).is_none());
        assert_eq!(decode_key_action(0x200000 | (0x01 << 8) | usage as u32), None);
    }

    // Modifier order and display examples.
    let a = keyboard_key_by_name("a").unwrap();
    let b = keyboard_key_by_name("b").unwrap();
    let z = keyboard_key_by_name("z").unwrap();
    assert_eq!(action_display(KeyAction::Keyboard { modifiers: none, key: a }), "Keyboard A");
    assert_eq!(
        action_display(KeyAction::Keyboard { modifiers: KeyboardModifiers::CTRL, key: b }),
        "Keyboard Ctrl + B"
    );
    assert_eq!(
        action_display(KeyAction::Keyboard { modifiers: KeyboardModifiers::WIN, key: a }),
        "Keyboard Win + A"
    );
    assert_eq!(
        action_support(KeyAction::Keyboard { modifiers: KeyboardModifiers::WIN, key: a }),
        Support::Experimental
    );
    assert_eq!(
        action_display(KeyAction::Keyboard {
            modifiers: KeyboardModifiers::SHIFT.union(KeyboardModifiers::CTRL),
            key: z,
        }),
        "Keyboard Ctrl + Shift + Z"
    );
    assert_eq!(
        action_display(KeyAction::Keyboard {
            modifiers: all,
            key: a,
        }),
        "Keyboard Ctrl + Shift + Alt + Win + A"
    );
}

#[test]
fn office_marker_is_not_keyboard_and_office_actions_decode() {
    use FixedAction::*;
    // The original app's Office table (11 entries, in its dropdown order).
    let office = [
        (0x12, Open, "open", "Open", Support::Experimental),
        (0x11, New, "new", "New", Support::Experimental),
        (0x1D, Undo, "undo", "Undo", Support::Confirmed),
        (0x16, Save, "save", "Save", Support::Experimental),
        (0x06, Copy, "copy", "Copy", Support::Confirmed),
        (0x1B, Cut, "cut", "Cut", Support::Experimental),
        (0x19, Paste, "paste", "Paste", Support::Experimental),
        (0x09, Find, "find", "Find", Support::Experimental),
        (0x04, SelectAll, "select-all", "Select All", Support::Experimental),
        (0x2D, ZoomOut, "zoom-out", "Zoom Out", Support::Experimental),
        (0x2E, ZoomIn, "zoom-in", "Zoom In", Support::Experimental),
    ];
    for (usage, action, name, display, support) in office {
        let code = 0x201000 | usage as u32;
        assert_eq!(action.code(), code);
        assert_eq!(action.name(), name);
        assert_eq!(action.display(), display);
        assert_eq!(action.support(), support);
        assert_eq!(encode_key_action(KeyAction::Fixed(action)), Ok(code));
        assert_eq!(decode_key_action(code), Some(KeyAction::Fixed(action)));
    }

    for usage in 0u16..=0xFF {
        let code = 0x201000 | usage as u32;
        let decoded = decode_key_action(code);
        assert!(!matches!(decoded, Some(KeyAction::Keyboard { .. })), "0x{code:06X} decoded as keyboard");
        match office.iter().find(|(known, ..)| *known == usage as u8) {
            Some((_, action, ..)) => assert_eq!(decoded, Some(KeyAction::Fixed(*action)), "0x{code:06X}"),
            None => assert_eq!(decoded, None, "0x{code:06X}"),
        }
    }
    // 0x10 is the Office marker, not a keyboard modifier mask.
    assert_eq!(decode_key_action(0x201005), None);
    assert_eq!(
        decode_key_action(0x200105),
        Some(KeyAction::Keyboard {
            modifiers: KeyboardModifiers::CTRL,
            key: keyboard_key_by_name("b").unwrap(),
        })
    );
}

#[test]
fn unknown_and_macro_codes_are_not_rounded_into_actions() {
    for code in [
        0x700000, 0x30CD01, 0x30E901, 0x400300, 0x400000, 0x600000, 0xA03000, 0xA03100, 0xFFFFFF,
        0x130400,
    ] {
        assert_eq!(decode_key_action(code), None, "0x{code:06X}");
    }
    // 0x20 shapes with usages outside the curated table (or bad modifier bytes) stay unknown.
    for code in [0x200000, 0x200001, 0x200066, 0x200086, 0x200100, 0x200166, 0x201000, 0x201032] {
        assert_eq!(decode_key_action(code), None, "0x{code:06X}");
        assert_eq!(decode_key_action(0), None);
    }
}

#[test]
fn keyboard_key_table_covers_the_curated_standard_set() {
    // 79 original keys plus 27 from the original app's full keyboard table
    // (all non-modifier records: number pad, non-US keys, international keys).
    assert_eq!(KEYBOARD_KEYS.len(), 106);
    let mut usages = HashSet::new();
    let mut names = HashSet::new();
    for key in KEYBOARD_KEYS {
        assert!(usages.insert(key.usage), "duplicate usage {:#04x}", key.usage);
        assert!(names.insert(key.name), "duplicate name {}", key.name);
        assert!(!key.label.is_empty(), "empty label for {}", key.name);
        assert_eq!(keyboard_key_by_usage(key.usage), Some(*key));
        assert_eq!(keyboard_key_by_name(key.name), Some(*key));
    }
    // The curated set is HID 0x04..=0x65 plus the international usages and 0x85.
    for usage in (0x04..=0x65)
        .chain([0x85, 0x87, 0x88, 0x89, 0x8A, 0x8B, 0x90, 0x91])
    {
        assert!(usages.contains(&usage), "missing usage {usage:#04x}");
    }
    for usage in [0x00u8, 0x01, 0x02, 0x03, 0x66, 0x84, 0x86, 0x8C, 0x8F, 0x92, 0xFF] {
        assert_eq!(keyboard_key_by_usage(usage), None, "usage {usage:#04x}");
    }
    let new_keys: [(u8, &str, &str); 27] = [
        (0x32, "non-us-hash", "Non-US Hash"),
        (0x54, "num-slash", "Num /"),
        (0x55, "num-asterisk", "Num *"),
        (0x56, "num-minus", "Num -"),
        (0x57, "num-plus", "Num +"),
        (0x58, "num-enter", "Num Enter"),
        (0x59, "num-1", "Num 1"),
        (0x5A, "num-2", "Num 2"),
        (0x5B, "num-3", "Num 3"),
        (0x5C, "num-4", "Num 4"),
        (0x5D, "num-5", "Num 5"),
        (0x5E, "num-6", "Num 6"),
        (0x5F, "num-7", "Num 7"),
        (0x60, "num-8", "Num 8"),
        (0x61, "num-9", "Num 9"),
        (0x62, "num-0", "Num 0"),
        (0x63, "num-decimal", "Decimal"),
        (0x64, "non-us-backslash", "Non-US Backslash"),
        (0x65, "application", "App"),
        (0x85, "keypad-comma", "Keypad Comma"),
        (0x87, "international-1", "International 1"),
        (0x88, "international-2", "International 2"),
        (0x89, "international-3", "International 3"),
        (0x8A, "international-4", "International 4"),
        (0x8B, "international-5", "International 5"),
        (0x90, "lang-1", "LANG 1"),
        (0x91, "lang-2", "LANG 2"),
    ];
    for (usage, name, label) in new_keys {
        let key = keyboard_key_by_name(name).unwrap();
        assert_eq!((key.usage, key.name, key.label), (usage, name, label));
        // Every previously uncaptured key is experimental until captured.
        assert_eq!(
            action_support(KeyAction::Keyboard {
                modifiers: KeyboardModifiers::from_bits(0).unwrap(),
                key,
            }),
            Support::Experimental,
            "{name}"
        );
        assert_eq!(decode_key_action(encode_key_action(KeyAction::Keyboard {
            modifiers: KeyboardModifiers::from_bits(0).unwrap(),
            key,
        }).unwrap()), Some(KeyAction::Keyboard {
            modifiers: KeyboardModifiers::from_bits(0).unwrap(),
            key,
        }));
    }

    // Spot-check boundaries and representative labels.
    let a = keyboard_key_by_name("a").unwrap();
    assert_eq!((a.usage, a.label), (0x04, "A"));
    let z = keyboard_key_by_name("z").unwrap();
    assert_eq!((z.usage, z.label), (0x1D, "Z"));
    let zero = keyboard_key_by_name("0").unwrap();
    assert_eq!((zero.usage, zero.label), (0x27, "0"));
    let nine = keyboard_key_by_name("9").unwrap();
    assert_eq!((nine.usage, nine.label), (0x26, "9"));
    let f12 = keyboard_key_by_name("f12").unwrap();
    assert_eq!((f12.usage, f12.label), (0x45, "F12"));
    let num_lock = keyboard_key_by_name("num-lock").unwrap();
    assert_eq!((num_lock.usage, num_lock.label), (0x53, "Num Lock"));
    assert_eq!(keyboard_key_by_usage(0x53), Some(num_lock));
    assert_eq!(keyboard_key_by_name("left").unwrap().label, "Left Arrow");
    assert_eq!(keyboard_key_by_name("page-up").unwrap().label, "Page Up");
    assert_eq!(keyboard_key_by_name("caps-lock").unwrap().label, "Caps Lock");
    assert_eq!(keyboard_key_by_name("enter").unwrap().usage, 0x28);

    // Names are exact lowercase CLI identifiers.
    assert_eq!(keyboard_key_by_name("A"), None);
    assert_eq!(keyboard_key_by_name("LEFT"), None);
    assert_eq!(keyboard_key_by_name("not-a-key"), None);
    assert_eq!(keyboard_key_by_name(""), None);
}
