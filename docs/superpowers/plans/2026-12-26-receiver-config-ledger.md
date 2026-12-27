# SDD ledger — plan: docs/superpowers/plans/2026-12-26-receiver-config.md

Note: repository is not a git repo, so no worktree/commits; task checkpoints are recorded here after test runs.

Pre-flight: no shared-interface conflicts found. Task 1/2/3/4/5 interfaces match; `Event::Link` matches Task 5 consumer; `is_captured_shape(mode, ...)` matches Task 2 consumer; `open_config` / `retry_while_waking` match Task 3/4 consumers.

## Task 1 checkpoint
- `cargo test -p m725-protocol`: passed (8 test binaries; ops 14 tests incl. receiver builders/per-mode allowlist; captured 8).
- `cargo check -p m725-protocol --all-targets`: passed.
- Note: `op05 1@0` is shared by wired and receiver allowlists (existing test updated accordingly).

## Task 2 checkpoint
- `cargo test -p m725-device`: passed (selection 8, session 35; includes receiver read/write sequences, as-abort checks, timeout 5000/1000, wake retry, select_config_link).
- `cargo check -p m725-device --all-targets`: passed.

## Task 3 checkpoint
- `cargo test -p m725-cli`: passed (cli_logic 43 tests; includes `config_commands_accept_link_override`, receiver settings 9-packet plan, receiver keymap 17-packet plan).
- `cargo run -q -p m725-cli -- --help` and `read --help`: verified (--link appears on config commands and subcommands).
- `cargo check -p m725-cli --all-targets`: passed.

## Task 4 checkpoint
- `cargo test -p m725-gui --test worker --test demo`: passed (worker 16, demo 2; includes receiver link reporting, wake retry Busy events, wired no-retry, apply wake + receiver stale key-map warning, link change between commands).
- `cargo check -p m725-gui --all-targets`: passed (temporary `Event::Link(_) => {}` arm in app.rs until Task 5).

## Task 5 checkpoint
- `cargo test -p m725-gui`: passed (lib tests include new `connection_labels_distinguish_usb_and_receiver`; integration: backup_store 7, demo 2, model 22, profile_store 8, theme 17, worker 16; doc 0).
- `cargo check -p m725-gui --all-targets`: passed.
- Event::Link handled in App (`link: Option<LinkKind>`), cleared on Refreshed(Err); sidebar shows link label, version `v0.1`; Overview hero pill uses `connected_pill_text`; disconnected copy updated.

## Task 6 checkpoint
- Docs updated: PROTOCOL.md (sections 1, 3, 4 opAA, 5.6 implementation status, 7, 8), PRODUCT.md (purpose, operating context, capabilities, evidence), docs/phase6-gui.md (running, known limits, new receiver-support section), crate Cargo.toml descriptions (cli/device/gui/protocol).
- `rg` check: remaining "not implemented" hits are macro/0x15/0x70 items only; no stale "receiver not implemented"/"wired only"/"wireless dongle" text (historical phase7 section mentions "wireless mode" as unavailable in that pass only).
- `cargo test --workspace`: 268 passed, 0 failed (26 suites).
- `cargo check --workspace --all-targets`: clean, no warnings.

## Task 7 checkpoints
- Step 1: `cargo test --workspace`: 268 passed, 0 failed (26 suites); `cargo check --workspace --all-targets`: clean.
- Step 2 (read-only, receiver only, original app closed): `list` shows receiver config collection PID 0x226F usage 0xFF1C:0x0092; `read --link receiver` and auto `read` succeed with receiver shapes (polling 500 Hz, debounce 6 ms, DPI 400/750/1600/2400/4050, baseline keymap, descriptor aa55...); `read --link wired` fails exit 1 with wired-not-found. Backup `read-receiver-2026-12-26.txt` differs from the Dec 25 baseline only at settings byte 81: 0x00 (6 ms) vs 0x01 (8 ms); decoder matches captured receiver read. Logs: captures/live-receiver-verification/read-receiver.log.
- Step 3 (CLI settings write over receiver, explicit approval before each --apply):
  - Dry-run `polling set --rate 1000 --link receiver`: 9 zero-padded packets, byte 11 0x02 -> 0x03, final `op06 14@72` header `04 76 00 06 0E 48 00 00` (checksum 0x0076 vs captured stale-padded 0x007F). Approved -> `--apply` exit 0, read-back verification exact match (`polling-1000-apply.log`). Fresh read: polling 1000 Hz (`read-receiver-1000hz.log`). Original app showed Wi-Fi receiver icon, 93%, USB report rate 1000 HZ (`polling-1000-original-app.png`); app closed.
  - Dry-run restore `--rate 500`: 9 packets, first op06 header `04 C9 02 06 18 00 00 00`, byte 11 0x03 -> 0x02. Approved -> `--apply` exit 0, read-back exact match (`polling-500-restore-apply.log`); fresh read 500 Hz (`read-receiver-500hz-restored.log`).
- Step 4 (CLI key-map write over receiver, explicit approval before each --apply):
  - Dry-run `keymap set --record 3 --code left-click --link receiver`: 17 zero-padded packets (op09 24@0 header `04 38 02 09 18 00 00 00` + payload record 3 = 10 01 00; other op09 chunks zero; two op03 24@0+10@24 preludes; opAA x4; op01/op02). Approved -> `--apply` exit 0, all packets echoed; op07 read-back stayed at the pre-write block (same stale quirk as wired) (`keymap-leftclick-apply.log`). User physically pressed the Forward side button -> performed Left click.
  - Dry-run restore `--record 3 --code forward`: CLI reported "already 0x101000 Forward (confirmed) (no change)" due to stale read-back but still queued the full 17-packet write; first op09 header `04 47 02 09 18 00 00 00`, record 3 = 10 10 00. Approved -> `--apply` exit 0, acknowledged, read-back verification exact match (`keymap-forward-restore-apply.log`). User physically pressed the side button -> no longer left-clicks.
- Step 5 (GUI over receiver, explicit approval per Apply):
  - `m725-gui` over receiver: pill `Connected · 2.4 GHz receiver`, sidebar `2.4 GHz receiver`; staged polling 1000 Hz (1 pending change, previous 500 Hz). Showed exact same 9 zero-padded packets; approved GUI Apply -> `Applied` toast, `No pending changes` (`gui-receiver.png`). Fresh CLI read: polling 1000 Hz (`gui-applied-read.log`). Original app: receiver icon, 92%, USB report rate 1000 HZ (`gui-receiver-original-app-1000.png`); closed.
  - Staged 500 Hz; showed exact restore packets; approved GUI Apply -> `Applied`; clean screenshot `gui-receiver-restored.png` (500 Hz ON MOUSE, No pending changes); fresh CLI read 500 Hz (`gui-restored-read.log`).
  - Copy fix: sidebar subtitle changed from static `Redragon M725-LIT · Wired` to neutral `Redragon M725-LIT` in crates/m725-gui/src/app.rs; rebuilt GUI; tests pass.
  - GUI closed.
- Step 6 (auto link selection, both links attached):
  - User plugged the USB charging cable into the mouse (receiver stays in PC). `list`: both PID 0x226E [WIRED CONFIG] and PID 0x226F [RECEIVER CONFIG]; auto `read` and `read --link wired` exit 0; `battery` auto: `link: wired (PID 0x226E)`, 93%, charging (`both-links-cli.log`). GUI showed `Connected · USB cable`, sidebar `USB cable`, subtitle `Redragon M725-LIT` (`gui-wired-auto.png`).
  - User unplugged the cable (receiver only). `list`: only receiver config; `battery` auto: `link: 2.4 GHz receiver (PID 0x226F)`, 96%, not charging; auto `read` exit 0 (`receiver-only-after-unplug-cli.log`). GUI `Read from mouse`: pill `Connected · 2.4 GHz receiver`, sidebar `2.4 GHz receiver` (`gui-receiver-after-refresh.png`). GUI closed.
- Step 7 (cleanup/docs/final checks):
  - Processes: no Redragon/m725-gui/m725-cli/USBPcap running; `.impeccable` absent (`Test-Path` False).
  - Docs updated: PROTOCOL.md (sections 1, 2.3, 3, 5.2, 5.6 incl. Live verification, 7, 8), docs/phase6-gui.md receiver section, captures/INDEX.md live verification table, captures/battery/readings.txt live note.
  - Final `cargo test --workspace`: 268 passed, 0 failed (26 suites); `cargo check --workspace --all-targets`: clean (exit 0).
  - Plan checkboxes marked complete. Mouse left at polling 500 Hz, debounce 6 ms, record 3 Forward, receiver only attached.

## Follow-up: soft-spot closure (2026-12-26, after Task 7)
- Docs: `docs/receiver-config-design.md` header updated from "proposed, awaiting approval" to implemented and live-verified over the 2.4 GHz receiver (pointing to PROTOCOL 5.6, docs/phase6-gui.md and this ledger; original proposal text kept as historical context).
- Live wake retry (CLI): with the mouse asleep/off, receiver-only, original app and GUI closed, `m725-cli read --link receiver` (30 s default wake deadline) printed 5 `waiting for the wireless mouse to wake (receiver wake handshake not ready: reply byte 8 was 0x00, expected 0xFF (wireless mouse may be asleep)); retrying for up to 30s...` lines and then completed the full read once the mouse was woken (polling 500 Hz, debounce 6 ms, DPI 400/750/1600/2400/4050, baseline keymap, descriptor). Log: `captures/live-receiver-verification/wake-cli.log`.
- Live wake retry (GUI): `m725-gui` launched with the mouse asleep showed `Talking to the mouse...` in the sidebar and `Waiting for the wireless mouse to wake (receiver wake handshake not ready: reply byte 8 was 0x00, expected 0xFF ...)` in the bottom status bar (`gui-receiver-wake-busy.png`). On the first run the mouse was not woken before the deadline: the GUI ended in its bounded 30 s timeout state `Mouse not connected` with the handshake error and a `Try again` button (`gui-receiver-wake-timeout.png`). On the timed retry (mouse woken before the deadline) the snapshot loaded over the receiver: `Connected · 2.4 GHz receiver`, sidebar `2.4 GHz receiver`, polling 500 Hz, 6 ms debounce (`gui-receiver-wake-loaded.png`).
- Live hot-plug refresh (GUI): in an already-open `m725-gui` over the receiver, charging cable plugged into the mouse (receiver still in PC) and `Read from mouse` clicked -> pill `Connected · USB cable`, sidebar `USB cable` (`gui-hotplug-wired.png`). Cable unplugged and `Read from mouse` clicked -> pill `Connected · 2.4 GHz receiver`, sidebar `2.4 GHz receiver` (`gui-hotplug-receiver.png`); CLI `battery` auto: `link: 2.4 GHz receiver (PID 0x226F)`, 98%, not charging (`hotplug-battery.log`).
- Note: an `m725-gui.exe` process (PID 6320, started 22:53) that was not launched by the checks was found running before the wake tests; user approved closing it. All checks then used freshly launched GUI instances with `M725_GUI_DATA_DIR=$env:TEMP\m725-live-receiver`; GUI closed and verified gone afterwards.
- Docs updated with follow-up evidence: PROTOCOL.md 5.6 live verification bullets + "Not verified live" wording (5000 ms per-transfer timeout still GUESSED; wake retry and 30 s host wake deadline exercised), docs/phase6-gui.md receiver section, captures/INDEX.md table rows, captures/battery/readings.txt. No product code changed; test counts remain 268 passed / 0 failed (26 suites), cargo check clean.
- Final state: no Redragon/m725-gui/m725-cli/USBPcap processes running; `.impeccable` absent; receiver only attached (charging cable unplugged); mouse at polling 500 Hz, debounce 6 ms, record 3 Forward.
