//! CLI pure-logic tests: argument parsing, backup round-trip, formatting,
//! planning functions, and read-back verdicts. No hardware is touched.

use clap::Parser;
use m725_cli::{
    action_write_allowed, classify_keymap_readback, diff_bytes, format_battery_report, format_device_summary,
    format_diff, format_keymap, format_macro_upload, format_packets, format_report, format_settings, hex_lower,
    keymap_write_packets, keymap_write_packets_for, macro_write_allowed, parse_hex_exact, parse_rgb,
    parse_sleep_field, plan_active_preset, plan_debounce_set, plan_dpi_enable, plan_dpi_set, plan_keymap_set,
    plan_keymap_set_macro, plan_polling_set, plan_rgb_set, plan_sleep_set, resolve_key_action, resolve_macro_code,
    settings_write_packets, settings_write_packets_for, verify_keymap_readback, verify_settings_readback, Backup,
    BatteryLink, ByteDiff, Cli, Command, DebounceCmd, DpiCmd, KeymapCmd, KeymapReadbackVerdict, MacroCmd, PollingCmd,
    ReadbackVerdict, RgbCmd, SleepCmd,
};
use m725_device::{DeviceSummary, LinkKind, LinkPreference, Snapshot};
use m725_protocol::*;

fn hex(s: &str) -> Vec<u8> {
    let s: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

fn block86(s: &str) -> [u8; 86] {
    hex(s).try_into().expect("86 bytes")
}

fn block126_from_prefix(prefix: &str) -> [u8; 126] {
    let mut v = hex(prefix);
    assert!(v.len() <= 126, "key map prefix longer than 126 bytes");
    v.resize(126, 0);
    v.try_into().expect("126 bytes")
}

fn descriptor() -> [u8; 34] {
    hex("AA550000202A1803012589269500E400000500000000000000000000000000000000")
        .try_into()
        .expect("34 bytes")
}

/// Launch-read 86-byte settings block (01_app_launch).
const READ86: &str = concat!(
    "00010402000100FF0000000202000100",
    "07079001FF000001000F0F20030000FF",
    "01001F1F400600FF0001002F2F800C00",
    "FFFF01004F4F0019FF00FF0000000000",
    "00000000000000000000000000030A03",
    "0A0100000000"
);

fn read_settings_block() -> SettingsBlock {
    SettingsBlock::from_bytes(block86(READ86))
}

fn keymap_read_block() -> KeyMapBlock {
    // Launch-read op07 replies: 8 assigned records, then 34 empty records.
    KeyMapBlock::from_bytes(block126_from_prefix(
        "100100100400100200101000100800130300A03000A03100",
    ))
}

// ---------------------------------------------------------------------------
// Argument parsing
// ---------------------------------------------------------------------------

#[test]
fn parses_dpi_set_dry_run_by_default() {
    let cli = Cli::try_parse_from(["m725-cli", "dpi", "set", "--preset", "2", "--dpi", "750"]).unwrap();
    assert_eq!(
        cli,
        Cli {
            command: Command::Dpi {
                cmd: DpiCmd::Set { preset: 2, dpi: 750, experimental: false, apply: false },
                link: BatteryLink::Auto,
            }
        }
    );

    let cli = Cli::try_parse_from(["m725-cli", "dpi", "set", "--preset", "1", "--dpi", "6400", "--experimental", "--apply"])
        .unwrap();
    assert_eq!(
        cli,
        Cli {
            command: Command::Dpi {
                cmd: DpiCmd::Set { preset: 1, dpi: 6400, experimental: true, apply: true },
                link: BatteryLink::Auto,
            }
        }
    );
}

#[test]
fn parses_all_subcommands() {
    assert_eq!(
        Cli::try_parse_from(["m725-cli", "list"]).unwrap().command,
        Command::List
    );
    assert_eq!(
        Cli::try_parse_from(["m725-cli", "read"]).unwrap().command,
        Command::Read { link: BatteryLink::Auto }
    );
    assert_eq!(
        Cli::try_parse_from(["m725-cli", "backup", "--out", "state.bak"]).unwrap().command,
        Command::Backup { out: "state.bak".into(), link: BatteryLink::Auto }
    );
    assert_eq!(
        Cli::try_parse_from(["m725-cli", "restore", "--input", "state.bak"]).unwrap().command,
        Command::Restore { input: "state.bak".into(), apply: false, link: BatteryLink::Auto }
    );
    assert_eq!(
        Cli::try_parse_from(["m725-cli", "restore", "--input", "state.bak", "--apply"]).unwrap().command,
        Command::Restore { input: "state.bak".into(), apply: true, link: BatteryLink::Auto }
    );
    assert_eq!(
        Cli::try_parse_from(["m725-cli", "dpi", "enable", "--preset", "3", "--apply"]).unwrap().command,
        Command::Dpi { cmd: DpiCmd::Enable { preset: 3, apply: true }, link: BatteryLink::Auto }
    );
    assert_eq!(
        Cli::try_parse_from(["m725-cli", "dpi", "disable", "--preset", "4"]).unwrap().command,
        Command::Dpi { cmd: DpiCmd::Disable { preset: 4, apply: false }, link: BatteryLink::Auto }
    );
    assert_eq!(
        Cli::try_parse_from(["m725-cli", "dpi", "active", "--preset", "5", "--apply"]).unwrap().command,
        Command::Dpi { cmd: DpiCmd::Active { preset: 5, apply: true }, link: BatteryLink::Auto }
    );
    for rate in [125, 250, 500, 1000] {
        assert_eq!(
            Cli::try_parse_from(["m725-cli", "polling", "set", "--rate", &rate.to_string()]).unwrap().command,
            Command::Polling { cmd: PollingCmd::Set { rate, apply: false }, link: BatteryLink::Auto }
        );
    }
    assert_eq!(
        Cli::try_parse_from(["m725-cli", "polling", "set", "--rate", "125", "--apply"]).unwrap().command,
        Command::Polling { cmd: PollingCmd::Set { rate: 125, apply: true }, link: BatteryLink::Auto }
    );
    assert_eq!(
        Cli::try_parse_from(["m725-cli", "debounce", "set", "--ms", "8"]).unwrap().command,
        Command::Debounce { cmd: DebounceCmd::Set { ms: 8, apply: false }, link: BatteryLink::Auto }
    );
    assert_eq!(
        Cli::try_parse_from(["m725-cli", "debounce", "set", "--ms", "12", "--apply"]).unwrap().command,
        Command::Debounce { cmd: DebounceCmd::Set { ms: 12, apply: true }, link: BatteryLink::Auto }
    );
    assert_eq!(
        Cli::try_parse_from(["m725-cli", "sleep", "set", "--field", "bt-l1", "--minutes", "10"]).unwrap().command,
        Command::Sleep {
            cmd: SleepCmd::Set { field: "bt-l1".into(), minutes: 10, experimental: false, apply: false },
            link: BatteryLink::Auto,
        }
    );
    assert_eq!(
        Cli::try_parse_from(["m725-cli", "sleep", "set", "--field", "2g4-l1", "--minutes", "15", "--experimental", "--apply"])
            .unwrap()
            .command,
        Command::Sleep {
            cmd: SleepCmd::Set { field: "2g4-l1".into(), minutes: 15, experimental: true, apply: true },
            link: BatteryLink::Auto,
        }
    );
    assert_eq!(
        Cli::try_parse_from(["m725-cli", "rgb", "set", "--preset", "2", "--color", "ff8000", "--experimental", "--apply"])
            .unwrap()
            .command,
        Command::Rgb {
            cmd: RgbCmd::Set { preset: 2, color: "ff8000".into(), experimental: true, apply: true },
            link: BatteryLink::Auto,
        }
    );
    assert_eq!(
        Cli::try_parse_from(["m725-cli", "keymap", "set", "--record", "3", "--code", "dpi-cycle", "--apply"])
            .unwrap()
            .command,
        Command::Keymap {
            cmd: KeymapCmd::Set { record: 3, code: "dpi-cycle".into(), macros: None, experimental: false, apply: true },
            link: BatteryLink::Auto,
        }
    );
}

#[test]
fn config_commands_accept_link_override() {
    assert_eq!(
        Cli::try_parse_from(["m725-cli", "read", "--link", "receiver"]).unwrap().command,
        Command::Read { link: BatteryLink::Receiver }
    );
    assert_eq!(
        Cli::try_parse_from(["m725-cli", "backup", "--out", "x", "--link", "auto"]).unwrap().command,
        Command::Backup { out: "x".into(), link: BatteryLink::Auto }
    );
    assert_eq!(
        Cli::try_parse_from(["m725-cli", "restore", "--input", "x", "--link", "receiver"]).unwrap().command,
        Command::Restore { input: "x".into(), apply: false, link: BatteryLink::Receiver }
    );

    let expected_dpi = Command::Dpi {
        cmd: DpiCmd::Set { preset: 2, dpi: 750, experimental: false, apply: false },
        link: BatteryLink::Receiver,
    };
    assert_eq!(
        Cli::try_parse_from([
            "m725-cli",
            "dpi",
            "set",
            "--preset",
            "2",
            "--dpi",
            "750",
            "--link",
            "receiver"
        ])
        .unwrap()
        .command,
        expected_dpi
    );
    // Global arg also accepted before the subcommand.
    assert_eq!(
        Cli::try_parse_from([
            "m725-cli",
            "dpi",
            "--link",
            "receiver",
            "set",
            "--preset",
            "2",
            "--dpi",
            "750"
        ])
        .unwrap()
        .command,
        expected_dpi
    );

    assert_eq!(
        Cli::try_parse_from([
            "m725-cli",
            "polling",
            "set",
            "--rate",
            "500",
            "--link",
            "receiver"
        ])
        .unwrap()
        .command,
        Command::Polling {
            cmd: PollingCmd::Set { rate: 500, apply: false },
            link: BatteryLink::Receiver,
        }
    );
    assert_eq!(
        Cli::try_parse_from([
            "m725-cli",
            "debounce",
            "set",
            "--ms",
            "8",
            "--link",
            "wired"
        ])
        .unwrap()
        .command,
        Command::Debounce {
            cmd: DebounceCmd::Set { ms: 8, apply: false },
            link: BatteryLink::Wired,
        }
    );
    assert_eq!(
        Cli::try_parse_from([
            "m725-cli",
            "sleep",
            "set",
            "--field",
            "bt-l1",
            "--minutes",
            "10",
            "--link",
            "receiver"
        ])
        .unwrap()
        .command,
        Command::Sleep {
            cmd: SleepCmd::Set { field: "bt-l1".into(), minutes: 10, experimental: false, apply: false },
            link: BatteryLink::Receiver,
        }
    );
    assert_eq!(
        Cli::try_parse_from([
            "m725-cli",
            "rgb",
            "set",
            "--preset",
            "2",
            "--color",
            "ff8000",
            "--experimental",
            "--link",
            "receiver"
        ])
        .unwrap()
        .command,
        Command::Rgb {
            cmd: RgbCmd::Set { preset: 2, color: "ff8000".into(), experimental: true, apply: false },
            link: BatteryLink::Receiver,
        }
    );
    assert_eq!(
        Cli::try_parse_from([
            "m725-cli",
            "keymap",
            "set",
            "--record",
            "3",
            "--code",
            "left-click",
            "--link",
            "wired"
        ])
        .unwrap()
        .command,
        Command::Keymap {
            cmd: KeymapCmd::Set { record: 3, code: "left-click".into(), macros: None, experimental: false, apply: false },
            link: BatteryLink::Wired,
        }
    );

    assert!(Cli::try_parse_from(["m725-cli", "read", "--link", "other"]).is_err());
    assert!(Cli::try_parse_from([
        "m725-cli",
        "dpi",
        "set",
        "--preset",
        "2",
        "--dpi",
        "750",
        "--link",
        "other"
    ])
    .is_err());
}

#[test]
fn rejects_out_of_range_arguments() {
    for args in [
        vec!["m725-cli", "dpi", "set", "--preset", "0", "--dpi", "800"],
        vec!["m725-cli", "dpi", "set", "--preset", "6", "--dpi", "800"],
        vec!["m725-cli", "dpi", "set", "--preset", "1"],
        vec!["m725-cli", "dpi", "active", "--preset", "9"],
        vec!["m725-cli", "keymap", "set", "--record", "42", "--code", "left-click"],
        vec!["m725-cli", "rgb", "set", "--preset", "0", "--color", "FF0000"],
        vec!["m725-cli", "restore"],
        vec!["m725-cli", "polling", "set"],
        vec!["m725-cli", "polling", "set", "--rate", "abc"],
        vec!["m725-cli", "debounce"],
        vec!["m725-cli", "debounce", "set"],
        vec!["m725-cli", "debounce", "set", "--ms", "abc"],
        vec!["m725-cli", "sleep"],
        vec!["m725-cli", "sleep", "set", "--minutes", "5"],
        vec!["m725-cli", "sleep", "set", "--field", "bt-l1"],
        vec!["m725-cli", "sleep", "set", "--field", "bt-l1", "--minutes", "abc"],
    ] {
        assert!(Cli::try_parse_from(&args).is_err(), "should reject {args:?}");
    }
}

// ---------------------------------------------------------------------------
// Hex / RGB / key-code parsing
// ---------------------------------------------------------------------------

#[test]
fn hex_helpers() {
    assert_eq!(hex_lower(&[0x00, 0xAB, 0x0F]), "00ab0f");
    assert_eq!(parse_hex_exact::<3>("00ab0F", "test").unwrap(), [0x00, 0xAB, 0x0F]);
    assert_eq!(parse_hex_exact::<2>("  aa bb  ", "test").unwrap(), [0xAA, 0xBB]);
    assert!(parse_hex_exact::<2>("aabbcc", "test").unwrap_err().contains("expected 2 bytes, got 3"));
    assert!(parse_hex_exact::<2>("aagb", "test").unwrap_err().contains("invalid hex"));
    assert!(parse_hex_exact::<2>("abc", "test").unwrap_err().contains("odd"));
}

#[test]
fn rgb_parsing_accepts_six_hex_digits_with_optional_hash() {
    assert_eq!(parse_rgb("FF8000").unwrap(), [0xFF, 0x80, 0x00]);
    assert_eq!(parse_rgb("#ff8000").unwrap(), [0xFF, 0x80, 0x00]);
    assert_eq!(parse_rgb(" 00ff7f ").unwrap(), [0x00, 0xFF, 0x7F]);
    for bad in ["", "FFF", "FF800", "FF80000", "GG8000", "#"] {
        assert!(parse_rgb(bad).is_err(), "should reject {bad:?}");
    }
}

#[test]
fn typed_key_code_resolution_covers_fixed_fire_and_keyboard_grammar() {
    use FixedAction::*;
    let fixed: [(FixedAction, &str, Support); 40] = [
        (LeftClick, "left-click", Support::Confirmed),
        (MiddleClick, "middle-click", Support::LiveTested),
        (RightClick, "right-click", Support::LiveTested),
        (Back, "back", Support::LiveTested),
        (Forward, "forward", Support::Confirmed),
        (DpiPlus, "dpi-plus", Support::Experimental),
        (DpiMinus, "dpi-minus", Support::Experimental),
        (DpiCycle, "dpi-cycle", Support::Confirmed),
        (OpenPlayer, "open-player", Support::Experimental),
        (PlayPause, "play-pause", Support::Confirmed),
        (Stop, "stop", Support::Experimental),
        (PreTrack, "pre-track", Support::Experimental),
        (NextTrack, "next-track", Support::Experimental),
        (VolumeMinus, "volume-minus", Support::Experimental),
        (VolumePlus, "volume-plus", Support::Confirmed),
        (Mute, "mute", Support::Experimental),
        (WwwHome, "www-home", Support::Experimental),
        (WwwRefresh, "www-refresh", Support::Experimental),
        (WwwStop, "www-stop", Support::Experimental),
        (WwwBack, "www-back", Support::Experimental),
        (WwwForward, "www-forward", Support::Experimental),
        (WwwFavorites, "www-favorites", Support::Experimental),
        (WwwSearch, "www-search", Support::Experimental),
        (MyComputer, "my-computer", Support::Experimental),
        (Calculator, "calculator", Support::Experimental),
        (Email, "email", Support::Experimental),
        (Sleep, "sleep", Support::Confirmed),
        (WakeUp, "wake-up", Support::Confirmed),
        (Power, "power", Support::Confirmed),
        (Open, "open", Support::Experimental),
        (New, "new", Support::Experimental),
        (Undo, "undo", Support::Confirmed),
        (Save, "save", Support::Experimental),
        (Copy, "copy", Support::Confirmed),
        (Cut, "cut", Support::Experimental),
        (Paste, "paste", Support::Experimental),
        (Find, "find", Support::Experimental),
        (SelectAll, "select-all", Support::Experimental),
        (ZoomOut, "zoom-out", Support::Experimental),
        (ZoomIn, "zoom-in", Support::Experimental),
    ];
    for (action, name, support) in fixed {
        assert_eq!(resolve_key_action(name).unwrap(), KeyAction::Fixed(action), "{name}");
        assert_eq!(action_support(KeyAction::Fixed(action)), support, "{name}");
        assert_eq!(
            resolve_key_action(&format!("  {name}  ")).unwrap(),
            KeyAction::Fixed(action),
            "{name} trimmed"
        );
    }

    // Fire grammar: decimal u8 pair in 1..=255.
    assert_eq!(
        resolve_key_action("fire:50:2").unwrap(),
        KeyAction::Fire { interval_ms: 50, count: 2 }
    );
    assert_eq!(
        resolve_key_action("fire:10:3").unwrap(),
        KeyAction::Fire { interval_ms: 10, count: 3 }
    );
    assert_eq!(
        resolve_key_action(" fire:25:4 ").unwrap(),
        KeyAction::Fire { interval_ms: 25, count: 4 }
    );
    assert_eq!(action_support(resolve_key_action("fire:50:2").unwrap()), Support::Confirmed);
    assert_eq!(action_support(resolve_key_action("fire:10:3").unwrap()), Support::Confirmed);
    assert_eq!(action_support(resolve_key_action("fire:25:4").unwrap()), Support::Experimental);

    // Keyboard grammar: key:<name> and <mods>+key:<name>.
    let none = KeyboardModifiers::from_bits(0).unwrap();
    let a = keyboard_key_by_name("a").unwrap();
    let b = keyboard_key_by_name("b").unwrap();
    let z = keyboard_key_by_name("z").unwrap();
    let kb = |modifiers, key| KeyAction::Keyboard { modifiers, key };
    assert_eq!(resolve_key_action("key:a").unwrap(), kb(none, a));
    assert_eq!(resolve_key_action("ctrl+key:b").unwrap(), kb(KeyboardModifiers::CTRL, b));
    assert_eq!(resolve_key_action("shift+key:b").unwrap(), kb(KeyboardModifiers::SHIFT, b));
    assert_eq!(resolve_key_action("alt+key:b").unwrap(), kb(KeyboardModifiers::ALT, b));
    assert_eq!(
        resolve_key_action(" ctrl+shift+key:z ").unwrap(),
        kb(KeyboardModifiers::CTRL.union(KeyboardModifiers::SHIFT), z)
    );
    assert_eq!(resolve_key_action("win+key:a").unwrap(), kb(KeyboardModifiers::WIN, a));

    assert_eq!(action_support(resolve_key_action("key:a").unwrap()), Support::Confirmed);
    assert_eq!(action_support(resolve_key_action("ctrl+key:b").unwrap()), Support::Confirmed);
    assert_eq!(action_support(resolve_key_action("shift+key:b").unwrap()), Support::Confirmed);
    assert_eq!(action_support(resolve_key_action("alt+key:b").unwrap()), Support::Confirmed);
    assert_eq!(
        action_support(resolve_key_action("ctrl+shift+key:z").unwrap()),
        Support::Experimental
    );
    assert_eq!(action_support(resolve_key_action("win+key:a").unwrap()), Support::Experimental);

    // Every one of the 106 curated key names resolves without modifiers.
    assert_eq!(KEYBOARD_KEYS.len(), 106);
    for key in KEYBOARD_KEYS {
        assert_eq!(
            resolve_key_action(&format!("key:{}", key.name)).unwrap(),
            kb(none, *key),
            "{}",
            key.name
        );
    }
}

#[test]
fn typed_key_code_resolution_rejects_bad_grammar() {
    for bad in [
        "",
        "   ",
        "nope",
        "DPI-CYCLE",
        "Left-click",
        "BACK",
        "KEY:A",
        "key:A",
        "key:LEFT",
        "ctrl+key:B",
        "ctrl+CTRL+key:a",
        "fire:0:2",
        "fire:50:0",
        "fire:50",
        "fire:50:2:1",
        "fire:300:2",
        "fire:50:300",
        "fire::2",
        "fire:50:",
        "fire:-1:2",
        "fire:1.5:2",
        "fire: 50:2",
        "FIRE:50:2",
        "key:not-a-key",
        "key:",
        "key:a:b",
        "ctrl++key:b",
        "ctrl+ctrl+key:b",
        "shift+shift+key:a",
        "win+win+key:a",
        "super+key:a",
        "+key:b",
        "ctrl+",
        "0x",
        "0x1000000",
        "1000000",
        "0xGGGGGG",
        "0x+100100",
    ] {
        assert!(resolve_key_action(bad).is_err(), "should reject {bad:?}");
    }
}

#[test]
fn raw_hex_resolution_accepts_only_decodable_actions_and_respects_support() {
    assert_eq!(
        resolve_key_action("0x130300").unwrap(),
        KeyAction::Fixed(FixedAction::DpiCycle)
    );
    assert_eq!(
        resolve_key_action("0X101000").unwrap(),
        KeyAction::Fixed(FixedAction::Forward)
    );
    assert_eq!(
        resolve_key_action("100100").unwrap(),
        KeyAction::Fixed(FixedAction::LeftClick)
    );
    assert_eq!(
        resolve_key_action(" 0x100800 ").unwrap(),
        KeyAction::Fixed(FixedAction::Back)
    );
    assert_eq!(resolve_key_action("0x201006").unwrap(), KeyAction::Fixed(FixedAction::Copy));
    assert_eq!(resolve_key_action("0x20101D").unwrap(), KeyAction::Fixed(FixedAction::Undo));
    assert_eq!(resolve_key_action("0x130100").unwrap(), KeyAction::Fixed(FixedAction::DpiPlus));
    assert_eq!(resolve_key_action("0x130200").unwrap(), KeyAction::Fixed(FixedAction::DpiMinus));
    assert_eq!(resolve_key_action("0x308301").unwrap(), KeyAction::Fixed(FixedAction::OpenPlayer));
    let num_enter = resolve_key_action("0x200058").unwrap();
    assert_eq!(
        num_enter,
        KeyAction::Keyboard {
            modifiers: KeyboardModifiers::from_bits(0).unwrap(),
            key: keyboard_key_by_name("num-enter").unwrap(),
        }
    );
    assert_eq!(action_support(num_enter), Support::Experimental);

    let fire = resolve_key_action("0x143202").unwrap();
    assert_eq!(fire, KeyAction::Fire { interval_ms: 50, count: 2 });
    assert_eq!(action_support(fire), Support::Confirmed);
    let custom_fire = resolve_key_action("0x141904").unwrap();
    assert_eq!(custom_fire, KeyAction::Fire { interval_ms: 25, count: 4 });
    assert_eq!(action_support(custom_fire), Support::Experimental);
    assert_eq!(resolve_key_action("0x140A03").unwrap(), KeyAction::Fire { interval_ms: 10, count: 3 });

    let none = KeyboardModifiers::from_bits(0).unwrap();
    let kb = resolve_key_action("0x200004").unwrap();
    assert_eq!(
        kb,
        KeyAction::Keyboard { modifiers: none, key: keyboard_key_by_name("a").unwrap() }
    );
    assert_eq!(action_support(kb), Support::Confirmed);
    let kb_ctrl_b = resolve_key_action("0x200105").unwrap();
    assert_eq!(
        kb_ctrl_b,
        KeyAction::Keyboard { modifiers: KeyboardModifiers::CTRL, key: keyboard_key_by_name("b").unwrap() }
    );
    assert_eq!(action_support(kb_ctrl_b), Support::Confirmed);
    let kb_win = resolve_key_action("0x200804").unwrap();
    assert_eq!(
        kb_win,
        KeyAction::Keyboard { modifiers: KeyboardModifiers::WIN, key: keyboard_key_by_name("a").unwrap() }
    );
    assert_eq!(action_support(kb_win), Support::Experimental);

    for bad in [
        "0x700000",
        "700000",
        "0xA03000",
        "0xA03100",
        "0x130400",
        "0x2010FF",
        "0x30CD01",
        "0xFFFFFF",
        "0x140000",
        "0x140002",
        "0x200000",
        "0x200066",
        "0x0",
        "000000",
    ] {
        assert!(resolve_key_action(bad).is_err(), "should reject {bad:?}");
    }
}

#[test]
fn action_support_and_write_gate_distinguish_confirmed_live_tested_and_experimental() {
    for confirmed in [
        "left-click",
        "forward",
        "dpi-cycle",
        "play-pause",
        "volume-plus",
        "sleep",
        "wake-up",
        "power",
        "copy",
        "undo",
        "fire:50:2",
        "fire:10:3",
        "key:a",
        "ctrl+key:b",
        "shift+key:b",
        "alt+key:b",
    ] {
        let action = resolve_key_action(confirmed).unwrap();
        assert_eq!(action_support(action), Support::Confirmed, "{confirmed}");
        assert!(action_write_allowed(action, false), "{confirmed}");
        assert!(action_write_allowed(action, true), "{confirmed}");
    }
    for live in ["back", "right-click", "middle-click"] {
        let action = resolve_key_action(live).unwrap();
        assert_eq!(action_support(action), Support::LiveTested, "{live}");
        assert!(!action_write_allowed(action, false), "{live}");
        assert!(action_write_allowed(action, true), "{live}");
    }
    for experimental in [
        "dpi-plus",
        "dpi-minus",
        "open-player",
        "stop",
        "pre-track",
        "next-track",
        "volume-minus",
        "mute",
        "www-home",
        "www-refresh",
        "www-stop",
        "www-back",
        "www-forward",
        "www-favorites",
        "www-search",
        "my-computer",
        "calculator",
        "email",
        "key:num-enter",
        "key:application",
        "ctrl+key:non-us-hash",
        "0x200054",
        "0x200065",
        "0x200087",
        "0x200091",
        "open",
        "new",
        "save",
        "cut",
        "paste",
        "find",
        "select-all",
        "zoom-out",
        "zoom-in",
        "0x201012",
        "0x201011",
        "0x201016",
        "0x20101B",
        "0x201019",
        "0x201009",
        "0x201004",
        "0x20102D",
        "0x20102E",
        "fire:25:4",
        "fire:1:1",
        "fire:255:255",
        "fire:10:2",
        "fire:50:3",
        "key:b",
        "ctrl+key:a",
        "ctrl+shift+key:z",
        "win+key:a",
        "ctrl+win+key:a",
        "key:f12",
        "shift+key:z",
        "0x141904",
        "0x200804",
        "0x200005",
    ] {
        let action = resolve_key_action(experimental).unwrap();
        assert_eq!(action_support(action), Support::Experimental, "{experimental}");
        assert!(!action_write_allowed(action, false), "{experimental}");
        assert!(action_write_allowed(action, true), "{experimental}");
    }
}

// ---------------------------------------------------------------------------
// Backup file
// ---------------------------------------------------------------------------

fn sample_snapshot() -> Snapshot {
    Snapshot {
        settings: read_settings_block(),
        keymap: keymap_read_block(),
        descriptor: DescriptorBlock::from_bytes(descriptor()),
    }
}

#[test]
fn backup_round_trips_and_has_readable_text_format() {
    let snap = sample_snapshot();
    let backup = Backup::from_snapshot(&snap);
    let text = backup.to_text();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[0], "# m725-cli backup v1 - Redragon M725-LIT (wired)");
    assert_eq!(lines[1], format!("settings={}", hex_lower(&block86(READ86))));
    assert_eq!(lines[2], format!("keymap={}", hex_lower(keymap_read_block().as_bytes())));
    assert_eq!(lines[3], format!("descriptor={}", hex_lower(&descriptor())));

    let parsed = Backup::from_text(&text).unwrap();
    assert_eq!(parsed, backup);
    assert_eq!(parsed.settings.as_bytes(), snap.settings.as_bytes());
    assert_eq!(parsed.keymap.as_bytes(), snap.keymap.as_bytes());
    assert_eq!(parsed.descriptor.as_bytes(), snap.descriptor.as_bytes());
}

#[test]
fn backup_parser_accepts_crlf_extra_comments_blank_lines_and_case() {
    let backup = Backup::from_snapshot(&sample_snapshot());
    let text = backup.to_text();
    let mut messy = String::new();
    messy.push_str("\r\n");
    messy.push_str("# a different comment\r\n");
    for line in text.lines() {
        if let Some((k, v)) = line.split_once('=') {
            messy.push_str(&format!("  {} = {}  \r\n\r\n", k.to_uppercase(), v.to_uppercase()));
        }
    }
    // "SETTINGS" vs "settings" key: keys are matched case-insensitively too.
    let parsed = Backup::from_text(&messy).unwrap();
    assert_eq!(parsed, backup);
}

#[test]
fn backup_parser_rejects_bad_files() {
    let backup = Backup::from_snapshot(&sample_snapshot());
    let text = backup.to_text();

    // Missing descriptor.
    let missing: String = text.lines().filter(|l| !l.starts_with("descriptor=")).collect::<Vec<_>>().join("\n");
    assert!(Backup::from_text(&missing).unwrap_err().contains("missing"));
    // Wrong length.
    let short = text.replace(&hex_lower(&block86(READ86)), "0011");
    assert!(Backup::from_text(&short).is_err());
    // Not hex.
    let badhex = text.replace("settings=00", "settings=zz");
    assert!(Backup::from_text(&badhex).is_err());
    // Unknown key.
    assert!(Backup::from_text(&format!("{text}extra=00\n")).unwrap_err().contains("unknown key"));
    // Garbage line.
    assert!(Backup::from_text(&format!("{text}not a key value line\n")).is_err());
    // Duplicate key.
    let dup = text.replace("keymap=", "settings=00\nkeymap=");
    assert!(Backup::from_text(&dup).is_err());
    // Empty.
    assert!(Backup::from_text("").is_err());
}

// ---------------------------------------------------------------------------
// Formatting
// ---------------------------------------------------------------------------

#[test]
fn format_report_shows_four_rows_of_sixteen_bytes() {
    let text = format_report(&begin());
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 4);
    assert_eq!(lines[0], "04 01 00 01 00 00 00 00 00 00 00 00 00 00 00 00");
    for l in &lines[1..] {
        assert_eq!(*l, "00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00");
    }
}

#[test]
fn format_packets_labels_opcode_length_offset_and_lists_exact_rows() {
    let packets = settings_write_packets(&read_settings_block());
    assert_eq!(packets.len(), 4);
    let text = format_packets(&packets);
    assert!(text.contains("packet 0: opcode=0x01 len=0 offset=0"));
    assert!(text.contains("packet 1: opcode=0x06 len=56 offset=0"));
    assert!(text.contains("packet 2: opcode=0x06 len=30 offset=56"));
    assert!(text.contains("packet 3: opcode=0x02 len=0 offset=0"));
    // Every report is shown in full: 4 rows per packet, 4 packets = 16 rows.
    let rows = text.lines().filter(|l| !l.starts_with("packet") && l.trim_start().starts_with("0")).count();
    assert_eq!(rows, 16);
    assert!(text.contains("04 81 02 06 1e 38 00 00") || text.contains("04 81 02 06 1E 38 00 00"));
}

#[test]
fn diff_and_format_diff_list_changed_offsets_in_order() {
    let old = block86(READ86);
    let mut new = old;
    new[25] = 0x0E;
    new[26] = 0x0E;
    new[61] = 0x03;
    let diffs = diff_bytes(&old, &new);
    assert_eq!(
        diffs,
        vec![
            ByteDiff { offset: 25, old: 0x0F, new: 0x0E },
            ByteDiff { offset: 26, old: 0x0F, new: 0x0E },
            ByteDiff { offset: 61, old: 0x00, new: 0x03 },
        ]
    );
    assert_eq!(
        format_diff(&old, &new),
        "  byte 25 (0x19): 0x0F -> 0x0E\n  byte 26 (0x1A): 0x0F -> 0x0E\n  byte 61 (0x3D): 0x00 -> 0x03"
    );
    assert_eq!(format_diff(&old, &old), "  (no byte changes)");
}

#[test]
fn settings_format_matches_launch_baseline() {
    let expected = "\
settings:
  polling: 500 Hz (byte 11 = 0x02)
  debounce: 8 ms (byte 81 = 0x01)
  sleep Bluetooth Level 1: 3 min (byte 77 = 0x03)
  sleep Bluetooth Level 2: 10 min (byte 78 = 0x0A)
  sleep 2.4G Level 1: 3 min (byte 79 = 0x03)
  sleep 2.4G Level 2: 10 min (byte 80 = 0x0A)
  active preset: 3 (Dpi3)
  Dpi1 [enabled]: DPI 400 (encoded 0x0707), second 0x0190 (400), RGB #FF0000
  Dpi2 [enabled]: DPI 800 (encoded 0x0F0F), second 0x0320 (800), RGB #0000FF
  Dpi3 [enabled]: DPI 1600 (encoded 0x1F1F), second 0x0640 (1600), RGB #00FF00
  Dpi4 [enabled]: DPI 2400 (encoded 0x2F2F), second 0x0C80 (3200), RGB #00FFFF
  Dpi5 [enabled]: DPI 4000 (encoded 0x4F4F), second 0x1900 (6400), RGB #FF00FF";
    assert_eq!(format_settings(&read_settings_block()), expected);
}

#[test]
fn settings_format_reports_unknown_and_invalid_fields_honestly() {
    let mut raw = block86(READ86);
    raw[11] = 0x04; // unknown polling code
    raw[12] = 0x09; // invalid active preset index
    raw[14] = 0x00; // Dpi1 disabled
    raw[16] = 0x01; // invalid DPI encoding bytes 01 02
    raw[17] = 0x02;
    raw[23] = 0x02; // Dpi2 unusual enable byte
    raw[29] = 0x12; // Dpi2 RGB custom
    raw[30] = 0x34;
    raw[31] = 0x56;
    let text = format_settings(&SettingsBlock::from_bytes(raw));
    assert!(text.contains("polling: unknown code 0x04 (byte 11)"));
    assert!(text.contains("active preset: invalid index 9 (byte 12)"));
    assert!(text.contains("Dpi1 [disabled]: DPI invalid encoding (0x0201), second 0x0190 (400), RGB #FF0000"));
    assert!(text.contains("Dpi2 [enable byte 0x02]: DPI 800 (encoded 0x0F0F), second 0x0320 (800), RGB #123456"));
}

#[test]
fn keymap_format_matches_launch_baseline() {
    let expected = "\
keymap:
  [0] 0x100100 Left click (confirmed)
  [1] 0x100400 Middle click (live-tested)
  [2] 0x100200 Right click (live-tested)
  [3] 0x101000 Forward (confirmed)
  [4] 0x100800 Back (live-tested)
  [5] 0x130300 DPI Cycle (confirmed)
  [6] 0xA03000 unknown
  [7] 0xA03100 unknown
  [8..41] 0x000000 (empty)";
    assert_eq!(format_keymap(&keymap_read_block()), expected);
}

#[test]
fn keymap_format_shows_single_and_multiple_empty_ranges() {
    let mut km = keymap_read_block();
    km.set_code(10, 0x100100).unwrap();
    let text = format_keymap(&km);
    assert!(text.contains("  [8..9] 0x000000 (empty)"));
    assert!(text.contains("  [10] 0x100100 Left click (confirmed)"));
    assert!(text.contains("  [11..41] 0x000000 (empty)"));
    assert!(!text.contains("[8..41]"));
}

#[test]
fn keymap_format_names_new_actions_and_support_levels() {
    let km = KeyMapBlock::from_bytes(block126_from_prefix(concat!(
        "143202", // 0: Fire 50 ms / 2 keys (confirmed)
        "141904", // 1: Fire 25 ms / 4 keys (experimental)
        "200004", // 2: Keyboard A (confirmed)
        "200804", // 3: Keyboard Win + A (experimental)
        "30CD00", // 4: Play/Pause (confirmed)
        "400200", // 5: Wake Up (confirmed)
        "201006", // 6: Copy (confirmed)
        "700000", // 7: macro reference (unknown)
    )));
    let expected = "\
keymap:
  [0] 0x143202 Fire 50 ms / 2 keys (confirmed)
  [1] 0x141904 Fire 25 ms / 4 keys (experimental)
  [2] 0x200004 Keyboard A (confirmed)
  [3] 0x200804 Keyboard Win + A (experimental)
  [4] 0x30CD00 Play/Pause (confirmed)
  [5] 0x400200 Wake Up (confirmed)
  [6] 0x201006 Copy (confirmed)
  [7] 0x700000 unknown
  [8..41] 0x000000 (empty)";
    assert_eq!(format_keymap(&km), expected);
}

#[test]
fn device_summary_format_marks_only_the_wired_config_collection() {
    let cfg = DeviceSummary {
        path: "\\\\?\\hid#vid_320f&pid_226e&mi_01#col02".into(),
        vendor_id: 0x320F,
        product_id: 0x226E,
        interface_number: 1,
        usage_page: 0xFF1C,
        usage: 0x0092,
        product: Some("Redragon M725-LIT".into()),
        manufacturer: Some("Redragon".into()),
        is_wired_config: true,
        is_receiver_config: false,
    };
    let line = format_device_summary(&cfg);
    assert_eq!(
        line,
        "vid=0x320F pid=0x226E iface=1 usage=0xFF1C:0x0092 [WIRED CONFIG] product=\"Redragon M725-LIT\" path=\\\\?\\hid#vid_320f&pid_226e&mi_01#col02"
    );

    let receiver = DeviceSummary {
        is_wired_config: false,
        is_receiver_config: true,
        product_id: 0x226F,
        path: "p".into(),
        product: None,
        ..cfg.clone()
    };
    let line = format_device_summary(&receiver);
    assert!(line.contains("[RECEIVER CONFIG]"));
    assert!(!line.contains("[WIRED CONFIG]"));
    assert!(line.contains("product=(unknown)"));

    let dongle = DeviceSummary {
        is_wired_config: false,
        is_receiver_config: false,
        product_id: 0x226F,
        path: "p".into(),
        product: None,
        ..cfg
    };
    let line = format_device_summary(&dongle);
    assert!(!line.contains("[WIRED CONFIG]"));
    assert!(!line.contains("[RECEIVER CONFIG]"));
    assert!(line.contains("product=(unknown)"));
}

#[test]
fn parses_battery_defaults_and_overrides() {
    assert_eq!(
        Cli::try_parse_from(["m725-cli", "battery"]).unwrap(),
        Cli {
            command: Command::Battery { link: BatteryLink::Auto, wake_timeout: 30 }
        }
    );
    assert_eq!(
        Cli::try_parse_from(["m725-cli", "battery", "--link", "receiver", "--wake-timeout", "5"]).unwrap(),
        Cli {
            command: Command::Battery { link: BatteryLink::Receiver, wake_timeout: 5 }
        }
    );
    assert_eq!(
        Cli::try_parse_from(["m725-cli", "battery", "--link", "wired"]).unwrap(),
        Cli {
            command: Command::Battery { link: BatteryLink::Wired, wake_timeout: 30 }
        }
    );
    assert!(Cli::try_parse_from(["m725-cli", "battery", "--link", "other"]).is_err());
}

#[test]
fn battery_link_maps_to_device_open_preference() {
    assert_eq!(LinkPreference::from(BatteryLink::Auto), LinkPreference::Auto);
    assert_eq!(LinkPreference::from(BatteryLink::Wired), LinkPreference::Wired);
    assert_eq!(LinkPreference::from(BatteryLink::Receiver), LinkPreference::Receiver);
}

#[test]
fn battery_report_formats_captured_readings() {
    // Receiver battery_A_high_2g: reply data 61 00 -> app showed 97%, no bolt.
    let receiver = BatteryReading::decode(&[0x61, 0x00]).unwrap();
    assert_eq!(
        format_battery_report(LinkKind::Receiver, &receiver),
        "link: 2.4 GHz receiver (PID 0x226F)\nbattery: 97%\ncharging status: not charging"
    );
    // Wired 01_app_launch / 02_dpi_active_stage captures.
    let charging = BatteryReading::decode(&[0x63, 0x01]).unwrap();
    assert_eq!(
        format_battery_report(LinkKind::Wired, &charging),
        "link: wired (PID 0x226E)\nbattery: 99%\ncharging status: charging"
    );
    let full = BatteryReading::decode(&[0x64, 0x02]).unwrap();
    assert_eq!(
        format_battery_report(LinkKind::Wired, &full),
        "link: wired (PID 0x226E)\nbattery: 100%\ncharging status: fully charged"
    );
}

// ---------------------------------------------------------------------------
// Write packets and read-back verification
// ---------------------------------------------------------------------------

#[test]
fn settings_write_packets_are_begin_chunks_end_with_write_template() {
    let block = read_settings_block();
    let packets = settings_write_packets(&block);
    assert_eq!(packets.len(), 4);
    assert_eq!(packets[0], begin());
    assert_eq!(packets[3], end());
    let wire = block.write_bytes();
    assert_eq!((wire[61], wire[62], wire[70], wire[71]), (3, 3, 3, 3));
    let chunks = write_settings_chunks(&wire);
    assert_eq!(packets[1], chunks[0]);
    assert_eq!(packets[2], chunks[1]);
    assert_eq!(&packets[2][..8], &[0x04, 0x81, 0x02, 0x06, 0x1E, 0x38, 0x00, 0x00]);

    let km_packets = keymap_write_packets(&keymap_read_block());
    assert_eq!(km_packets.len(), 7, "op03 x2, begin, three op09 chunks, end");
    assert_eq!(km_packets[0], read_descriptor());
    assert_eq!(km_packets[1], read_descriptor());
    assert_eq!(km_packets[2], begin());
    assert_eq!(&km_packets[3..6], &write_keymap_chunks(keymap_read_block().as_bytes()));
    assert_eq!(km_packets[6], end());
}

#[test]
fn readback_verdict_exact() {
    let block = read_settings_block();
    let wire = block.write_bytes();
    assert_eq!(verify_settings_readback(&wire, &wire), ReadbackVerdict::Exact);

    let km = keymap_read_block();
    assert_eq!(verify_keymap_readback(km.as_bytes(), km.as_bytes()), ReadbackVerdict::Exact);
}

#[test]
fn readback_verdict_allows_only_the_known_write_template_zero_difference() {
    let block = read_settings_block();
    let wire = block.write_bytes();
    // Device read reports zeros where the write template sent 03 03.
    let actual = *block.as_bytes();
    let verdict = verify_settings_readback(&wire, &actual);
    match verdict {
        ReadbackVerdict::OnlyWriteTemplateDiffers(diffs) => {
            assert_eq!(diffs, diff_bytes(&wire, &actual));
            assert_eq!(
                diffs.iter().map(|d| d.offset).collect::<Vec<_>>(),
                vec![61, 62, 70, 71]
            );
            assert!(diffs.iter().all(|d| d.old == 0x03 && d.new == 0x00));
        }
        other => panic!("expected OnlyWriteTemplateDiffers, got {other:?}"),
    }
}

#[test]
fn readback_verdict_flags_any_other_difference_as_mismatch() {
    // Expected write: Dpi2 (preset index 1) changed 800 -> 750, so its encoded
    // bytes 25..27 are 0E 0E. Suppose the device ignored the DPI change and
    // still reports the old value 0F at byte 25.
    let mut block = read_settings_block();
    block.set_preset_dpi(1, 750).unwrap();
    let wire = block.write_bytes();
    assert_eq!(&wire[25..27], &[0x0E, 0x0E]);

    // A real setting did not stick.
    let mut actual = wire;
    actual[25] = 0x0F;
    match verify_settings_readback(&wire, &actual) {
        ReadbackVerdict::Mismatch(diffs) => {
            assert_eq!(diffs, vec![ByteDiff { offset: 25, old: 0x0E, new: 0x0F }]);
        }
        other => panic!("expected Mismatch, got {other:?}"),
    }

    // Template byte differs in an unexpected way.
    let mut actual = wire;
    actual[61] = 0x05;
    assert!(matches!(verify_settings_readback(&wire, &actual), ReadbackVerdict::Mismatch(_)));

    // Key map has no template exception.
    let km = keymap_read_block();
    let mut expected = *km.as_bytes();
    expected[9] = 0x13;
    expected[10] = 0x03;
    match verify_keymap_readback(&expected, km.as_bytes()) {
        ReadbackVerdict::Mismatch(diffs) => assert_eq!(diffs.len(), 2),
        other => panic!("expected Mismatch, got {other:?}"),
    }
}

#[test]
fn keymap_readback_classifier_separates_exact_stale_and_unexpected() {
    let previous = *keymap_read_block().as_bytes();
    let mut expected = previous;
    expected[9] = 0x13; // record 3: Forward -> DPI Cycle
    expected[10] = 0x03;

    assert_eq!(
        classify_keymap_readback(&previous, &expected, &expected),
        KeymapReadbackVerdict::Exact
    );
    // Live behaviour: op07 keeps returning the pre-write block.
    assert_eq!(
        classify_keymap_readback(&previous, &expected, &previous),
        KeymapReadbackVerdict::StaleEqualsPrevious
    );
    // When the block already equals the previous read-back, an equal read-back
    // is exact rather than stale.
    assert_eq!(
        classify_keymap_readback(&previous, &previous, &previous),
        KeymapReadbackVerdict::Exact
    );
    // Anything that is neither the written block nor the previous block is a
    // real mismatch.
    let mut unexpected = previous;
    unexpected[9] = 0x10;
    unexpected[10] = 0x04;
    match classify_keymap_readback(&previous, &expected, &unexpected) {
        KeymapReadbackVerdict::Mismatch(diffs) => {
            assert_eq!(diffs, diff_bytes(&expected, &unexpected));
        }
        other => panic!("expected Mismatch, got {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// Planning functions
// ---------------------------------------------------------------------------

fn dpi_error(r: Result<(SettingsBlock, String), String>) -> String {
    match r {
        Ok((_, summary)) => panic!("expected error, got {summary:?}"),
        Err(e) => e,
    }
}

#[test]
fn plan_dpi_set_changes_only_target_preset_and_summarises() {
    let old = read_settings_block();
    let (new, summary) = plan_dpi_set(&old, 2, 750, false).unwrap();
    assert_eq!(summary, "Dpi2 (preset 1): 800 DPI -> 750 DPI");
    assert_eq!((new.as_bytes()[25], new.as_bytes()[26]), (0x0E, 0x0E));
    assert_eq!(old.as_bytes(), &block86(READ86), "input block untouched");
    let mut expected = *old.as_bytes();
    expected[25] = 0x0E;
    expected[26] = 0x0E;
    assert_eq!(new.as_bytes(), &expected);

    // No change.
    let (same, summary) = plan_dpi_set(&old, 1, 400, false).unwrap();
    assert_eq!(same, old);
    assert_eq!(summary, "Dpi1 (preset 0): already 400 DPI (no change)");

    // Experimental range.
    let (hi, summary) = plan_dpi_set(&old, 1, 6400, true).unwrap();
    assert_eq!((hi.as_bytes()[16], hi.as_bytes()[17]), (0x7F, 0x7F));
    assert_eq!(summary, "Dpi1 (preset 0): 400 DPI -> 6400 DPI [experimental formula value]");

    // 4050 is the top confirmed value.
    let (top, summary) = plan_dpi_set(&old, 1, 4050, false).unwrap();
    assert_eq!((top.as_bytes()[16], top.as_bytes()[17]), (0x50, 0x50));
    assert_eq!(summary, "Dpi1 (preset 0): 400 DPI -> 4050 DPI");
}

#[test]
fn plan_dpi_set_errors_are_explicit() {
    let old = read_settings_block();
    let e = dpi_error(plan_dpi_set(&old, 2, 6400, false));
    assert!(e.contains("6400") && e.contains("experimental"), "{e}");
    let e = dpi_error(plan_dpi_set(&old, 2, 425, true));
    assert!(e.contains("not a multiple of 50"), "{e}");
    let e = dpi_error(plan_dpi_set(&old, 2, 12850, true));
    assert!(e.contains("range"), "{e}");
    let e = dpi_error(plan_dpi_set(&old, 0, 800, false));
    assert!(e.contains("preset must be 1..=5"), "{e}");
    let e = dpi_error(plan_dpi_set(&old, 6, 800, false));
    assert!(e.contains("preset must be 1..=5"), "{e}");
}

#[test]
fn plan_dpi_enable_disable() {
    let old = read_settings_block();
    let (new, summary) = plan_dpi_enable(&old, 1, false).unwrap();
    assert_eq!(new.as_bytes()[14], 0x00);
    assert_eq!(summary, "Dpi1: enabled -> disabled");
    let (same, summary) = plan_dpi_enable(&old, 1, true).unwrap();
    assert_eq!(same, old);
    assert_eq!(summary, "Dpi1: already enabled (no change)");
    let (new, summary) = plan_dpi_enable(&old, 5, false).unwrap();
    assert_eq!(new.as_bytes()[50], 0x00);
    assert_eq!(summary, "Dpi5: enabled -> disabled");
    assert!(plan_dpi_enable(&old, 6, false).unwrap_err().contains("preset must be 1..=5"));

    // Disabled -> enabled direction.
    let (disabled, _) = plan_dpi_enable(&old, 3, false).unwrap();
    let (reenabled, summary) = plan_dpi_enable(&disabled, 3, true).unwrap();
    assert_eq!(reenabled, old);
    assert_eq!(summary, "Dpi3: disabled -> enabled");
}

#[test]
fn plan_active_preset_changes_byte_12() {
    let old = read_settings_block(); // active index 2 = Dpi3
    let (new, summary) = plan_active_preset(&old, 5).unwrap();
    assert_eq!(new.as_bytes()[12], 4);
    assert_eq!(summary, "active preset: Dpi3 -> Dpi5");
    let (same, summary) = plan_active_preset(&old, 3).unwrap();
    assert_eq!(same, old);
    assert_eq!(summary, "active preset: already Dpi3 (no change)");
    assert!(plan_active_preset(&old, 0).unwrap_err().contains("preset must be 1..=5"));
    assert!(plan_active_preset(&old, 6).unwrap_err().contains("preset must be 1..=5"));

    let mut raw = block86(READ86);
    raw[12] = 9;
    let (new, summary) = plan_active_preset(&SettingsBlock::from_bytes(raw), 1).unwrap();
    assert_eq!(new.as_bytes()[12], 0);
    assert_eq!(summary, "active preset: invalid index 9 -> Dpi1");
}

fn assert_only_byte_changed(old: &SettingsBlock, new: &SettingsBlock, offset: usize) {
    let diffs = diff_bytes(old.as_bytes(), new.as_bytes());
    assert_eq!(diffs.len(), 1, "expected only byte {offset} to change, got {diffs:?}");
    assert_eq!(diffs[0].offset, offset);
}

#[test]
fn plan_polling_set_changes_byte_11() {
    let old = read_settings_block(); // 500 Hz
    let (new, summary) = plan_polling_set(&old, 1000).unwrap();
    assert_eq!(new.as_bytes()[11], 0x03);
    assert_eq!(summary, "polling: 500 Hz -> 1000 Hz");
    let (same, summary) = plan_polling_set(&old, 500).unwrap();
    assert_eq!(same, old);
    assert_eq!(summary, "polling: already 500 Hz (no change)");

    let (back, summary) = plan_polling_set(&new, 500).unwrap();
    assert_eq!(back, old);
    assert_eq!(summary, "polling: 1000 Hz -> 500 Hz");
}

#[test]
fn polling_plan_covers_all_four_rates_and_rejects_others() {
    let old = read_settings_block(); // 500 Hz, byte 11 = 0x02
    for (rate, code) in [(125u32, 0x00u8), (250, 0x01), (500, 0x02), (1000, 0x03)] {
        let (new, summary) = plan_polling_set(&old, rate).unwrap();
        assert_eq!(new.as_bytes()[11], code, "rate {rate}");
        assert_eq!(new.polling().map(|r| r.hz() as u32), Some(rate));
        if rate == 500 {
            assert_eq!(new, old);
            assert_eq!(summary, "polling: already 500 Hz (no change)");
        } else {
            assert_only_byte_changed(&old, &new, 11);
            assert_eq!(summary, format!("polling: 500 Hz -> {rate} Hz"));
        }
    }

    // Unknown raw code is replaced and named honestly.
    let mut raw = block86(READ86);
    raw[11] = 0x04;
    let unknown = SettingsBlock::from_bytes(raw);
    let (new, summary) = plan_polling_set(&unknown, 125).unwrap();
    assert_eq!(new.as_bytes()[11], 0x00);
    assert_only_byte_changed(&unknown, &new, 11);
    assert_eq!(summary, "polling: unknown code 0x04 -> 125 Hz");

    for bad in [0u32, 100, 501, 2000] {
        let e = plan_polling_set(&old, bad).unwrap_err();
        assert!(
            e.contains("125") && e.contains("250") && e.contains("500") && e.contains("1000"),
            "bad {bad}: {e}"
        );
        assert!(e.contains(&bad.to_string()), "bad {bad}: {e}");
    }
}

#[test]
fn debounce_set_plan_changes_only_byte_81_and_rejects_other_values() {
    let old = read_settings_block(); // debounce 8 ms, byte 81 = 0x01
    assert_eq!(old.as_bytes()[81], 0x01);

    let (new, summary) = plan_debounce_set(&old, 6).unwrap();
    assert_eq!(new.as_bytes()[81], 0x00);
    assert_eq!(summary, "Debounce: 8 ms -> 6 ms");
    assert_only_byte_changed(&old, &new, 81);

    let (same, summary) = plan_debounce_set(&old, 8).unwrap();
    assert_eq!(same, old);
    assert_eq!(summary, "Debounce: already 8 ms (no change)");

    let (new, summary) = plan_debounce_set(&old, 12).unwrap();
    assert_eq!(new.as_bytes()[81], 0x02);
    assert_eq!(summary, "Debounce: 8 ms -> 12 ms");
    assert_only_byte_changed(&old, &new, 81);

    // Unknown raw code is replaced and named honestly.
    let mut raw = block86(READ86);
    raw[81] = 0x03;
    let unknown = SettingsBlock::from_bytes(raw);
    let (new, summary) = plan_debounce_set(&unknown, 12).unwrap();
    assert_eq!(new.as_bytes()[81], 0x02);
    assert_eq!(summary, "Debounce: unknown code 0x03 -> 12 ms");
    assert_only_byte_changed(&unknown, &new, 81);

    for bad in [0u32, 7, 1000] {
        let e = plan_debounce_set(&old, bad).unwrap_err();
        assert_eq!(e, format!("unsupported debounce {bad} ms; supported values: 6, 8, 12"));
    }
}

#[test]
fn sleep_set_plan_gates_uncaptured_options_and_rejects_non_options() {
    // Field aliases parse exactly as specified.
    assert_eq!(parse_sleep_field("bt-l1").unwrap(), SleepField::BtLevel1);
    assert_eq!(parse_sleep_field("bt-l2").unwrap(), SleepField::BtLevel2);
    assert_eq!(parse_sleep_field("2g4-l1").unwrap(), SleepField::G24Level1);
    assert_eq!(parse_sleep_field("2g4-l2").unwrap(), SleepField::G24Level2);
    for bad in ["bt-l3", "", "2g4-l3", "BT-L1", "bt_l1", " bt-l1"] {
        assert!(parse_sleep_field(bad).is_err(), "should reject {bad:?}");
    }

    let old = read_settings_block();
    // Baseline: bytes 77..=81 are 3, 10, 3, 10, debounce 8 ms.
    assert_eq!(old.sleep_minutes(SleepField::BtLevel1), 3);
    assert_eq!(old.sleep_minutes(SleepField::BtLevel2), 10);
    assert_eq!(old.sleep_minutes(SleepField::G24Level1), 3);
    assert_eq!(old.sleep_minutes(SleepField::G24Level2), 10);

    // Every captured (confirmed) option works without the experimental flag.
    for field in SleepField::ALL {
        for option in sleep_options(field) {
            if !option.confirmed {
                continue;
            }
            let (new, summary) = plan_sleep_set(&old, field, u32::from(option.minutes), false).unwrap();
            assert_eq!(new.sleep_minutes(field), option.minutes, "{field:?} {} min", option.minutes);
            assert!(!summary.contains("[experimental]"), "{summary}");
            if option.minutes == old.sleep_minutes(field) {
                assert_eq!(new, old);
                assert_eq!(
                    summary,
                    format!("Sleep {}: already {} min (no change)", field.label(), option.minutes)
                );
            } else {
                assert_only_byte_changed(&old, &new, field.offset());
                assert_eq!(
                    summary,
                    format!(
                        "Sleep {}: {} min -> {} min",
                        field.label(),
                        old.sleep_minutes(field),
                        option.minutes
                    )
                );
            }
        }
    }

    // Unchanged confirmed output (explicit).
    let (same, summary) = plan_sleep_set(&old, SleepField::BtLevel1, 3, false).unwrap();
    assert_eq!(same, old);
    assert_eq!(summary, "Sleep Bluetooth Level 1: already 3 min (no change)");

    // Uncaptured original options on 2.4G Level 1 require --experimental.
    for minutes in [10u32, 15] {
        let e = plan_sleep_set(&old, SleepField::G24Level1, minutes, false).unwrap_err();
        assert!(e.contains("--experimental"), "{e}");
        assert!(e.contains("not captured"), "{e}");

        let (new, summary) = plan_sleep_set(&old, SleepField::G24Level1, minutes, true).unwrap();
        assert_eq!(new.as_bytes()[79], minutes as u8);
        assert_only_byte_changed(&old, &new, 79);
        assert_eq!(summary, format!("Sleep 2.4G Level 1: 3 min -> {minutes} min [experimental]"));
    }

    // Non-options are rejected with or without the flag, before gating.
    for field in [SleepField::BtLevel1, SleepField::G24Level1] {
        for minutes in [0u32, 7, 256, 1000] {
            for experimental in [false, true] {
                let e = plan_sleep_set(&old, field, minutes, experimental).unwrap_err();
                assert!(e.contains("not an option"), "{field:?} {minutes} experimental={experimental}: {e}");
                assert!(e.contains(field.label()), "{e}");
            }
        }
    }

    // An unlisted raw old value is replaced only by an explicit listed choice.
    let mut raw = block86(READ86);
    raw[77] = 7;
    let unlisted = SettingsBlock::from_bytes(raw);
    let (new, summary) = plan_sleep_set(&unlisted, SleepField::BtLevel1, 10, false).unwrap();
    assert_eq!(new.as_bytes()[77], 10);
    assert_only_byte_changed(&unlisted, &new, 77);
    assert_eq!(summary, "Sleep Bluetooth Level 1: 7 min -> 10 min");
}

#[test]
fn settings_format_names_polling_debounce_and_sleep_honestly() {
    let text = format_settings(&read_settings_block());
    assert!(text.contains("polling: 500 Hz (byte 11 = 0x02)"), "{text}");
    assert!(text.contains("  debounce: 8 ms (byte 81 = 0x01)"), "{text}");
    assert!(text.contains("  sleep Bluetooth Level 1: 3 min (byte 77 = 0x03)"), "{text}");
    assert!(text.contains("  sleep Bluetooth Level 2: 10 min (byte 78 = 0x0A)"), "{text}");
    assert!(text.contains("  sleep 2.4G Level 1: 3 min (byte 79 = 0x03)"), "{text}");
    assert!(text.contains("  sleep 2.4G Level 2: 10 min (byte 80 = 0x0A)"), "{text}");
    assert!(!text.contains("[not captured]"), "{text}");
    assert!(!text.contains("unlisted"), "{text}");

    // Uncaptured but listed: 15 min on 2.4G Level 1 (byte 79).
    let mut raw = block86(READ86);
    raw[79] = 15;
    let text = format_settings(&SettingsBlock::from_bytes(raw));
    assert!(text.contains("  sleep 2.4G Level 1: 15 min (byte 79 = 0x0F) [not captured]"), "{text}");

    // Unlisted raw: 7 min on byte 77 is preserved, not offered as an option.
    let mut raw = block86(READ86);
    raw[77] = 7;
    let text = format_settings(&SettingsBlock::from_bytes(raw));
    assert!(
        text.contains("  sleep Bluetooth Level 1: unlisted 7 min (byte 77 = 0x07, preserved)"),
        "{text}"
    );

    // Unknown debounce raw code.
    let mut raw = block86(READ86);
    raw[81] = 0x03;
    let text = format_settings(&SettingsBlock::from_bytes(raw));
    assert!(text.contains("  debounce: unknown code 0x03 (byte 81)"), "{text}");
}

#[test]
fn plan_rgb_set_is_gated_by_experimental() {
    let old = read_settings_block();
    let e = plan_rgb_set(&old, 2, [0x12, 0x34, 0x56], false).unwrap_err();
    assert!(e.contains("experimental"), "{e}");

    let (new, summary) = plan_rgb_set(&old, 2, [0x12, 0x34, 0x56], true).unwrap();
    // Dpi2 is preset index 1: base 14 + 9 = 23, RGB relative offset 6 -> 29..32.
    assert_eq!(&new.as_bytes()[29..32], &[0x12, 0x34, 0x56]);
    assert_eq!(summary, "Dpi2: RGB #0000FF -> #123456 [experimental]");
    let (same, summary) = plan_rgb_set(&old, 2, [0x00, 0x00, 0xFF], true).unwrap();
    assert_eq!(same, old);
    assert_eq!(summary, "Dpi2: RGB already #0000FF (no change)");
    assert!(plan_rgb_set(&old, 6, [1, 2, 3], true).unwrap_err().contains("preset must be 1..=5"));
}

fn assert_only_record_changed(old: &KeyMapBlock, new: &KeyMapBlock, record: usize) {
    let start = record * 3;
    let diffs = diff_bytes(old.as_bytes(), new.as_bytes());
    assert!(!diffs.is_empty(), "record {record}: expected some bytes to change");
    assert!(
        diffs.iter().all(|d| (start..start + 3).contains(&d.offset)),
        "record {record}: changed bytes outside {start}..{}: {diffs:?}",
        start + 3
    );
}

#[test]
fn plan_keymap_set_changes_only_record_bytes_and_gates_by_support() {
    let old = keymap_read_block();
    let before = *old.as_bytes();
    let dpi = resolve_key_action("dpi-cycle").unwrap();
    let (new, summary) = plan_keymap_set(&old, 3, dpi, false).unwrap();
    assert_eq!(&new.as_bytes()[9..12], &[0x13, 0x03, 0x00]);
    assert_eq!(
        summary,
        "record 3: 0x101000 Forward (confirmed) -> 0x130300 DPI Cycle (confirmed)"
    );
    assert_only_record_changed(&old, &new, 3);
    assert_eq!(
        &old.as_bytes()[..24],
        &hex("100100100400100200101000100800130300A03000A03100")[..]
    );
    assert!(old.as_bytes()[24..].iter().all(|&b| b == 0));
    assert_eq!(old.as_bytes(), &before, "input block untouched");

    // Hex form resolves to the same typed action and produces the same plan.
    let (new2, summary2) = plan_keymap_set(&old, 3, resolve_key_action("0x130300").unwrap(), false).unwrap();
    assert_eq!(new2, new);
    assert_eq!(summary2, summary);

    // No change.
    let (same, summary) = plan_keymap_set(&old, 3, resolve_key_action("forward").unwrap(), false).unwrap();
    assert_eq!(same, old);
    assert_eq!(summary, "record 3: already 0x101000 Forward (confirmed) (no change)");

    // Confirmed Fire (50 ms / 2 keys): writes 14 32 02 and only that record.
    let (fire_new, fire_summary) =
        plan_keymap_set(&old, 3, resolve_key_action("fire:50:2").unwrap(), false).unwrap();
    assert_eq!(&fire_new.as_bytes()[9..12], &[0x14, 0x32, 0x02]);
    assert_only_record_changed(&old, &fire_new, 3);
    assert_eq!(
        fire_summary,
        "record 3: 0x101000 Forward (confirmed) -> 0x143202 Fire 50 ms / 2 keys (confirmed)"
    );
    let (fire_noop, fire_noop_summary) =
        plan_keymap_set(&fire_new, 3, resolve_key_action("fire:50:2").unwrap(), false).unwrap();
    assert_eq!(fire_noop, fire_new);
    assert_eq!(
        fire_noop_summary,
        "record 3: already 0x143202 Fire 50 ms / 2 keys (confirmed) (no change)"
    );

    // Confirmed keyboard key:a writes 20 00 04 and only that record.
    let (kb_new, kb_summary) = plan_keymap_set(&old, 10, resolve_key_action("key:a").unwrap(), false).unwrap();
    assert_eq!(&kb_new.as_bytes()[30..33], &[0x20, 0x00, 0x04]);
    assert_only_record_changed(&old, &kb_new, 10);
    assert_eq!(kb_summary, "record 10: empty -> 0x200004 Keyboard A (confirmed)");

    // Another confirmed fixed action: Copy on record 0.
    let (copy_new, copy_summary) = plan_keymap_set(&old, 0, resolve_key_action("copy").unwrap(), false).unwrap();
    assert_eq!(&copy_new.as_bytes()[0..3], &[0x20, 0x10, 0x06]);
    assert_only_record_changed(&old, &copy_new, 0);
    assert_eq!(
        copy_summary,
        "record 0: 0x100100 Left click (confirmed) -> 0x201006 Copy (confirmed)"
    );

    // Custom Fire (25/4) is experimental: refused without the flag, accepted with it.
    let custom_fire = resolve_key_action("fire:25:4").unwrap();
    let e = plan_keymap_set(&old, 3, custom_fire, false).unwrap_err();
    assert!(e.contains("experimental") && e.contains("Fire 25 ms / 4 keys"), "{e}");
    assert!(!e.contains("guessed"), "{e}");
    let (cf_new, cf_summary) = plan_keymap_set(&old, 3, custom_fire, true).unwrap();
    assert_eq!(&cf_new.as_bytes()[9..12], &[0x14, 0x19, 0x04]);
    assert_only_record_changed(&old, &cf_new, 3);
    assert_eq!(
        cf_summary,
        "record 3: 0x101000 Forward (confirmed) -> 0x141904 Fire 25 ms / 4 keys (experimental)"
    );

    // Ctrl+Shift+Z and Win+A are experimental keyboard actions.
    for (code, expected_bytes, display) in [
        ("ctrl+shift+key:z", [0x20, 0x03, 0x1D], "Keyboard Ctrl + Shift + Z"),
        ("win+key:a", [0x20, 0x08, 0x04], "Keyboard Win + A"),
    ] {
        let action = resolve_key_action(code).unwrap();
        let encoded = encode_key_action(action).unwrap();
        let e = plan_keymap_set(&old, 2, action, false).unwrap_err();
        assert!(e.contains("experimental") && e.contains(display), "{code}: {e}");
        assert!(!e.contains("guessed"), "{code}: {e}");
        let (new, summary) = plan_keymap_set(&old, 2, action, true).unwrap();
        assert_eq!(&new.as_bytes()[6..9], &expected_bytes, "{code}");
        assert_only_record_changed(&old, &new, 2);
        assert_eq!(
            summary,
            format!("record 2: 0x100200 Right click (live-tested) -> 0x{encoded:06X} {display} (experimental)")
        );
    }

    // Back is live-tested: refused without the flag, accepted with it.
    let back = resolve_key_action("back").unwrap();
    let e = plan_keymap_set(&old, 4, back, false).unwrap_err();
    assert!(e.contains("experimental") && e.contains("live-tested"), "{e}");
    assert!(!e.contains("guessed"), "{e}");
    let (new, summary) = plan_keymap_set(&old, 4, back, true).unwrap();
    assert_eq!(new.code(4).unwrap(), 0x100800);
    assert_eq!(summary, "record 4: already 0x100800 Back (live-tested) (no change)");
    let (new, summary) = plan_keymap_set(&old, 0, back, true).unwrap();
    assert_eq!(new.code(0).unwrap(), 0x100800);
    assert_eq!(
        summary,
        "record 0: 0x100100 Left click (confirmed) -> 0x100800 Back (live-tested)"
    );
    assert_only_record_changed(&old, &new, 0);

    // Record 42 is rejected with or without the flag.
    let left = resolve_key_action("left-click").unwrap();
    for experimental in [false, true] {
        let err = plan_keymap_set(&old, 42, left, experimental).unwrap_err();
        assert!(err.contains("0..=41"), "{err}");
    }
    // An action with no valid wire form is refused even with the flag.
    assert!(plan_keymap_set(&old, 0, KeyAction::Fire { interval_ms: 0, count: 2 }, true).is_err());
}

#[test]
fn receiver_settings_write_packets_include_handshakes_and_four_chunks() {
    const RX_WRITE_BLOCK: &str = concat!(
        "00010402000100ff000000030200010007079001ff000001",
        "000e0e20030000ff01001f1f400600ff0001002f2f800c00",
        "ffff010050500019ff00ff00000303000000000000000303",
        "0000000000030a030a0000000000",
    );
    let block = SettingsBlock::from_bytes(block86(RX_WRITE_BLOCK));
    let packets = settings_write_packets_for(&block, TransferMode::Receiver);
    let chunks = write_settings_chunks_for(&block.write_bytes(), TransferMode::Receiver);
    assert_eq!(packets.len(), 9);
    assert_eq!(chunks.len(), 4);
    assert_eq!(packets[0], handshake());
    assert_eq!(packets[1], begin());
    assert_eq!(packets[2], handshake());
    assert_eq!(&packets[3..7], &chunks[..]);
    assert_eq!(packets[7], handshake());
    assert_eq!(packets[8], end());
    // Captured first-write payload, zero-padded final 14@72 chunk: checksum
    // 0x0076 (captured stale padding gave 0x007F).
    assert_eq!(&packets[6][..8], &[0x04, 0x76, 0x00, 0x06, 0x0e, 0x48, 0x00, 0x00]);
    let req = parse_request(&packets[6]).unwrap();
    assert_eq!((req.opcode, req.len, req.offset), (OP_WRITE_SETTINGS, 14, 72));
    assert_eq!(req.payload, &block.write_bytes()[72..86]);
    assert!(packets[6][8 + 14..].iter().all(|&b| b == 0));
    assert_eq!(checksum(&packets[6]), u16::from_le_bytes([packets[6][1], packets[6][2]]));

    // Wired plan stays 4 packets and matches the existing helper.
    let wired = settings_write_packets(&block);
    assert_eq!(wired.len(), 4);
    assert_eq!(wired, settings_write_packets_for(&block, TransferMode::Wired));
}

#[test]
fn receiver_keymap_write_packets_include_two_descriptor_preludes_and_captured_handshakes() {
    let mut km = keymap_read_block();
    km.set_code(3, 0x100100).unwrap();
    let packets = keymap_write_packets_for(&km, TransferMode::Receiver);
    let chunks = write_keymap_chunks_for(km.as_bytes(), TransferMode::Receiver);
    let desc = read_descriptor_for(TransferMode::Receiver);
    assert_eq!(packets.len(), 17);
    let expected = vec![
        handshake(),
        desc[0],
        desc[1],
        handshake(),
        desc[0],
        desc[1],
        handshake(),
        begin(),
        handshake(),
        chunks[0],
        chunks[1],
        chunks[2],
        chunks[3],
        chunks[4],
        chunks[5],
        handshake(),
        end(),
    ];
    assert_eq!(packets, expected);
    assert_eq!(
        &packets[9][..8],
        &[0x04, 0x38, 0x02, 0x09, 0x18, 0x00, 0x00, 0x00]
    );
    assert_eq!(
        &packets[9][8..32],
        &hex("100100100400100200100100100800130300a03000a03100")[..]
    );

    // Wired plan stays 7 packets and matches the existing helper.
    let wired = keymap_write_packets(&km);
    assert_eq!(wired.len(), 7);
    assert_eq!(wired, keymap_write_packets_for(&km, TransferMode::Wired));
}

// ---- Macro Management CLI (2026-12-27, PROTOCOL.md 5.5) ----

fn macro_library() -> Vec<Macro> {
    vec![
        Macro {
            guid: "2026_12_27_17_22_58_250".into(),
            name: "macro_1".into(),
            events: vec![MacroEvent::key(453, 0x04, true), MacroEvent::key(0, 0x04, false)],
        },
        Macro {
            guid: "2026_12_27_17_26_56_054".into(),
            name: "macro_two".into(),
            events: vec![
                MacroEvent::key(125, 0x05, true),
                MacroEvent::key(1031, 0x05, false),
                MacroEvent::key(140, 0x06, true),
                MacroEvent::key(0, 0x06, false),
            ],
        },
    ]
}

#[test]
fn parses_macro_upload_and_macro_keymap_commands() {
    assert_eq!(
        Cli::try_parse_from(["m725-cli", "macro", "upload", "--file", "macros.json", "--experimental", "--apply"])
            .unwrap()
            .command,
        Command::Macro {
            cmd: MacroCmd::Upload { file: "macros.json".into(), experimental: true, apply: true },
            link: BatteryLink::Auto,
        }
    );
    assert_eq!(
        Cli::try_parse_from(["m725-cli", "macro", "upload", "--file", "one.mac", "--link", "receiver"])
            .unwrap()
            .command,
        Command::Macro {
            cmd: MacroCmd::Upload { file: "one.mac".into(), experimental: false, apply: false },
            link: BatteryLink::Receiver,
        }
    );
    assert_eq!(
        Cli::try_parse_from([
            "m725-cli", "keymap", "set", "--record", "4", "--code", "macro:1:stop", "--macros", "macros.json"
        ])
        .unwrap()
        .command,
        Command::Keymap {
            cmd: KeymapCmd::Set {
                record: 4,
                code: "macro:1:stop".into(),
                macros: Some("macros.json".into()),
                experimental: false,
                apply: false,
            },
            link: BatteryLink::Auto,
        }
    );
    assert_eq!(
        Cli::try_parse_from([
            "m725-cli", "keymap", "set", "--record", "3", "--code", "macro:0:times:3", "--macros", "macros.json",
            "--experimental", "--apply", "--link", "receiver"
        ])
        .unwrap()
        .command,
        Command::Keymap {
            cmd: KeymapCmd::Set {
                record: 3,
                code: "macro:0:times:3".into(),
                macros: Some("macros.json".into()),
                experimental: true,
                apply: true,
            },
            link: BatteryLink::Receiver,
        }
    );
    // Record range is still 0..=41 for macro codes.
    assert!(Cli::try_parse_from([
        "m725-cli", "keymap", "set", "--record", "42", "--code", "macro:0:regular", "--macros", "macros.json"
    ])
    .is_err());
    // `macro upload` needs --file.
    assert!(Cli::try_parse_from(["m725-cli", "macro", "upload"]).is_err());
}

#[test]
fn macro_code_resolution_covers_all_modes_and_rejects_bad_input() {
    let lib = macro_library();
    let cases = [
        ("macro:0:regular", MacroRef { index: 0, release: MacroRelease::Regular }, 0x700000u32),
        ("macro:0:stop", MacroRef { index: 0, release: MacroRelease::ReleaseStop }, 0x700001),
        ("macro:1:down", MacroRef { index: 1, release: MacroRelease::PressDown }, 0x700102),
        ("macro:0:immediate", MacroRef { index: 0, release: MacroRelease::ReleaseImmediately }, 0x700003),
        ("macro:1:times:3", MacroRef { index: 1, release: MacroRelease::Repeat(3) }, 0x710103),
        ("macro:0:times:255", MacroRef { index: 0, release: MacroRelease::Repeat(255) }, 0x7100FF),
        ("  macro:0:stop  ", MacroRef { index: 0, release: MacroRelease::ReleaseStop }, 0x700001),
    ];
    for (input, reference, code) in cases {
        let parsed = resolve_macro_code(input, &lib).unwrap();
        assert_eq!(parsed, reference, "{input}");
        assert_eq!(encode_macro_ref(parsed), Ok(code), "{input}");
    }
    // Cross-check the captured assignment bytes: m04 record 4 = 70 01 01,
    // m05 record 3 = 71 00 03.
    assert_eq!(resolve_macro_code("macro:1:stop", &lib).unwrap().index, 1);
    assert_eq!(encode_macro_ref(resolve_macro_code("macro:1:stop", &lib).unwrap()), Ok(0x700101));
    assert_eq!(encode_macro_ref(resolve_macro_code("macro:0:times:3", &lib).unwrap()), Ok(0x710003));

    let bad = [
        ("regular", "not a macro code"),
        ("", "not a macro code"),
        ("macro:", "invalid macro code"),
        ("macro:0", "invalid macro code"),
        ("macro:0:regular:1", "does not take a rate"),
        ("macro:0:times", "without a rate"),
        ("macro:0:times:", "invalid repeat rate"),
        ("macro:0:times:0", "invalid repeat rate 0"),
        ("macro:0:times:256", "invalid repeat rate"),
        ("macro:0:times:-1", "invalid repeat rate"),
        ("macro:0:times:3:4", "invalid macro code"),
        ("macro:256:regular", "expected 0..=255"),
        ("macro:-1:regular", "expected 0..=255"),
        ("macro:x:regular", "invalid macro index"),
        ("macro:0:sideways", "invalid macro release mode"),
        ("macro:2:regular", "valid indices 0..=1"),
        ("macro:255:times:1", "valid indices 0..=1"),
        ("0x700000", "not a macro code"),
    ];
    for (input, needle) in bad {
        let err = resolve_macro_code(input, &lib).unwrap_err();
        assert!(err.contains(needle), "{input:?} -> {err:?} (expected {needle:?})");
    }
    let empty = resolve_macro_code("macro:0:regular", &[]).unwrap_err();
    assert!(empty.contains("contains no macros"), "{empty}");

    // Displays: resolved name + short release, unresolved index, unknown shapes.
    assert_eq!(macro_ref_display(0x700000, &lib).as_deref(), Some("Macro macro_1 · Regular"));
    assert_eq!(macro_ref_display(0x700001, &lib).as_deref(), Some("Macro macro_1 · Release Stop"));
    assert_eq!(macro_ref_display(0x700102, &lib).as_deref(), Some("Macro macro_two · Press Down"));
    assert_eq!(macro_ref_display(0x700003, &lib).as_deref(), Some("Macro macro_1 · Release Immediately"));
    assert_eq!(macro_ref_display(0x710103, &lib).as_deref(), Some("Macro macro_two · 3 times"));
    assert_eq!(macro_ref_display(0x700500, &lib).as_deref(), Some("Macro #5 Regular (not in library)"));
    assert_eq!(macro_ref_display(0x700004, &lib), None);
    assert_eq!(macro_ref_display(0x710000, &lib), None);
    assert_eq!(macro_ref_display(0x120000, &lib), None);
    assert!(macro_ref_resolves(0x700001, &lib));
    assert!(!macro_ref_resolves(0x700200, &lib));
    assert!(!macro_ref_resolves(0x700004, &lib));
    assert!(!macro_ref_resolves(0x120000, &lib));
}

#[test]
fn plan_keymap_set_macro_changes_only_three_bytes_and_gates_experimental() {
    let lib = macro_library();
    let old = keymap_read_block();
    let reference = resolve_macro_code("macro:1:stop", &lib).unwrap();
    let (new, summary) = plan_keymap_set_macro(&old, 4, reference, &lib, false).unwrap();
    assert_eq!(new.code(4), Ok(0x700101));
    for record in 0..KEYMAP_RECORDS {
        if record != 4 {
            assert_eq!(new.code(record), old.code(record), "record {record} must not change");
        }
    }
    assert_eq!(&new.as_bytes()[12..15], &[0x70, 0x01, 0x01]);
    assert!(summary.starts_with("record 4: "), "{summary}");
    assert!(summary.contains("Macro macro_two · Release Stop"), "{summary}");

    // Already assigned -> explicit no-change summary.
    let (again, summary) = plan_keymap_set_macro(&new, 4, reference, &lib, false).unwrap();
    assert_eq!(again, new);
    assert!(summary.contains("already"), "{summary}");
    assert!(summary.contains("(no change)"), "{summary}");

    // Mode change on the same index updates only the last byte (M2/M5/M6).
    let regular = resolve_macro_code("macro:1:regular", &lib).unwrap();
    let (regular_block, summary) = plan_keymap_set_macro(&new, 4, regular, &lib, false).unwrap();
    assert_eq!(regular_block.code(4), Ok(0x700100));
    assert!(summary.contains("Macro macro_two · Release Stop -> 0x700100 Macro macro_two · Regular"), "{summary}");
    let repeat = resolve_macro_code("macro:1:times:3", &lib).unwrap();
    let (repeat_block, _) = plan_keymap_set_macro(&regular_block, 4, repeat, &lib, false).unwrap();
    assert_eq!(&repeat_block.as_bytes()[12..15], &[0x71, 0x01, 0x03]);

    // Out-of-range index, bad record and repeat 0 are refused.
    let missing = MacroRef { index: 2, release: MacroRelease::Regular };
    assert!(plan_keymap_set_macro(&old, 4, missing, &lib, false).unwrap_err().contains("not in the macro file"));
    assert!(plan_keymap_set_macro(&old, 42, reference, &lib, false).unwrap_err().contains("record must be 0..=41"));
    let zero = MacroRef { index: 0, release: MacroRelease::Repeat(0) };
    assert!(plan_keymap_set_macro(&old, 4, zero, &lib, false).unwrap_err().contains("1..=255"));

    // Experimental events inside the uploaded list require --experimental.
    let mut ex_lib = lib.clone();
    ex_lib[0].events.push(MacroEvent::key(5, 0x07, true)); // `d`, not wire-captured
    assert!(!macro_write_allowed(&ex_lib, false));
    assert!(macro_write_allowed(&ex_lib, true));
    let err = plan_keymap_set_macro(&old, 4, reference, &ex_lib, false).unwrap_err();
    assert!(err.contains("--experimental"), "{err}");
    assert!(plan_keymap_set_macro(&old, 4, reference, &ex_lib, true).is_ok());

    // Mouse middle button is experimental too; left/right and a/b/c stay confirmed.
    let mut mouse_lib = vec![Macro {
        guid: "g".into(),
        name: "clicks".into(),
        events: vec![MacroEvent::mouse(109, 1, true), MacroEvent::mouse(0, 3, false)],
    }];
    assert!(!macro_write_allowed(&mouse_lib, false));
    mouse_lib[0].events[1].button = 2;
    assert!(macro_write_allowed(&mouse_lib, false));
}

#[test]
fn macro_upload_summary_and_packets_follow_link_mode() {
    let lib = macro_library();
    let payload = build_macro_payload(&lib).unwrap();
    assert_eq!(payload.len(), 52);
    let chunks = write_macro_chunks_for(&payload, TransferMode::Receiver).unwrap();
    assert_eq!(chunks.len(), 3);
    let text = format_macro_upload(&lib, &payload, &chunks, TransferMode::Receiver);
    assert!(text.contains("macro list: 2 macro(s), 6 event(s), 52 bytes (safety limit 512 bytes)"), "{text}");
    assert!(text.contains("macro 0 \"macro_1\" (2 step(s)):"), "{text}");
    assert!(text.contains("1. A down 453 ms"), "{text}");
    assert!(text.contains("2. A up 0 ms"), "{text}");
    assert!(text.contains("macro 1 \"macro_two\" (4 step(s)):"), "{text}");
    assert!(text.contains("2. B up 1031 ms"), "{text}");
    assert!(text.contains("3. C down 140 ms"), "{text}");
    assert!(!text.contains("[experimental]"), "{text}");
    assert!(text.contains("payload hex (52 bytes): aa5534000200"), "{text}");
    assert!(text.contains("24-byte op15 chunks, 2.4 GHz receiver"), "{text}");
    assert!(text.contains("packet 0: opcode=0x15 len=24 offset=0"), "{text}");
    assert!(text.contains("packet 1: opcode=0x15 len=24 offset=24"), "{text}");
    assert!(text.contains("packet 2: opcode=0x15 len=4 offset=48"), "{text}");
    // The payload hex is the builder output (zeroed scratch bytes, not the app's garbage).
    assert!(text.contains(&hex_lower(&payload)), "{text}");
    assert!(
        hex_lower(&payload).starts_with(&format!("aa5534000200{}14002000", "0".repeat(20))),
        "{}",
        hex_lower(&payload)
    );

    // Wired: the same 52-byte payload fits in one packet (<= 56 B); a list
    // over 56 bytes is refused because wired multi-packet chunking was never
    // captured. A single 30-byte macro also fits.
    let wired52 = write_macro_chunks_for(&payload, TransferMode::Wired).unwrap();
    assert_eq!(wired52.len(), 1);
    assert_eq!((wired52[0][3], wired52[0][4], wired52[0][5], wired52[0][6]), (0x15, 52, 0, 0));
    let mut big = lib.clone();
    big.push(Macro { guid: "g".into(), name: "extra".into(), events: vec![MacroEvent::key(0, 0x04, true)] });
    let big_payload = build_macro_payload(&big).unwrap();
    assert_eq!(big_payload.len(), 62);
    let err = write_macro_chunks_for(&big_payload, TransferMode::Wired).unwrap_err();
    assert_eq!(err, MacroChunkError::WiredTooLong { len: 62, max: 56 });
    assert!(err.to_string().contains("only a single op15 packet of at most 56 bytes was captured"), "{err}");
    let one = build_macro_payload(&lib[..1]).unwrap();
    assert_eq!(one.len(), 30);
    let wired = write_macro_chunks_for(&one, TransferMode::Wired).unwrap();
    assert_eq!(wired.len(), 1);
    let text = format_macro_upload(&lib[..1], &one, &wired, TransferMode::Wired);
    assert!(text.contains("single op15 packet, wired (max 56 bytes)"), "{text}");
    assert!(text.contains("packet 0: opcode=0x15 len=30 offset=0"), "{text}");
    // Exact 64-byte wired frame report lines for payload
    // aa551e000100 00000000000000000000 1200 0200 0000 c5018a04 00000a04.
    assert!(text.contains("\n04 C7 02 15 1E 00 00 00 AA 55 1E 00 01 00 00 00\n"), "{text}");
    assert!(text.contains("\n00 00 00 00 00 00 00 00 12 00 02 00 00 00 C5 01\n"), "{text}");
    assert!(text.contains("\n8A 04 00 00 0A 04 00 00 00 00 00 00 00 00 00 00\n"), "{text}");

    // Experimental steps are flagged in the summary and gate writes.
    let ex = vec![Macro {
        guid: "g".into(),
        name: "typed".into(),
        events: vec![MacroEvent::key(12, 0x07, true), MacroEvent::mouse(3, 1, false)],
    }];
    let ex_payload = build_macro_payload(&ex).unwrap();
    let ex_chunks = write_macro_chunks_for(&ex_payload, TransferMode::Wired).unwrap();
    let text = format_macro_upload(&ex, &ex_payload, &ex_chunks, TransferMode::Wired);
    assert!(text.contains("1. D down 12 ms [experimental]"), "{text}");
    assert!(text.contains("2. Mouse Left up 3 ms"), "{text}");
    assert!(!macro_write_allowed(&ex, false));
    assert!(macro_write_allowed(&ex, true));
    assert!(macro_write_allowed(&lib, false));
}
