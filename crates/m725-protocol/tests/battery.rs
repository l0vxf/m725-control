//! Battery reply decoding tests built from the captured replies in
//! `PROTOCOL.md` section 5.4 and `captures/battery/battery_A_high_2g.pcap`.

use m725_protocol::{BatteryDecodeError, BatteryReading, PowerState};

#[test]
fn decodes_receiver_not_charging_reply_61_00_as_97_percent() {
    // battery_A_high_2g frames 79, 99, 121, 145, 165, 1499: payload 61 00,
    // original app displayed 97% with no charging bolt.
    let reading = BatteryReading::decode(&[0x61, 0x00]).unwrap();
    assert_eq!(reading, BatteryReading { percent: 97, power: PowerState::NotCharging });
    assert_eq!(reading.to_string(), "97% (not charging)");
}

#[test]
fn decodes_wired_charging_and_charged_replies() {
    // 01_app_launch: 63 01 on the first poll, then 64 01.
    assert_eq!(
        BatteryReading::decode(&[0x63, 0x01]).unwrap(),
        BatteryReading { percent: 99, power: PowerState::Charging }
    );
    assert_eq!(
        BatteryReading::decode(&[0x64, 0x01]).unwrap(),
        BatteryReading { percent: 100, power: PowerState::Charging }
    );
    // 02_dpi_active_stage and every later wired capture: 64 02.
    let full = BatteryReading::decode(&[0x64, 0x02]).unwrap();
    assert_eq!(full, BatteryReading { percent: 100, power: PowerState::FullyCharged });
    assert_eq!(full.to_string(), "100% (fully charged)");
}

#[test]
fn decodes_live_charging_reply_61_01_as_97_percent_charging() {
    // battery_D_wired_charging, wired polls at 20:34:10/20/30: payload 61 01;
    // original app showed 97% with the blue lightning-bolt battery icon.
    let reading = BatteryReading::decode(&[0x61, 0x01]).unwrap();
    assert_eq!(reading, BatteryReading { percent: 97, power: PowerState::Charging });
    assert_eq!(reading.to_string(), "97% (charging)");
}

#[test]
fn power_state_round_trips_captured_codes() {
    for (code, state) in [
        (0u8, PowerState::NotCharging),
        (1, PowerState::Charging),
        (2, PowerState::FullyCharged),
    ] {
        assert_eq!(PowerState::from_code(code), Some(state));
        assert_eq!(state.code(), code);
    }
    assert_eq!(PowerState::from_code(3), None);
    assert_eq!(PowerState::from_code(0xFF), None);
}

#[test]
fn ignores_padding_bytes_after_the_first_two() {
    // Captured replies have zeros in reply[10..64]; extra bytes are ignored.
    let reading = BatteryReading::decode(&[0x61, 0x00, 0x00, 0x00, 0x00, 0x00]).unwrap();
    assert_eq!(reading.percent, 97);
    assert_eq!(reading.power, PowerState::NotCharging);
}

#[test]
fn rejects_unobserved_or_malformed_replies() {
    assert_eq!(
        BatteryReading::decode(&[0x61]),
        Err(BatteryDecodeError::TooShort { actual: 1 })
    );
    assert_eq!(
        BatteryReading::decode(&[]),
        Err(BatteryDecodeError::TooShort { actual: 0 })
    );
    assert_eq!(
        BatteryReading::decode(&[101, 0x00]),
        Err(BatteryDecodeError::PercentOutOfRange { value: 101 })
    );
    assert_eq!(
        BatteryReading::decode(&[0xFF, 0x00]),
        Err(BatteryDecodeError::PercentOutOfRange { value: 0xFF })
    );
    assert_eq!(
        BatteryReading::decode(&[0x61, 0x03]),
        Err(BatteryDecodeError::UnknownPowerState { code: 3 })
    );
    assert_eq!(
        BatteryReading::decode(&[0x61, 0xFF]),
        Err(BatteryDecodeError::UnknownPowerState { code: 0xFF })
    );
}
