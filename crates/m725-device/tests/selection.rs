//! Pure device-selection logic tests (no HID access).

use m725_device::hid::{
    choose_config_index, choose_receiver_index, select_config_link, DeviceCandidate,
};
use m725_device::{DeviceError, LinkKind, LinkPreference};

fn cand(vendor_id: u16, product_id: u16, interface_number: i32, usage_page: u16, usage: u16) -> DeviceCandidate {
    DeviceCandidate { vendor_id, product_id, interface_number, usage_page, usage }
}

#[test]
fn picks_exact_config_collection_on_wired_pid() {
    let c = [
        cand(0x320F, 0x226F, 1, 0xFF1C, 0x0092), // dongle PID - out of scope
        cand(0x320F, 0x226E, 2, 0xFFEF, 0x0001), // MI_02 - not config
        cand(0x320F, 0x226E, 1, 0xFF1C, 0x0092), // wired config collection
        cand(0x320F, 0x226E, 0, 0x0001, 0x0002), // mouse input collection
        cand(0x1234, 0x226E, 1, 0xFF1C, 0x0092), // other vendor
    ];
    assert_eq!(choose_config_index(&c), Some(2));
}

#[test]
fn prefers_exact_usage_match_over_interface_only_fallback() {
    let c = [
        cand(0x320F, 0x226E, 1, 0x0000, 0x0000), // interface 1 but usage unreported
        cand(0x320F, 0x226E, 0, 0xFF1C, 0x0092), // exact usage match, odd interface number
    ];
    assert_eq!(choose_config_index(&c), Some(1));
}

#[test]
fn falls_back_to_interface_1_only_when_usage_is_unreported() {
    let c = [
        cand(0x320F, 0x226E, 0, 0x0001, 0x0002),
        cand(0x320F, 0x226E, 1, 0x0000, 0x0000),
    ];
    assert_eq!(choose_config_index(&c), Some(1));

    // Interface 1 with a *different* known usage is not the config collection.
    let c = [
        cand(0x320F, 0x226E, 1, 0xFFEF, 0x0001),
        cand(0x320F, 0x226E, 2, 0xFFEF, 0x0001),
    ];
    assert_eq!(choose_config_index(&c), None);
}

#[test]
fn dongle_pid_is_never_selected() {
    let c = [cand(0x320F, 0x226F, 1, 0xFF1C, 0x0092)];
    assert_eq!(choose_config_index(&c), None);
}

#[test]
fn no_candidates_or_no_match_returns_none() {
    assert_eq!(choose_config_index(&[]), None);
    let c = [cand(0x320F, 0x226E, 0, 0x0001, 0x0002), cand(0x1111, 0x2222, 1, 0xFF1C, 0x0092)];
    assert_eq!(choose_config_index(&c), None);
}

#[test]
fn receiver_selector_picks_only_the_receiver_config_collection() {
    // Live receiver (battery_A_high_2g): MI_01 Col02 usage page 0xFF1C usage 0x0092,
    // alongside MI_00 vendor collections 0xFF00 / 0xFF01 which must not be picked.
    let c = [
        cand(0x320F, 0x226F, 0, 0xFF00, 0x0000), // MI_00 Col05 vendor
        cand(0x320F, 0x226F, 0, 0xFF01, 0x0000), // MI_00 Col06 vendor
        cand(0x320F, 0x226F, 1, 0xFF1C, 0x0092), // receiver config collection
        cand(0x320F, 0x226F, 0, 0x0001, 0x0002), // mouse input collection
        cand(0x320F, 0x226E, 1, 0xFF1C, 0x0092), // wired config collection
    ];
    assert_eq!(choose_receiver_index(&c), Some(2));
    assert_eq!(choose_config_index(&c), Some(4));
}

#[test]
fn receiver_selector_falls_back_to_interface_1_only_when_usage_unreported() {
    let c = [
        cand(0x320F, 0x226F, 0, 0xFF00, 0x0000),
        cand(0x320F, 0x226F, 1, 0x0000, 0x0000),
    ];
    assert_eq!(choose_receiver_index(&c), Some(1));

    let c = [
        cand(0x320F, 0x226E, 1, 0xFF1C, 0x0092),
        cand(0x320F, 0x226F, 1, 0xFFEF, 0x0001),
    ];
    assert_eq!(choose_receiver_index(&c), None);
    assert_eq!(choose_receiver_index(&[]), None);
}

#[test]
fn select_config_link_auto_prefers_wired_and_respects_explicit_choice() {
    assert_eq!(
        select_config_link(LinkPreference::Auto, Some(4), Some(2)),
        Ok((4, LinkKind::Wired))
    );
    assert_eq!(
        select_config_link(LinkPreference::Auto, None, Some(2)),
        Ok((2, LinkKind::Receiver))
    );
    assert_eq!(
        select_config_link(LinkPreference::Auto, None, None),
        Err(DeviceError::NoBatteryLink)
    );
    assert_eq!(
        select_config_link(LinkPreference::Wired, Some(4), Some(2)),
        Ok((4, LinkKind::Wired))
    );
    assert_eq!(
        select_config_link(LinkPreference::Receiver, Some(4), Some(2)),
        Ok((2, LinkKind::Receiver))
    );
    assert_eq!(
        select_config_link(LinkPreference::Wired, None, Some(2)),
        Err(DeviceError::NotFound { link: "wired", pid: 0x226E })
    );
    assert_eq!(
        select_config_link(LinkPreference::Receiver, Some(4), None),
        Err(DeviceError::NotFound { link: "2.4 GHz receiver", pid: 0x226F })
    );
    assert_eq!(
        select_config_link(LinkPreference::Wired, None, None),
        Err(DeviceError::NotFound { link: "wired", pid: 0x226E })
    );
    assert_eq!(
        select_config_link(LinkPreference::Receiver, None, None),
        Err(DeviceError::NotFound { link: "2.4 GHz receiver", pid: 0x226F })
    );
}
