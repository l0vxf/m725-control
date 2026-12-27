//! `m725-cli` binary: the only place that opens the mouse.
//!
//! Config and battery commands open the wired collection or the 2.4 GHz
//! receiver (`--link auto` prefers wired when both are present). Every write
//! command defaults to a dry run that prints the byte diff and the exact
//! 64-byte packets for the active link. With `--apply` it writes, then reads
//! back and checks the result before reporting success.

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use clap::Parser;
use m725_cli::*;
use m725_device::{
    list_devices, open_config, retry_while_waking, HidTransport, Link, LinkKind, LinkPreference, SessionError,
    DEFAULT_WAKE_TIMEOUT_SECS, WAKE_RETRY_PAUSE,
};
use m725_protocol::{
    action_display, build_macro_payload, parse_macros_file, write_macro_chunks_for, KeyMapBlock, SettingsBlock,
};

fn main() {
    if let Err(message) = run() {
        eprintln!("error: {message}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let cli = Cli::parse();
    match cli.command {
        Command::List => cmd_list(),
        Command::Read { link } => cmd_read(link),
        Command::Backup { out, link } => cmd_backup(&out, link),
        Command::Restore { input, apply, link } => cmd_restore(&input, apply, link),
        Command::Dpi { cmd, link } => cmd_dpi(cmd, link),
        Command::Polling { cmd, link } => cmd_polling(cmd, link),
        Command::Debounce { cmd, link } => cmd_debounce(cmd, link),
        Command::Sleep { cmd, link } => cmd_sleep(cmd, link),
        Command::Rgb { cmd, link } => cmd_rgb(cmd, link),
        Command::Keymap { cmd, link } => cmd_keymap(cmd, link),
        Command::Macro { cmd, link } => cmd_macro(cmd, link),
        Command::Battery { link, wake_timeout } => cmd_battery(link, wake_timeout),
    }
}

fn cmd_battery(link_choice: BatteryLink, wake_timeout_secs: u64) -> Result<(), String> {
    let (mut link, kind) = open(link_choice.into())?;
    let deadline = Instant::now() + Duration::from_secs(wake_timeout_secs);
    let mut retries: u32 = 0;
    let reading = retry_while_waking(
        kind,
        deadline,
        WAKE_RETRY_PAUSE,
        |err| {
            retries += 1;
            if retries == 1 || retries % 10 == 0 {
                eprintln!(
                    "waiting for the wireless mouse to wake ({err}); retrying for up to {wake_timeout_secs}s..."
                );
            }
        },
        || link.read_battery_once(kind),
    )
    .map_err(|e| e.to_string())?;
    println!("{}", format_battery_report(kind, &reading));
    Ok(())
}

/// Retry a whole initial read while a wireless mouse/receiver wakes, bounded
/// by [`DEFAULT_WAKE_TIMEOUT_SECS`]. Wired reads never retry.
fn with_wake_retry<T, F>(kind: LinkKind, op: F) -> Result<T, String>
where
    F: FnMut() -> Result<T, SessionError>,
{
    let deadline = Instant::now() + Duration::from_secs(DEFAULT_WAKE_TIMEOUT_SECS);
    let mut retries: u32 = 0;
    retry_while_waking(
        kind,
        deadline,
        WAKE_RETRY_PAUSE,
        |err| {
            retries += 1;
            if retries == 1 || retries % 10 == 0 {
                eprintln!(
                    "waiting for the wireless mouse to wake ({err}); retrying for up to {DEFAULT_WAKE_TIMEOUT_SECS}s..."
                );
            }
        },
        op,
    )
    .map_err(|e| e.to_string())
}

fn open(preference: LinkPreference) -> Result<(Link<HidTransport>, LinkKind), String> {
    let (transport, kind) = open_config(preference).map_err(|e| e.to_string())?;
    Ok((Link::for_link(transport, kind), kind))
}

fn cmd_list() -> Result<(), String> {
    let devices = list_devices().map_err(|e| e.to_string())?;
    if devices.is_empty() {
        println!("no Redragon (VID 0x320F) HID devices found");
        return Ok(());
    }
    for device in &devices {
        println!("{}", format_device_summary(device));
    }
    Ok(())
}

fn cmd_read(link_choice: BatteryLink) -> Result<(), String> {
    let (mut link, kind) = open(link_choice.into())?;
    let snapshot = with_wake_retry(kind, || link.read_all())?;
    println!("{}", format_settings(&snapshot.settings));
    println!("{}", format_keymap(&snapshot.keymap));
    let magic_state = if snapshot.descriptor.magic_ok() {
        "expected AA55 magic"
    } else {
        "UNEXPECTED magic"
    };
    println!(
        "descriptor: magic 0x{:04X} ({magic_state}), 34 raw bytes (fields beyond magic UNKNOWN):",
        snapshot.descriptor.magic()
    );
    println!("  {}", hex_lower(snapshot.descriptor.as_bytes()));
    Ok(())
}

fn cmd_backup(out: &str, link_choice: BatteryLink) -> Result<(), String> {
    if Path::new(out).exists() {
        return Err(format!(
            "refusing to overwrite existing file {out:?}; pass a new --out path"
        ));
    }
    let (mut link, kind) = open(link_choice.into())?;
    let snapshot = with_wake_retry(kind, || link.read_all())?;
    let backup = Backup::from_snapshot(&snapshot);
    fs::write(out, backup.to_text()).map_err(|e| format!("could not write backup {out:?}: {e}"))?;
    println!("backup written to {out}");
    println!("{}", format_settings(&snapshot.settings));
    println!("{}", format_keymap(&snapshot.keymap));
    println!(
        "descriptor magic 0x{:04X}, bytes {}",
        snapshot.descriptor.magic(),
        hex_lower(snapshot.descriptor.as_bytes())
    );
    Ok(())
}

fn cmd_restore(input: &str, apply: bool, link_choice: BatteryLink) -> Result<(), String> {
    let text = fs::read_to_string(input).map_err(|e| format!("could not read backup {input:?}: {e}"))?;
    let target = Backup::from_text(&text).map_err(|e| format!("invalid backup {input:?}: {e}"))?;

    let (mut link, kind) = open(link_choice.into())?;
    let current_settings = with_wake_retry(kind, || link.read_settings())?;
    let current_keymap = with_wake_retry(kind, || link.read_keymap())?;

    let settings_differ = current_settings.as_bytes() != target.settings.as_bytes();
    let keymap_readback_differs = current_keymap.as_bytes() != target.keymap.as_bytes();

    println!("restore from {input:?}");
    println!("settings diff (current -> backup):");
    println!(
        "{}",
        format_diff(current_settings.as_bytes(), target.settings.as_bytes())
    );
    println!("keymap diff (current read-back -> backup):");
    println!(
        "{}",
        format_diff(current_keymap.as_bytes(), target.keymap.as_bytes())
    );
    println!(
        "(the descriptor is stored in the backup for reference; it has no write path and is never written)"
    );

    if !settings_differ && !keymap_readback_differs {
        println!(
            "settings and key-map read-back already match the backup; the key map is still rewritten on --apply because op07 key-map read-back can be stale after an earlier key-map write."
        );
    }

    if settings_differ {
        println!("settings write packets:");
        println!(
            "{}",
            format_packets(&settings_write_packets_for(&target.settings, kind.transfer_mode()))
        );
    }
    println!("keymap write packets (always written on --apply; op07 read-back may be stale):");
    println!(
        "{}",
        format_packets(&keymap_write_packets_for(&target.keymap, kind.transfer_mode()))
    );

    if !apply {
        println!("dry run: no changes written. Re-run with --apply to write these packets and verify by reading back.");
        return Ok(());
    }

    if settings_differ {
        link.write_settings(&target.settings).map_err(|e| e.to_string())?;
        let read_back = link.read_settings().map_err(|e| e.to_string())?;
        report_settings_readback(&target.settings, &read_back)?;
    }
    link.write_keymap(&target.keymap).map_err(|e| e.to_string())?;
    let read_back = link.read_keymap().map_err(|e| e.to_string())?;
    report_keymap_readback(&current_keymap, &target.keymap, &read_back)?;
    println!("restore complete");
    Ok(())
}

fn cmd_dpi(cmd: DpiCmd, link_choice: BatteryLink) -> Result<(), String> {
    let (mut link, kind) = open(link_choice.into())?;
    let old = with_wake_retry(kind, || link.read_settings())?;
    match cmd {
        DpiCmd::Set {
            preset,
            dpi,
            experimental,
            apply,
        } => {
            let (new, summary) = plan_dpi_set(&old, preset, dpi, experimental)?;
            apply_or_dry_run_settings(&mut link, kind, &old, &new, apply, &summary)
        }
        DpiCmd::Enable { preset, apply } => {
            let (new, summary) = plan_dpi_enable(&old, preset, true)?;
            apply_or_dry_run_settings(&mut link, kind, &old, &new, apply, &summary)
        }
        DpiCmd::Disable { preset, apply } => {
            let (new, summary) = plan_dpi_enable(&old, preset, false)?;
            apply_or_dry_run_settings(&mut link, kind, &old, &new, apply, &summary)
        }
        DpiCmd::Active { preset, apply } => {
            let (new, summary) = plan_active_preset(&old, preset)?;
            apply_or_dry_run_settings(&mut link, kind, &old, &new, apply, &summary)
        }
    }
}

fn cmd_polling(cmd: PollingCmd, link_choice: BatteryLink) -> Result<(), String> {
    match cmd {
        PollingCmd::Set { rate, apply } => {
            // Validate the rate before opening the device so a typo never
            // touches the mouse.
            resolve_polling_rate(rate)?;
            let (mut link, kind) = open(link_choice.into())?;
            let old = with_wake_retry(kind, || link.read_settings())?;
            let (new, summary) = plan_polling_set(&old, rate)?;
            apply_or_dry_run_settings(&mut link, kind, &old, &new, apply, &summary)
        }
    }
}

fn cmd_debounce(cmd: DebounceCmd, link_choice: BatteryLink) -> Result<(), String> {
    match cmd {
        DebounceCmd::Set { ms, apply } => {
            // Validate before opening the device so a typo never touches the mouse.
            if !matches!(ms, 6 | 8 | 12) {
                return Err(format!("unsupported debounce {ms} ms; supported values: 6, 8, 12"));
            }
            let (mut link, kind) = open(link_choice.into())?;
            let old = with_wake_retry(kind, || link.read_settings())?;
            let (new, summary) = plan_debounce_set(&old, ms)?;
            apply_or_dry_run_settings(&mut link, kind, &old, &new, apply, &summary)
        }
    }
}

fn cmd_sleep(cmd: SleepCmd, link_choice: BatteryLink) -> Result<(), String> {
    match cmd {
        SleepCmd::Set {
            field,
            minutes,
            experimental,
            apply,
        } => {
            // Resolve and validate the field/option before opening the device.
            let field = parse_sleep_field(&field)?;
            let options = m725_protocol::sleep_options(field);
            match options.iter().copied().find(|option| u32::from(option.minutes) == minutes) {
                None => {
                    let list = options
                        .iter()
                        .map(|option| option.minutes.to_string())
                        .collect::<Vec<_>>()
                        .join(", ");
                    return Err(format!(
                        "Sleep {}: {} min is not an option for {}; options are: {}",
                        field.label(),
                        minutes,
                        field.label(),
                        list
                    ));
                }
                Some(option) if !option.confirmed && !experimental => {
                    return Err(format!(
                        "Sleep {}: {} min was not captured; pass --experimental to use this uncaptured sleep option",
                        field.label(),
                        minutes
                    ));
                }
                Some(_) => {}
            }
            let (mut link, kind) = open(link_choice.into())?;
            let old = with_wake_retry(kind, || link.read_settings())?;
            let (new, summary) = plan_sleep_set(&old, field, minutes, experimental)?;
            apply_or_dry_run_settings(&mut link, kind, &old, &new, apply, &summary)
        }
    }
}

fn cmd_rgb(cmd: RgbCmd, link_choice: BatteryLink) -> Result<(), String> {
    match cmd {
        RgbCmd::Set {
            preset,
            color,
            experimental,
            apply,
        } => {
            // Validate inputs before opening the device so a typo or a missing
            // experimental flag never touches the mouse.
            let rgb = parse_rgb(&color)?;
            if !experimental {
                return Err(format!(
                    "writing RGB for Dpi{preset} is experimental (only fixed per-preset colours were captured); pass --experimental to allow it"
                ));
            }
            let (mut link, kind) = open(link_choice.into())?;
            let old = with_wake_retry(kind, || link.read_settings())?;
            let (new, summary) = plan_rgb_set(&old, preset, rgb, experimental)?;
            apply_or_dry_run_settings(&mut link, kind, &old, &new, apply, &summary)
        }
    }
}

fn cmd_macro(cmd: MacroCmd, link_choice: BatteryLink) -> Result<(), String> {
    match cmd {
        MacroCmd::Upload {
            file,
            experimental,
            apply,
        } => {
            // Validate the file, build the payload and check the experimental
            // gate before opening the device, so bad input sends nothing.
            let text = fs::read_to_string(&file)
                .map_err(|e| format!("could not read macro file {file:?}: {e}"))?;
            let library = parse_macros_file(&text)
                .map_err(|e| format!("invalid macro file {file:?}: {e}"))?;
            let payload = build_macro_payload(&library)
                .map_err(|e| format!("invalid macro list: {e}; nothing was sent"))?;
            if !macro_write_allowed(&library, experimental) {
                return Err("the macro file contains events outside the confirmed set (only keyboard a/b/c and mouse left/right were captured); pass --experimental to write it".into());
            }
            let (mut link, kind) = open(link_choice.into())?;
            let mode = kind.transfer_mode();
            let chunks = write_macro_chunks_for(&payload, mode).map_err(|e| e.to_string())?;
            println!("{file}:");
            print!("{}", format_macro_upload(&library, &payload, &chunks, mode));
            if !apply {
                println!("dry run: nothing written. Re-run with --apply to upload these packets (there is no macro read-back to verify afterwards).");
                return Ok(());
            }
            link.upload_macros(&payload)
                .map_err(|e| format!("macro upload failed: {e}"))?;
            println!(
                "macro list uploaded: {} byte(s) in {} packet(s), all echoed by the device (no read-back exists)",
                payload.len(),
                chunks.len()
            );
            Ok(())
        }
    }
}

fn cmd_keymap(cmd: KeymapCmd, link_choice: BatteryLink) -> Result<(), String> {
    match cmd {
        KeymapCmd::Set {
            record,
            code,
            macros,
            experimental,
            apply,
        } => {
            if code.trim().starts_with("macro:") {
                return set_macro_keymap(record, &code, macros.as_deref(), experimental, apply, link_choice);
            }
            if macros.is_some() {
                return Err(
                    "--macros is only used with a macro:<index>:<mode>[:<rate>] code; nothing was sent"
                        .into(),
                );
            }
            // Resolve and gate the action before opening the device so a bad
            // code or a missing --experimental never touches the mouse.
            let action = resolve_key_action(&code)?;
            if !action_write_allowed(action, experimental) {
                return Err(format!(
                    "key action {} is not confirmed; pass --experimental to write it",
                    action_display(action)
                ));
            }
            let (mut link, kind) = open(link_choice.into())?;
            let old = with_wake_retry(kind, || link.read_keymap())?;
            let (new, summary) = plan_keymap_set(&old, record as usize, action, experimental)?;
            apply_or_dry_run_keymap(&mut link, kind, &old, &new, apply, &summary)
        }
    }
}

/// Assign a `macro:<index>:<mode>[:<rate>]` code. The macro list file is
/// validated before the device is opened; with `--apply` the whole list is
/// uploaded (`op15`) before the key map (`op09`) is written.
fn set_macro_keymap(
    record: u8,
    code: &str,
    macros_path: Option<&str>,
    experimental: bool,
    apply: bool,
    link_choice: BatteryLink,
) -> Result<(), String> {
    let Some(macros_path) = macros_path else {
        return Err(
            "macro key codes need --macros <FILE> (the macro list that will be uploaded); nothing was sent"
                .into(),
        );
    };
    let text = fs::read_to_string(macros_path)
        .map_err(|e| format!("could not read macro file {macros_path:?}: {e}"))?;
    let library = parse_macros_file(&text)
        .map_err(|e| format!("invalid macro file {macros_path:?}: {e}"))?;
    let reference = resolve_macro_code(code, &library)?;
    let payload = build_macro_payload(&library)
        .map_err(|e| format!("invalid macro list: {e}; nothing was sent"))?;
    if !macro_write_allowed(&library, experimental) {
        return Err("the macro file contains events outside the confirmed set (only keyboard a/b/c and mouse left/right were captured); pass --experimental to write it".into());
    }
    let (mut link, kind) = open(link_choice.into())?;
    let mode = kind.transfer_mode();
    let macro_chunks = write_macro_chunks_for(&payload, mode).map_err(|e| e.to_string())?;
    let old = with_wake_retry(kind, || link.read_keymap())?;
    let (new, summary) = plan_keymap_set_macro(&old, record as usize, reference, &library, experimental)?;
    println!("{summary}");
    println!("{macros_path}:");
    print!("{}", format_macro_upload(&library, &payload, &macro_chunks, mode));
    println!("keymap byte diff (current read-back -> new):");
    println!("{}", format_diff(old.as_bytes(), new.as_bytes()));
    println!("keymap write packets:");
    println!(
        "{}",
        format_packets(&keymap_write_packets_for(&new, mode))
    );
    if !apply {
        println!("dry run: nothing written. Re-run with --apply to upload the macro list and then write the key map.");
        return Ok(());
    }
    link.upload_macros(&payload).map_err(|e| {
        format!("macro upload failed: {e}; the key map was not written")
    })?;
    println!(
        "macro list uploaded: {} byte(s) in {} packet(s), all echoed by the device",
        payload.len(),
        macro_chunks.len()
    );
    link.write_keymap(&new)
        .map_err(|e| format!("key map write failed after macro upload: {e}"))?;
    let read_back = link.read_keymap().map_err(|e| e.to_string())?;
    report_keymap_readback(&old, &new, &read_back)
}

fn apply_or_dry_run_settings(
    link: &mut Link<HidTransport>,
    kind: LinkKind,
    old: &SettingsBlock,
    new: &SettingsBlock,
    apply: bool,
    summary: &str,
) -> Result<(), String> {
    println!("{summary}");
    if new == old {
        println!("no change needed; nothing written");
        return Ok(());
    }
    println!("settings byte diff (current -> new):");
    println!("{}", format_diff(old.as_bytes(), new.as_bytes()));
    println!("write packets (note the captured write template at bytes 61, 62, 70, 71 = 0x03):");
    println!(
        "{}",
        format_packets(&settings_write_packets_for(new, kind.transfer_mode()))
    );
    if !apply {
        println!("dry run: no changes written. Re-run with --apply to write these packets and verify by reading back.");
        return Ok(());
    }
    link.write_settings(new).map_err(|e| e.to_string())?;
    let read_back = link.read_settings().map_err(|e| e.to_string())?;
    report_settings_readback(new, &read_back)
}

fn apply_or_dry_run_keymap(
    link: &mut Link<HidTransport>,
    kind: LinkKind,
    old: &KeyMapBlock,
    new: &KeyMapBlock,
    apply: bool,
    summary: &str,
) -> Result<(), String> {
    println!("{summary}");
    println!("keymap byte diff (current read-back -> new):");
    println!("{}", format_diff(old.as_bytes(), new.as_bytes()));
    println!("write packets:");
    println!(
        "{}",
        format_packets(&keymap_write_packets_for(new, kind.transfer_mode()))
    );
    if new == old {
        println!(
            "note: key-map read-back already matches this block, but op07 read-back can be stale after an earlier key-map write; --apply still writes the full block."
        );
    }
    if !apply {
        println!("dry run: no changes written. Re-run with --apply to write these packets.");
        return Ok(());
    }
    link.write_keymap(new).map_err(|e| e.to_string())?;
    let read_back = link.read_keymap().map_err(|e| e.to_string())?;
    report_keymap_readback(old, new, &read_back)
}

fn report_settings_readback(expected: &SettingsBlock, read_back: &SettingsBlock) -> Result<(), String> {
    let wire = expected.write_bytes();
    match verify_settings_readback(&wire, read_back.as_bytes()) {
        ReadbackVerdict::Exact => {
            println!("read-back verification: exact match");
            Ok(())
        }
        ReadbackVerdict::OnlyWriteTemplateDiffers(diffs) => {
            println!(
                "read-back verification: all setting bytes match; the write-template bytes read back as 0x00 instead of the 0x03 that was sent:"
            );
            for d in diffs {
                println!(
                    "  byte {} (0x{:02X}): sent 0x{:02X}, read 0x{:02X}",
                    d.offset, d.offset, d.old, d.new
                );
            }
            Ok(())
        }
        ReadbackVerdict::Mismatch(diffs) => Err(format!(
            "read-back verification FAILED: {} byte(s) differ from what was written:\n{}",
            diffs.len(),
            format_diff(&wire, read_back.as_bytes())
        )),
    }
}

fn report_keymap_readback(
    previous: &KeyMapBlock,
    expected: &KeyMapBlock,
    read_back: &KeyMapBlock,
) -> Result<(), String> {
    match classify_keymap_readback(previous.as_bytes(), expected.as_bytes(), read_back.as_bytes()) {
        KeymapReadbackVerdict::Exact => {
            println!("read-back verification: exact match");
            Ok(())
        }
        KeymapReadbackVerdict::StaleEqualsPrevious => {
            println!(
                "key-map write acknowledged by device (all packets echoed); read-back still shows the pre-write block."
            );
            println!(
                "known device quirk: op07 key-map read-back stays stale after op09 writes (live-verified 2026-12-25: the mapping did take effect on the mouse and persisted across a reconnect). Read-back cannot confirm the new mapping."
            );
            Ok(())
        }
        KeymapReadbackVerdict::Mismatch(diffs) => Err(format!(
            "read-back verification FAILED: read-back is neither the written block nor the pre-write block; {} byte(s) differ from what was written:\n{}",
            diffs.len(),
            format_diff(expected.as_bytes(), read_back.as_bytes())
        )),
    }
}
