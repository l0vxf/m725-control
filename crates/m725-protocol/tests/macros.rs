//! Macro list payload and macro reference codec tests, pinned to the
//! 2026-12-27 captures (`PROTOCOL.md` 5.5).

use m725_protocol::*;

fn hex(s: &str) -> Vec<u8> {
    let s: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    assert!(s.len() % 2 == 0);
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

fn mac(events: Vec<MacroEvent>) -> Macro {
    Macro { guid: "g".into(), name: "m".into(), events }
}

/// Zero the bytes the original app left uninitialized (header 6..16 and the
/// 2 pad bytes of every macro block) so a raw capture can be compared to the
/// clean builder output.
fn normalize_capture(payload: &[u8]) -> Vec<u8> {
    let mut out = payload.to_vec();
    let count = u16::from_le_bytes([payload[4], payload[5]]) as usize;
    for b in &mut out[6..16] {
        *b = 0;
    }
    for i in 0..count {
        let o = 16 + 2 * i;
        let off = u16::from_le_bytes([payload[o], payload[o + 1]]) as usize;
        out[off + 2] = 0;
        out[off + 3] = 0;
    }
    out
}

/// `a` down 453 ms, `a` up 0 ms (M2, 30 B).
fn m02_events() -> Vec<MacroEvent> {
    vec![MacroEvent::key(453, 0x04, true), MacroEvent::key(0, 0x04, false)]
}

#[test]
fn builder_matches_m02_one_macro_two_events() {
    let payload = build_macro_payload(&[mac(m02_events())]).unwrap();
    assert_eq!(
        payload,
        hex("AA55 1E00 0100 00000000000000000000 1200 0200 0000 C501 8A04 0000 0A04")
    );
    assert_eq!(payload.len(), 30);
    let raw = hex("AA55 1E00 0100 00000000000000000000 1200 0200 0000 C501 8A04 0000 0A04");
    assert_eq!(normalize_capture(&raw), payload);
}

#[test]
fn builder_matches_m03_first_upload_one_macro_six_events() {
    let events = vec![
        MacroEvent::key(453, 0x04, true),
        MacroEvent::key(1453, 0x04, false),
        MacroEvent::key(235, 0x05, true),
        MacroEvent::key(562, 0x05, false),
        MacroEvent::key(156, 0x06, true),
        MacroEvent::key(0, 0x06, false),
    ];
    let payload = build_macro_payload(&[mac(events)]).unwrap();
    assert_eq!(payload.len(), 46);
    assert_eq!(
        payload,
        hex(concat!(
            "AA55 2E00 0100 00000000000000000000 1200 0600 0000 ",
            "C501 8A04 AD05 0A04 EB00 8A05 3202 0A05 9C00 8A06 0000 0A06"
        ))
    );
}

#[test]
fn builder_matches_m04_two_macros_six_events() {
    // M4 re-read the stored .mac, whose key-up delay had been normalized to
    // 1453 ms (AD 05); M2's in-memory upload sent 0 for that up event.
    let macro_1 = mac(vec![MacroEvent::key(453, 0x04, true), MacroEvent::key(1453, 0x04, false)]);
    let macro_2 = mac(vec![
        MacroEvent::key(125, 0x05, true),
        MacroEvent::key(1031, 0x05, false),
        MacroEvent::key(140, 0x06, true),
        MacroEvent::key(0, 0x06, false),
    ]);
    let payload = build_macro_payload(&[macro_1, macro_2]).unwrap();
    assert_eq!(payload.len(), 52);
    assert_eq!(
        payload,
        hex(concat!(
            "AA55 3400 0200 00000000000000000000 1400 2000 ",
            "0200 0000 C501 8A04 AD05 0A04 ",
            "0400 0000 7D00 8A05 0704 0A05 8C00 8A06 0000 0A06"
        ))
    );
    // Raw m04 payload (frames 16343, 16349, 16353) differs only in the 12
    // uninitialized scratch bytes.
    let raw = hex(concat!(
        "AA 55 34 00 02 00 7A 04 00 00 00 00 00 00 00 00 14 00 20 00 02 00 7A 04 ",
        "C5 01 8A 04 AD 05 0A 04 04 00 00 00 7D 00 8A 05 07 04 0A 05 8C 00 8A 06 ",
        "00 00 0A 06"
    ));
    assert_eq!(raw.len(), 52);
    assert_ne!(raw, payload);
    assert_eq!(normalize_capture(&raw), payload);
    assert_eq!(&payload[16..20], &[0x14, 0x00, 0x20, 0x00]);
}

#[test]
fn builder_matches_28_btn_macro_mouse_events() {
    let events = vec![
        MacroEvent::mouse(109, 1, true),
        MacroEvent::mouse(422, 1, false),
        MacroEvent::mouse(203, 2, true),
        MacroEvent::mouse(0, 2, false),
    ];
    let payload = build_macro_payload(&[mac(events)]).unwrap();
    assert_eq!(payload.len(), 38);
    assert_eq!(
        payload,
        hex("AA55 2600 0100 00000000000000000000 1200 0400 0000 6D00 8101 A601 0101 CB00 8102 0000 0102")
    );
    let raw = hex("AA 55 26 00 01 00 5C 00 43 00 3A 00 5C 00 55 00 12 00 04 00 72 00 6D 00 81 01 A6 01 01 01 CB 00 81 02 00 00 01 02");
    assert_eq!(raw.len(), 38);
    assert_eq!(normalize_capture(&raw), payload);
}

#[test]
fn builder_sizes_and_offsets_follow_the_formula() {
    // M=3: offsets 22, 22+4+4*1=30, 30+4+4*3=46; total 16+18+4*6=58.
    let macros = [
        mac(vec![MacroEvent::key(1, 0x04, true)]),
        mac(vec![
            MacroEvent::key(2, 0x04, false),
            MacroEvent::key(3, 0x05, true),
            MacroEvent::key(4, 0x05, false),
        ]),
        mac(vec![MacroEvent::key(5, 0x06, true), MacroEvent::key(6, 0x06, false)]),
    ];
    let payload = build_macro_payload(&macros).unwrap();
    assert_eq!(payload.len(), 16 + 6 * 3 + 4 * 6);
    assert_eq!(u16::from_le_bytes([payload[0], payload[1]]), 0x55AA);
    assert_eq!(u16::from_le_bytes([payload[2], payload[3]]) as usize, payload.len());
    assert_eq!(u16::from_le_bytes([payload[4], payload[5]]), 3);
    let offsets: Vec<usize> = (0..3)
        .map(|i| u16::from_le_bytes([payload[16 + 2 * i], payload[17 + 2 * i]]) as usize)
        .collect();
    assert_eq!(offsets, vec![22, 30, 46]);
    for (i, m) in macros.iter().enumerate() {
        let o = offsets[i];
        assert_eq!(u16::from_le_bytes([payload[o], payload[o + 1]]) as usize, m.events.len());
        assert_eq!(&payload[o + 2..o + 4], &[0, 0]);
    }
    // Last macro ends exactly at total size.
    let last = offsets[2] + 4 + 4 * 2;
    assert_eq!(last, payload.len());
}

#[test]
fn builder_validation_rejects_bad_input_and_oversize() {
    assert_eq!(build_macro_payload(&[]), Err(MacroError::NoMacros));
    assert_eq!(build_macro_payload(&[mac(vec![])]), Err(MacroError::EmptyMacro { index: 0 }));

    let bad_type = mac(vec![MacroEvent { delay_ms: 0, code: 2, button: 1, down: true }]);
    assert_eq!(
        build_macro_payload(&[bad_type]),
        Err(MacroError::InvalidEventType { macro_index: 0, event_index: 0, code: 2 })
    );
    let bad_mouse = mac(vec![MacroEvent::mouse(0, 4, true)]);
    assert_eq!(
        build_macro_payload(&[bad_mouse]),
        Err(MacroError::InvalidMouseButton { macro_index: 0, event_index: 0, button: 4 })
    );
    let bad_mouse0 = mac(vec![MacroEvent::mouse(0, 0, true)]);
    assert_eq!(
        build_macro_payload(&[bad_mouse0]),
        Err(MacroError::InvalidMouseButton { macro_index: 0, event_index: 0, button: 0 })
    );
    let bad_key = mac(vec![MacroEvent::key(0, 0xE8, true)]);
    assert_eq!(
        build_macro_payload(&[bad_key]),
        Err(MacroError::UnsupportedKey { macro_index: 0, event_index: 0, usage: 0xE8 })
    );
    let bad_key_low = mac(vec![MacroEvent::key(0, 0x03, true)]);
    assert_eq!(
        build_macro_payload(&[bad_key_low]),
        Err(MacroError::UnsupportedKey { macro_index: 0, event_index: 0, usage: 0x03 })
    );

    // Modifier usages E0..=E7 and middle mouse button 3 are accepted.
    let modifiers = mac(MACRO_MODIFIER_KEYS.iter().map(|k| MacroEvent::key(0, k.usage, true)).collect());
    let middle = mac(vec![MacroEvent::mouse(0, 3, true)]);
    assert!(build_macro_payload(&[modifiers, middle]).is_ok());

    // 122 events in one macro: 16+6+4*122 = 510 bytes allowed;
    // 123 events: 514 bytes -> over the 512-byte safety limit.
    let ok = mac(vec![MacroEvent::key(0, 0x04, true); 122]);
    assert_eq!(build_macro_payload(&[ok]).unwrap().len(), 510);
    let too_big = mac(vec![MacroEvent::key(0, 0x04, true); 123]);
    assert_eq!(
        build_macro_payload(&[too_big]),
        Err(MacroError::PayloadTooLarge { size: 514, max: MACRO_PAYLOAD_MAX })
    );

    // More than 255 macros cannot have a u8 index (checked before size).
    let many: Vec<Macro> = (0..256).map(|_| mac(vec![MacroEvent::key(0, 0x04, true)])).collect();
    assert_eq!(
        build_macro_payload(&many),
        Err(MacroError::TooManyMacros { count: 256, max: 255 })
    );
}

#[test]
fn release_modes_encode_and_decode_all_five_shapes() {
    let modes = [
        (MacroRelease::Regular, 0x700000u32),
        (MacroRelease::ReleaseStop, 0x700001),
        (MacroRelease::PressDown, 0x700002),
        (MacroRelease::ReleaseImmediately, 0x700003),
        (MacroRelease::Repeat(3), 0x710003),
        (MacroRelease::Repeat(255), 0x7100FF),
    ];
    for (release, code) in modes {
        let r = MacroRef { index: 0, release };
        assert_eq!(encode_macro_ref(r), Ok(code), "{release:?}");
        assert_eq!(decode_macro_ref(code), Some(r), "{code:#08x}");
    }
    // Index byte: macro_2 = index 1 (m04 record 4 = 70 01 01).
    assert_eq!(
        decode_macro_ref(0x700101),
        Some(MacroRef { index: 1, release: MacroRelease::ReleaseStop })
    );
    assert_eq!(
        encode_macro_ref(MacroRef { index: 1, release: MacroRelease::ReleaseStop }),
        Ok(0x700101)
    );
    assert_eq!(
        encode_macro_ref(MacroRef { index: 0, release: MacroRelease::Repeat(3) }),
        Ok(0x710003)
    );

    assert_eq!(encode_macro_ref(MacroRef { index: 0, release: MacroRelease::Repeat(0) }), Err(MacroError::InvalidRepeatCount { count: 0 }));
    // Repeat 0, unknown release bytes and other prefixes are not decoded.
    for code in [0x710000u32, 0x700004, 0x7000FF, 0x00FF0000, 0x720000, 0x01000000] {
        assert_eq!(decode_macro_ref(code), None, "{code:#08x}");
    }
    for code in [0x700004u32, 0x7000FF, 0x710000] {
        assert!(is_unsupported_macro_code(code), "{code:#08x}");
    }
    for code in [0x700000u32, 0x710001, 0x100100, 0x201006, 0x720000] {
        assert!(!is_unsupported_macro_code(code), "{code:#08x}");
    }
}

#[test]
fn event_support_marks_only_captured_shapes_confirmed() {
    for usage in [0x04u8, 0x05, 0x06] {
        assert_eq!(macro_event_support(&MacroEvent::key(0, usage, true)), Support::Confirmed);
    }
    for button in [1u8, 2] {
        assert_eq!(macro_event_support(&MacroEvent::mouse(0, button, true)), Support::Confirmed);
    }
    for ev in [
        MacroEvent::key(0, 0x07, true),
        MacroEvent::key(0, 0xE0, true),
        MacroEvent::mouse(0, 3, true),
    ] {
        assert_eq!(macro_event_support(&ev), Support::Experimental);
    }
    assert!(!macro_list_needs_experimental(&[mac(m02_events())]));
    assert!(!macro_list_needs_experimental(&[mac(vec![MacroEvent::mouse(0, 2, true)])]));
    assert!(macro_list_needs_experimental(&[mac(vec![MacroEvent::key(0, 0x07, true)])]));
    assert!(macro_list_needs_experimental(&[mac(vec![MacroEvent::mouse(0, 3, true)])]));
}

#[test]
fn release_labels_match_the_original_combo() {
    assert_eq!(MacroRelease::Regular.label(), "Regular");
    assert_eq!(MacroRelease::ReleaseStop.label(), "Release Stop");
    assert_eq!(MacroRelease::PressDown.label(), "Press Down");
    assert_eq!(MacroRelease::ReleaseImmediately.label(), "Release Immediately");
    assert_eq!(MacroRelease::Repeat(1).label(), "Stop after the specified number of times");
    assert_eq!(MacroRelease::Repeat(3).label(), "Stop after 3 times");
}

#[test]
fn library_and_mac_json_round_trip() {
    use m725_protocol::*;
    let m1 = Macro {
        guid: "2026_12_27_17_22_58_250".into(),
        name: "macro_1".into(),
        events: m02_events(),
    };
    let m2 = Macro {
        guid: "2026_12_27_17_26_56_054".into(),
        name: "macro_two".into(),
        events: vec![
            MacroEvent::key(125, 0x05, true),
            MacroEvent::key(1031, 0x05, false),
            MacroEvent::mouse(140, 1, true),
            MacroEvent::mouse(0, 1, false),
        ],
    };
    let lib = vec![m1.clone(), m2.clone()];
    let text = format_macro_library(&lib);
    assert!(text.contains("\"Format\": \"m725-control-macros\""));
    assert!(text.contains("\"Version\": 1"));
    assert!(text.contains("\"Action\":\"down\",\"Button\":4,\"Delay\":\"453\",\"Type\":10"));
    assert_eq!(parse_macro_library(&text).unwrap(), lib);
    // Empty library round trips too.
    assert_eq!(parse_macro_library(&format_macro_library(&[])).unwrap(), vec![]);

    // Single .mac export matches the observed original layout fields.
    let mac_text = format_mac_file(&m1);
    assert!(mac_text.contains("\"Guid\": \"2026_12_27_17_22_58_250\""));
    assert!(mac_text.contains("\"MacroName\": \"macro_1\""));
    assert!(mac_text.contains("\"Version\": 64"));
    assert_eq!(parse_mac_object(&mac_text).unwrap(), m1);
    assert_eq!(parse_mac_object(&format_mac_file(&m2)).unwrap(), m2);

    // parse_macros_file accepts both library and single .mac.
    assert_eq!(parse_macros_file(&text).unwrap(), lib);
    assert_eq!(parse_macros_file(&mac_text).unwrap(), vec![m1]);
    // A single .mac is not accepted as a library file by the strict parser.
    assert!(parse_macro_library(&mac_text).is_err());
}

#[test]
fn parses_the_observed_original_mac_json_shape() {
    use m725_protocol::*;
    // Field order and whitespace from the captured 2026_12_27 .mac files.
    let observed = "{\r\n  \"Events\": [\r\n    {\r\n      \"Action\": \"down\",\r\n      \"Button\": 4,\r\n      \"Delay\": \"453\",\r\n      \"Type\": 10\r\n    },\r\n    {\r\n      \"Action\": \"up\",\r\n      \"Button\": 4,\r\n      \"Delay\": \"1453\",\r\n      \"Type\": 10\r\n    }\r\n  ],\r\n  \"Guid\": \"2026_12_27_17_22_58_250\",\r\n  \"MacroName\": \"macro_1\",\r\n  \"Version\": 64\r\n}";
    let m = parse_mac_object(observed).unwrap();
    assert_eq!(m.guid, "2026_12_27_17_22_58_250");
    assert_eq!(m.name, "macro_1");
    assert_eq!(m.events, vec![MacroEvent::key(453, 4, true), MacroEvent::key(1453, 4, false)]);
    // Numeric Delay and missing Guid/MacroName/Version are tolerated.
    let loose = r#"{"Events":[{"Action":"down","Button":1,"Delay":7,"Type":1}]}"#;
    let m = parse_mac_object(loose).unwrap();
    assert_eq!(m.events, vec![MacroEvent::mouse(7, 1, true)]);
    assert_eq!(m.name, "");
    assert_eq!(m.guid, "");
}

#[test]
fn file_parsers_reject_bad_content_with_clear_errors() {
    use m725_protocol::*;
    assert!(parse_mac_object("").unwrap_err().contains("empty"));
    assert!(parse_mac_object("[]").unwrap_err().contains("JSON object"));
    assert!(parse_mac_object(r#"{"Events":[],"Version":64}"#).unwrap_err().contains("no steps"));
    assert!(parse_mac_object(r#"{"Events":[{"Action":"sideways","Button":4,"Delay":"1","Type":10}]}"#)
        .unwrap_err()
        .contains("Action"));
    assert!(parse_mac_object(r#"{"Events":[{"Action":"down","Button":4,"Delay":"70000","Type":10}]}"#)
        .unwrap_err()
        .contains("65535"));
    assert!(parse_mac_object(r#"{"Events":[{"Action":"down","Button":4,"Delay":"-1","Type":10}]}"#)
        .unwrap_err()
        .contains("decimal"));
    assert!(parse_mac_object(r#"{"Events":[{"Action":"down","Button":4,"Delay":"0","Type":7}]}"#)
        .unwrap_err()
        .contains("Type 7"));
    assert!(parse_mac_object(r#"{"Events":[{"Action":"down","Button":3,"Delay":"0","Type":10}]}"#)
        .unwrap_err()
        .contains("usage 0x03"));
    assert!(parse_mac_object(r#"{"Events":[{"Action":"down","Button":9,"Delay":"0","Type":1}]}"#)
        .unwrap_err()
        .contains("mouse button 9"));
    assert!(parse_mac_object(r#"{"Events":[{"Action":"down","Button":4,"Delay":"0","Type":10}],"Version":63}"#)
        .unwrap_err()
        .contains("Version 63"));
    assert!(parse_macro_library(r#"{"Format":"other","Version":1,"Macros":[]}"#)
        .unwrap_err()
        .contains("format"));
    assert!(parse_macro_library(r#"{"Format":"m725-control-macros","Version":2,"Macros":[]}"#)
        .unwrap_err()
        .contains("version 2"));
    assert!(parse_macro_library(r#"{"Format":"m725-control-macros","Version":1,"Macros":[{"Guid":"g","MacroName":"x","Events":[{"Action":"down","Button":4,"Delay":"0","Type":10}]},{"Guid":"h","MacroName":"y","Events":[]}]}"#)
        .unwrap_err()
        .contains("Macro 2"));
    // Escapes in names survive a round trip.
    let stressed = Macro {
        guid: "g\\\"".into(),
        name: "naïve \"x\"\n".into(),
        events: vec![MacroEvent::key(0, 4, true)],
    };
    let text = format_macro_library(&[stressed.clone()]);
    assert_eq!(parse_macro_library(&text).unwrap(), vec![stressed]);
}
