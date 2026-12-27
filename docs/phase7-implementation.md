# Phase 7 implementation - confirmed features

> Later updates (2026-12-27, see `docs/phase6-gui.md` "Button actions
> complete, profile tools and Quick mouse setup"): the curated keyboard table
> is now 106 keys (every non-modifier record of the original app's `0x2D0380`
> table), and DPI + / DPI -, the other 16 multimedia entries and the other
> Office actions are offered as `Support::Experimental` in the protocol/CLI
> and directly in the GUI. The "79-key table" and "other multimedia/Office
> unavailable" lines below describe the Phase 7 checkpoint only. Macros and
> `0x15` remain unimplemented.

Status: **implemented and verified (2026-12-26)** with unit/integration tests,
a warning-free release build, hardware-free demo screenshots, and - after
separate explicit user approval - live CLI and GUI sessions on the wired mouse
(every settings write read back exact; all key-map writes acknowledged and the
mouse restored byte-identical; remapped actions physically confirmed by button
presses - Volume +, keyboard A, Ctrl+B and Fire 50 ms / 2 keys; UI Automation
tree inspected; see "Live hardware verification" below).

Live hardware was touched only after approval. The stale key-map read-back on
this firmware is never treated as verification of a write: the application
reports what it wrote and asks the user to verify by pressing the button. A
physical press was observed for Volume +, keyboard A, Ctrl+B and Fire (50 ms /
2 keys) on the Forward side button; physical output of the other actions,
keyboard combinations and Fire parameters was not observed. A full
screen-reader speech session (Narrator/NVDA) was not run (user skipped it) and
Linux is unavailable here (no WSL or Linux target installed).

- Design: `docs/superpowers/specs/2026-12-26-phase7-confirmed-features-design.md`
  (Approach B - confirmed features plus focused Experimental extensions).
- Plan: `docs/superpowers/plans/2026-12-26-phase7-confirmed-features.md`.
- Capture evidence: `docs/parity-capture-findings.md`, `PROTOCOL.md`
  (5.1, 5.2, 5.5, Appendix A), `captures/INDEX.md`.
- GUI behaviour and screenshot review: `docs/phase6-gui.md`
  ("Phase 7 confirmed features").

No new opcode, chunk shape, write path, dependency or `Cargo.toml` change was
introduced. `m725-device`, the GUI worker, the settings write template and
the existing backup/apply pipeline are unchanged.

> **GUI revision (2026-12-26, later on the same day):** the GUI no longer has
> an Experimental toggle or review modal, applies pending edits directly, and
> creates backups only on demand. Every protocol/CLI gating rule below still
> holds for `m725-protocol` and `m725-cli`; in the GUI every offered setting
> and action applies unconditionally, Restore/Load write immediately (with the
> pending-edit confirmation kept), backups can be deleted after confirmation,
> and legacy `pre-apply-*` files are listed as ordinary backups. See
> `docs/phase6-gui.md`, "Current GUI behaviour (2026-12-26 revision)".

## Protocol additions (`m725-protocol`)

### Settings block (`settings.rs`; 86 bytes, `op05`/`op06`)

Offsets: `SLEEP_BT_L1_OFFSET = 77`, `SLEEP_BT_L2_OFFSET = 78`,
`SLEEP_G24_L1_OFFSET = 79`, `SLEEP_G24_L2_OFFSET = 80`,
`DEBOUNCE_OFFSET = 81`.

- `PollingRate`: `Hz125` (`0x00`), `Hz250` (`0x01`), `Hz500` (`0x02`),
  `Hz1000` (`0x03`) with `code()`, `hz()`, `from_code()`; any other code is
  `None` (preserved, never written by read-modify-write).
- `Debounce`: `Ms6` (`0x00`), `Ms8` (`0x01`), `Ms12` (`0x02`) with
  `code() -> u8`, `ms() -> u16`, `from_code()`. `SettingsBlock::debounce_raw()`,
  `debounce() -> Option<Debounce>`, `set_debounce(Debounce)` (touches byte 81
  only).
- `SleepField`: `BtLevel1` (77, "Bluetooth Level 1"), `BtLevel2` (78,
  "Bluetooth Level 2"), `G24Level1` (79, "2.4G Level 1"), `G24Level2` (80,
  "2.4G Level 2"), with `ALL`, `offset()`, `label()`.
- `SleepOption { minutes: u8, confirmed: bool }` and
  `sleep_options(SleepField) -> &'static [SleepOption]` (original app list
  per field, captured values flagged confirmed):

  | Field | Byte | Options (minutes) | Confirmed |
  |---|---:|---|---|
  | Bluetooth Level 1 | 77 | 1, 2, 3, 5, 10, 15 | 3, 5, 10, 15 |
  | Bluetooth Level 2 | 78 | 1, 2, 3, 5, 10, 15, 30 | 10, 15, 30 |
  | 2.4G Level 1 | 79 | 1, 2, 3, 5, 10, 15 | 3, 5 |
  | 2.4G Level 2 | 80 | 1, 2, 3, 5, 10, 15, 30 | 10, 15 |

- `SettingsBlock::sleep_minutes(field) -> u8` reads the stored byte verbatim
  (unlisted values are reported as read). `set_sleep_minutes(field, minutes)`
  accepts confirmed options only; `set_sleep_minutes_unverified(field,
  minutes)` accepts any option in that field's original list and is the only
  path for listed-but-uncaptured options. Both refuse values outside the
  list (`SleepError::NotAnOption`); the confirmed setter refuses uncaptured
  options (`SleepError::NotCaptured`). Errors do not mutate the block.
- The write template is unchanged: `write_bytes()` writes `03 03` at bytes
  61-62 and 70-71 (as every captured original-app write did), copies every
  other byte from the read block verbatim, and only edited fields change.

### Key-map actions (`keymap.rs`; 126 bytes, 42 x 3-byte records, `op07`/`op09`)

- `Support { Confirmed, LiveTested, Experimental }` replaces the old
  `{ Confirmed, Guessed }`; only `Confirmed` is writable without the
  Experimental opt-in. User-facing labels: `confirmed`, `live-tested`,
  `experimental`.
- `FixedAction` (13, `ALL` in menu order) with `code()`, `name()`,
  `display()`, `support()`:

  | Action | Code | CLI name | Display | Support |
  |---|---|---|---|---|
  | Left click | `0x100100` | `left-click` | `Left click` | Confirmed |
  | Middle click | `0x100400` | `middle-click` | `Middle click` | LiveTested |
  | Right click | `0x100200` | `right-click` | `Right click` | LiveTested |
  | Back | `0x100800` | `back` | `Back` | LiveTested |
  | Forward | `0x101000` | `forward` | `Forward` | Confirmed |
  | DPI Cycle | `0x130300` | `dpi-cycle` | `DPI Cycle` | Confirmed |
  | Play/Pause | `0x30CD00` | `play-pause` | `Play/Pause` | Confirmed |
  | Volume + | `0x30E900` | `volume-plus` | `Volume +` | Confirmed |
  | Sleep | `0x400100` | `sleep` | `Sleep` | Confirmed |
  | Wake Up | `0x400200` | `wake-up` | `Wake Up` | Confirmed |
  | Power | `0x400400` | `power` | `Power` | Confirmed |
  | Copy | `0x201006` | `copy` | `Copy` | Confirmed |
  | Undo | `0x20101D` | `undo` | `Undo` | Confirmed |

- `KeyAction { Fixed(FixedAction), Fire { interval_ms: u8, count: u8 },
  Keyboard { modifiers: KeyboardModifiers, key: KeyboardKey } }`.
- `KeyboardModifiers(u8)` (private field): `CTRL = 0x01`, `SHIFT = 0x02`,
  `ALT = 0x04`, `WIN = 0x08`; `bits`, `from_bits` (`0..=0x0F` only),
  `contains`, `union`.
- `KEYBOARD_KEYS`: 79 curated standard USB HID Keyboard usages (labels in
  parentheses, CLI names are the lowercase identifiers):
  - letters `a`-`z` (`0x04..=0x1D`, `A`-`Z`);
  - digits `0`-`9` (`0x27`, `0x1E..=0x26`, `0`-`9`);
  - editing/punctuation: `enter` (`0x28`), `escape` (`0x29`), `backspace`
    (`0x2A`), `tab` (`0x2B`), `space` (`0x2C`), `minus` (`0x2D`), `equal`
    (`0x2E`), `left-bracket` (`0x2F`), `right-bracket` (`0x30`), `backslash`
    (`0x31`), `semicolon` (`0x33`), `quote` (`0x34`), `grave` (`0x35`),
    `comma` (`0x36`), `period` (`0x37`), `slash` (`0x38`), `caps-lock`
    (`0x39`);
  - `f1`-`f12` (`0x3A..=0x45`);
  - navigation/system: `print-screen` (`0x46`), `scroll-lock` (`0x47`),
    `pause` (`0x48`), `insert` (`0x49`), `home` (`0x4A`), `page-up` (`0x4B`),
    `delete` (`0x4C`), `end` (`0x4D`), `page-down` (`0x4E`), `right` (`0x4F`),
    `left` (`0x50`), `down` (`0x51`), `up` (`0x52`), `num-lock` (`0x53`).
  - `0x32` and every usage outside the table are unsupported/read-only.
  - Compatibility: `KNOWN_KEY_CODES`, `key_code_info` and `key_code_by_name`
    now cover the 13 fixed actions only; non-fixed codes are decoded through
    `decode_key_action`.
- `encode_key_action`: Fixed -> `code()`; Fire -> `0x140000 | interval << 8 |
  count` (rejects zero interval, zero count); Keyboard -> `0x200000 |
  bits << 8 | usage` (rejects modifier bits above `0x0F` and usages outside
  the curated table). No builder exists for `0x15`.
- `decode_key_action`: `None` for zero, > 24 bits, unknown prefixes/codes,
  macros (`0x70 00 00`), unsupported usages and invalid modifier bits. Fixed
  codes are matched first (including the Office shortcuts `0x201006` /
  `0x20101D`); Fire decodes only when both `II` and `NN` are non-zero;
  Keyboard decodes `0x20 MM UU` only when `MM` is `0x00..=0x0F` and `UU` is
  in the curated table, so `0x20 0x10 UU` never decodes as Keyboard.
- `action_support`: Fixed -> its fixed support; Fire -> Confirmed only for
  the captured pairs `(50, 2)` and `(10, 3)`, otherwise Experimental;
  Keyboard -> Confirmed only for `A` (`0x00,0x04`), `Ctrl+B` (`0x01,0x05`),
  `Shift+B` (`0x02,0x05`) and `Alt+B` (`0x04,0x05`); every other curated
  usage/modifier combination, any extra modifier combination and any Win
  bit is Experimental.
- `action_display`: fixed labels above; `Fire {interval} ms / {count} keys`;
  `Keyboard [Ctrl + ][Shift + ][Alt + ][Win + ]<Key label>` (for example
  `Keyboard A`, `Keyboard Ctrl + Shift + Z`).
- `KeyMapBlock` storage, `set_code` and byte preservation are unchanged; the
  protocol tests assert `op09` key-map chunks still match the captured
  shapes and `is_captured_shape(0x15, ...)` is false.

## GUI model and pages (summary)

- `m725-gui::model::Draft` gained `debounce`, `base_debounce`, `set_debounce`,
  `sleep_minutes`, `base_sleep_minutes`, `set_sleep_minutes`, `set_action`,
  `set_fire`, `set_keyboard`; `set_key` decodes through the central codec and
  delegates to `set_action`. As originally written in this pass the model
  also carried an Experimental toggle; the later GUI revision removed it, so
  today the model validates values (record index, DPI step/range, listed
  sleep options, decodable actions, non-zero Fire fields, curated HID usages)
  but applies every valid choice directly and unknown/macro codes stay
  rejected/preserved.
- `review()` adds Debounce and sleep lines (`(unlisted, preserved)` for raw
  values), plain friendly button labels, and keeps the two hardware warnings
  (stale button-map read-back and changing record 0 off Left click). The
  evidence suffixes (`[live-tested]`, `[experimental]`), the experimental
  warning and the `ChangeLine.experimental` flag were removed in the same
  revision.
- Performance and Buttons rendering, callouts and the demo scenarios
  (`performance-dirty`, `buttons-extended`, and the renamed
  `presets-extended`) are described in `docs/phase6-gui.md`
  ("Current GUI behaviour (2026-12-26 revision)" and the historical
  "Phase 7 confirmed features" section).

## CLI (`m725-cli`)

Dry-run by default; `--apply` writes through the unchanged device path.
Existing pre-open validation patterns are kept: invalid option values and
unsupported grammar are rejected before any device is opened.

| Command | Values / gating |
|---|---|
| `m725-cli polling set --rate RATE [--apply]` | `RATE` in 125, 250, 500, 1000 Hz; anything else is rejected with `supported rates: 125, 250, 500, 1000`. Changes only byte 11. |
| `m725-cli debounce set --ms MS [--apply]` | `MS` in 6, 8, 12 (confirmed, no flag). Anything else is rejected with `supported values: 6, 8, 12`. Changes only byte 81. |
| `m725-cli sleep set --field FIELD --minutes N [--experimental] [--apply]` | `FIELD` in `bt-l1`, `bt-l2`, `2g4-l1`, `2g4-l2`. `N` must be in that field's original list. Captured values need no flag; listed uncaptured values require `--experimental` and the summary gains ` [experimental]`. Non-options are rejected both with and without the flag. Changes only that field's byte. |
| `m725-cli keymap set --record N --code CODE [--experimental] [--apply]` | `N` in `0..=41`. `CODE` grammar below. Confirmed actions need no flag; live-tested and experimental actions require `--experimental`. Changes only record `N` (3 bytes); all other records are preserved. |

`keymap set --code` grammar:

- Fixed names: `left-click`, `middle-click`, `right-click`, `back`,
  `forward`, `dpi-cycle`, `play-pause`, `volume-plus`, `sleep`, `wake-up`,
  `power`, `copy`, `undo` (exact lowercase).
- Fire: `fire:INTERVAL:COUNT` with both parts decimal in `1..=255`.
  `fire:50:2` and `fire:10:3` are confirmed; other non-zero pairs need
  `--experimental`.
- Keyboard: `key:<name>` or `<mods>+key:<name>`, where `<mods>` is one or
  more of `ctrl`, `shift`, `alt`, `win` joined by `+` and `<name>` is one of
  the 79 curated lowercase key names. `key:a`, `ctrl+key:b`, `shift+key:b`
  and `alt+key:b` are confirmed; every other curated key, every extra
  modifier combination and any `win+` combination needs `--experimental`.
- Hex: `0x...`, `0X...` or bare hex digits. Accepted only when the 24-bit
  code decodes to one of the allowed actions above and respects the same
  gating. Unknown codes, macro codes (`0x700000`), unsupported multimedia /
  system / Office codes, usages outside the curated table, zero and values
  above `0xFFFFFF` are rejected.
- Duplicate/empty/unknown modifiers, missing or extra `:` parts, zero Fire
  values and out-of-`u8` values are rejected.

Read/format output names the new fields and evidence levels:

```text
  polling: 500 Hz (byte 11 = 0x02)
  debounce: 8 ms (byte 81 = 0x01)
  sleep Bluetooth Level 1: 3 min (byte 77 = 0x03)
  sleep Bluetooth Level 2: 10 min (byte 78 = 0x0A)
  sleep 2.4G Level 1: 3 min (byte 79 = 0x03)
  sleep 2.4G Level 2: 10 min (byte 80 = 0x0A)
```

Listed uncaptured sleep values render with ` [not captured]` (for example
`sleep 2.4G Level 1: 15 min (byte 79 = 0x0F) [not captured]`); unlisted raw
values render as `unlisted N min (byte NN = 0xNN, preserved)`. Key-map rows
render `0xNNNNNN <action display> (<support label>)` for decodable codes
(`confirmed` / `live-tested` / `experimental`), `unknown` otherwise, and
`empty` for zero. Stale "500/1000 only" and "guessed mapping" wording was
removed from the key-map and polling help/messages; unknown/macro codes are
described as not supported actions.

## Safety and gating matrix

| Feature / value | Normal (no opt-in) | Experimental opt-in | Unavailable / preserved only |
|---|---|---|---|
| Polling 125 / 250 / 500 / 1,000 Hz | all four | - | other codes |
| Debounce 6 / 8 / 12 ms | all three | - | other codes |
| Sleep captured options per field | yes | - | - |
| Sleep uncaptured original options (1/2/3/5/10/15/30 as listed per field) | - | yes | values outside the option list (preserved as read) |
| Left click, Forward, DPI Cycle | yes | - | - |
| Middle click, Right click, Back | - | yes (live-tested as before) | - |
| Fire captured pairs (50 ms / 2 keys, 10 ms / 3 keys) | yes | - | zero interval or count |
| Fire custom interval/count `1..=255` | - | yes | zero values |
| Keyboard A, Ctrl+B, Shift+B, Alt+B | yes | - | - |
| Other curated HID keys, modifier combinations, Win | - | yes | usages outside the 79-key table |
| Play/Pause, Volume + | yes | - | other Multimedia entries |
| Sleep, Wake Up, Power | yes | - | other System Function values |
| Copy, Undo | yes | - | other Office actions |
| Macro upload (`0x15`), assignment (`0x70 00 00`), slot management | - | - | always unavailable; read-only preserved |
| Unknown key-map codes, unknown/unlisted settings bytes | - | - | preserved, never written |

Additional rules enforced in code: this matrix applies to `m725-protocol`
and `m725-cli` (the CLI still requires `--experimental` for every
"Experimental opt-in" cell). The GUI (later 2026-12-26 revision) offers the
whole matrix without an opt-in, writes on an explicit Apply/Restore/Load
click (no review modal, no automatic backup), reports post-write read-back
honestly, and never treats stale key-map read-back as verification of a
write; no builder exists for `0x15` and `is_captured_shape` stays the
allowlist.

## TDD and verification record

Each task wrote its failing tests first (RED), then implemented to GREEN;
per the task review records kept during implementation, each was
independently reviewed. Logs were kept under `%TEMP%` during the tasks.

| Task | Scope | TDD evidence |
|---|---|---|
| 1 | Protocol settings: polling, debounce, sleep | RED: `cargo test -p m725-protocol --test settings` failed to compile (missing `SleepField`, `Debounce`, offsets). GREEN: settings 21 passed; protocol 73 total. |
| 2 | Protocol key-map codec, table, support | RED: `cargo test -p m725-protocol --test keymap --test ops` failed to compile (missing `FixedAction`, `decode_key_action`, `Support::{LiveTested, Experimental}`). GREEN: keymap 14, ops 10; protocol 73; workspace 177 at that point. |
| 3 | CLI polling/debounce/sleep | RED: `cargo test -p m725-cli --test cli_logic` unresolved imports/`Command` variants. GREEN: CLI 34 (then 37 after Task 4). |
| 4 | CLI key-map grammar/gating | RED: unresolved `resolve_key_action`, `action_write_allowed`. GREEN: CLI 37 passed, 0 failed. |
| 5 | GUI model setters, review labels/warnings | RED: `cargo test -p m725-gui --test model` unresolved imports/methods. GREEN: model 18 passed; GUI 57; workspace 192. |
| 6 | GUI Performance page | RED: `cargo test -p m725-gui --lib` failed to compile (missing helpers/imports). GREEN: lib 13 passed; GUI 60. |
| 7 | GUI Buttons page, grouped chooser, inline editors | RED: `cargo test -p m725-gui --lib` 193 compile errors (missing action helpers). GREEN: lib 17 passed; GUI 64; workspace 199. |
| 8 | Demo scenarios | RED: `cargo test -p m725-gui --lib scenario_names_parse_and_reject_unknown` missing `PerformanceDirty`/`ButtonsExtended`. GREEN: lib 17 passed; GUI 64. |
| 9 | Demo visual verification, docs, release build | No code defect found; no logic changed. Final verification below. |

Final verification (2026-12-26, after all edits including the final review fix
wave, which added one model test and corrected docs; re-run after the
accessibility-label changes made during the live UI Automation check):

- `cargo test --workspace`: **200 passed, 0 failed, 0 ignored, 0 measured,
  0 filtered out; zero warnings.** (199 at the end of Task 9; the fix wave
  added `restore_draft_with_unlisted_sleep_target_is_flagged_experimental`.)
  - `m725-protocol` 73: settings 21, keymap 14, ops 10, frame 18, captured 8,
    descriptor 2.
  - `m725-device` 25: selection 5, session 20.
  - `m725-cli` 37: cli_logic 37.
  - `m725-gui` 65: lib 17, main 1, model 19, backup_store 6, profile_store 8,
    worker 9, theme 3, demo 2.
  - Doc-tests 0 across all crates.
  - (Phase 6 ended at 164 passed; Phase 7 adds 36 tests: protocol +13,
    CLI +7, GUI +16. Device tests unchanged.)
  - Later GUI revision (direct Apply/Restore, manual-only backups with
    Delete, no Experimental opt-in in the GUI): `cargo test --workspace`
    **210 passed, 0 failed**, no warnings (m725-gui 75: lib 18, main 1,
    model 17, backup_store 7, profile_store 8, worker 9, theme 13, demo 2).
    Protocol, device and CLI test counts are unchanged.
- `cargo build --workspace --release`: succeeded, zero warnings.
- Dependencies/config: all four crate `Cargo.toml` files are hash-identical
  to the pre-Phase-7 baseline; root `Cargo.toml` and `Cargo.lock` were not
  modified; no dependency added.
- No git commands were used (the workspace is not a git repository). No live
  device command was run during implementation; the live CLI pass run later,
  after explicit approval, is recorded below.

## Live hardware verification (2026-12-26, after explicit approval)

Run only after the user explicitly approved live hardware writes. The original
Redragon app was closed (no matching process), and the wired config collection
(`VID 0x320F`, `PID 0x226E`, `MI_01`, usage `0xFF1C:0x0092`) was used through
`m725-cli`. Logs are in `captures/live-phase7-*.log`.

Baseline: `captures/live-phase7-backup-2026-12-26.txt`, SHA-256
`F47555CA48CF15B612A3AA2BE8CD114EC52FEC87F168079228921D4DBE514BCA` (identical to
the Phase 5 live backup), 500 Hz, 8 ms, sleep 3/10/3/10 min, baseline key map
with records 6/7 unknown and 8..41 empty.

### Settings writes (all read-back exact)

- **Polling** (byte 11): 500 -> 125 (`02 -> 00`) -> 250 (`00 -> 01`) -> 1000
  (`01 -> 03`) -> 500 (`03 -> 02`). Each write: `read-back verification: exact
  match` (`live-phase7-polling-*.log`).
- **Debounce** (byte 81): 8 -> 6 (`01 -> 00`) -> 12 (`00 -> 02`) -> 8
  (`02 -> 01`). Exact read-back each time (`live-phase7-debounce-*.log`).
- **Sleep, confirmed options** (bytes 77-80; exact read-back each time):
  - Bluetooth Level 1 (byte 77): 3 -> 5 -> 10 -> 15 -> 3.
  - Bluetooth Level 2 (byte 78): 10 -> 15 -> 30 -> 10.
  - 2.4G Level 1 (byte 79): 3 -> 5 -> 3.
  - 2.4G Level 2 (byte 80): 10 -> 15 -> 10.
- **Sleep, uncaptured listed options with `--experimental`** (all 12 written
  and read back exact, then each field restored to its baseline):
  - Bluetooth Level 1: 1, 2 (then 3).
  - Bluetooth Level 2: 1, 2, 3, 5 (then 10).
  - 2.4G Level 1: 1, 2, 10, 15 (then 3).
  - 2.4G Level 2: 1, 2, 3, 5, 30 (then 10).

The device accepted every listed sleep option's byte value and returned it on
read-back. That verifies the write path and encoding; the actual sleep timeout
was not timed on the hardware.

### Key-map writes (acknowledged; `op07` read-back stale as expected)

All writes targeted **record 8** (empty, not a physical button) so the working
buttons were not disturbed. Each `--apply` wrote the full 126-byte block:
every write was acknowledged by the device (all packets echoed) and read-back
stayed at the pre-write block, matching the known stale-`op07` quirk. No
read-back was treated as verification of a mapping. 29 `--apply` writes all
passed (`live-phase7-keymap-*.log`):

- All 13 fixed actions: left-click, middle-click (`--experimental`),
  right-click (`--experimental`), back (`--experimental`), forward, dpi-cycle,
  play-pause, volume-plus, sleep, wake-up, power, copy, undo.
- Fire: captured presets `fire:50:2`, `fire:10:3`; experimental `fire:25:4`,
  and range boundaries `fire:1:1`, `fire:255:255`.
- Keyboard: confirmed `key:a`, `ctrl+key:b`, `shift+key:b`, `alt+key:b`;
  experimental `ctrl+shift+key:z`, `win+key:a`,
  `ctrl+alt+shift+win+key:print-screen`, `key:f12`.
- Hex grammar: `0x143202` (Fire 50/2), `0x20031D` (Ctrl+Shift+Z with
  `--experimental`), `0x201006` (Copy).
- Refusals (exit 1, no write): `right-click` without `--experimental`;
  `0x700000` (macro), `0x150000` (upload opcode prefix), `0x200032`
  (uncurated HID usage) even with `--experimental`; `fire:0:2`; unknown name.

### Restore

`restore --input captures/live-phase7-backup-2026-12-26.txt --apply` rewrote the
baseline key-map block (settings already matched; device acknowledged all
packets). A fresh backup, `captures/live-phase7-restored-2026-12-26.txt`, is
**byte-identical** to the pre-test backup (same SHA-256). A post-restore dry
run reports `(no byte changes)` for both settings and key-map read-back.
Because `op07` read-back is stale after a key-map write, the restoration
itself rests on writing the full baseline block, not on the stale read-back;
the byte-identical backup is the recorded read-back state.

### Live GUI session (real HID)

The release `m725-gui.exe` was launched without demo variables against the
wired mouse (fresh temporary `M725_GUI_DATA_DIR`; original app closed) and
driven with real clicks:

- Read-only launch showed the live mouse: Dpi1 400, Dpi2 750, Dpi3 1,600
  (active), Dpi4 2,400, Dpi5 4,050; polling 500 Hz; debounce 8 ms; sleep
  3/10/3/10 min; Buttons records 0-7 with records 6/7 unknown and 8-41 empty.
- Performance: selected 250 Hz -> "1 pending change" badge; the review dialog
  showed "Polling rate: 500 Hz -> 250 Hz", "Settings block offset 11
  0x02 -> 0x01" and 4 wire packets; confirmed "Back up & apply". Toast:
  "Changes applied. Settings were written and read back from the mouse."
- Reverted to 500 Hz through review & apply. The pre-apply backup the GUI
  saved before that revert (`captures/live-phase7-gui/pre-apply-20261226-013344Z.txt`)
  has byte 11 = 0x01 (250 Hz), confirming the GUI apply had reached the mouse.
  A fresh CLI backup after the GUI revert
  (`captures/live-phase7-gui-restored-2026-12-26.txt`) reads back
  byte-identical to the baseline.
- Screenshots: `captures/live-phase7-gui/01-read-real-mouse.png` through
  `05-reverted-500hz-toast.png` (all inspected, no UI defect).

### Physical button-press checks

With the baseline restored, record 3 (Forward side button) was remapped to
Volume + (`0x30E900`) with the CLI and acknowledged by the device
(`captures/live-phase7-keymap-record3-volume-plus.log`). Windows master volume
was 40% before; the user pressed the Forward side button once, Windows volume
became 44%, and the user confirmed the volume increased
(`captures/live-phase7-physical-check.log`). Record 3 was then written back to
Forward (`0x101000`; `captures/live-phase7-keymap-record3-restore-forward.log`,
which still sends the full baseline key-map block because `--apply` always
writes it; the device acknowledged all packets). The final backup
(`captures/live-phase7-final-2026-12-26.txt`) reads back byte-identical to the
baseline.

#### Additional physical checks: keyboard, modifier and Fire (same approval)

After the Volume + check, with the baseline restored, three further remaps of
record 3 were tested one at a time. Each was acknowledged by the device,
pressed once by the user, and then followed by a forward restore (`--apply`
sends the full baseline key-map block each time):

- **Keyboard A** (`key:a`, `0x200004`): in a focused text box of a temporary
  WinForms harness, one press of Forward typed `a` (captured text: `a`). Logs:
  `captures/live-phase7-keymap-record3-key-a.log`,
  `captures/live-phase7-physical-key-a.log`,
  `captures/live-phase7-keymap-record3-key-a-restore-forward.log`.
- **Modifier combo Ctrl+B** (`ctrl+key:b`, `0x200105`): in the focused text
  box, one press delivered a B key-down with the Control modifier; key events
  captured: `Ctrl+ControlKey;Ctrl+B`. Logs:
  `captures/live-phase7-keymap-record3-ctrl-key-b.log`,
  `captures/live-phase7-physical-ctrl-key-b.log`,
  `captures/live-phase7-keymap-record3-ctrl-key-b-restore-forward.log`.
- **Fire 50 ms / 2 keys** (`fire:50:2`, `0x143202`): with the cursor parked
  over a topmost click-capturing window, one press produced two left-button
  events 55 ms apart (`Left@27429;Left@27484`; nominal 50 ms interval, harness
  timestamp resolution 1 ms; no finer latency measurement was made). Logs:
  `captures/live-phase7-keymap-record3-fire-50-2.log`,
  `captures/live-phase7-physical-fire-50-2.log`,
  `captures/live-phase7-keymap-record3-fire-restore-forward.log`.

Pre-test backup `captures/live-phase7-verify-backup-2026-12-26.txt` and final
backup `captures/live-phase7-verify-final-2026-12-26.txt` both equal the
baseline SHA-256; a post-test dry run reports `(no byte changes)` for settings
and key-map (`captures/live-phase7-verify-restore-dryrun.log`). This second
pass made no code changes; `cargo test --workspace` (200 passed) and
`cargo build --workspace --release` (no warnings) were re-run at its start.

### UI Automation (screen-reader exposure) check and fix

The real-HID GUI was inspected through the Windows UI Automation tree
(`UIAutomationClient`; the tree a screen reader consumes) on the DPI presets,
Performance and Buttons pages. Live values and controls were exposed (DPI
spinners/sliders with values and bounds, active stage RadioButton selected,
polling/debounce RadioButtons selected, sleep ComboBox values, button rows
with live-tested labels, unknown factory codes preserved read-only).

Issues found in the first tree and fixed the same day:

- Every icon-only button was named "icon button" (profile save, DPI +/-,
  modal close/dismiss). `widgets::icon_button` now takes an accessible name;
  callers pass "Save current mouse state as a profile", "Increase DpiN DPI",
  "Decrease DpiN DPI", "Close" or "Dismiss".
- Sleep timer ComboBoxes and the profile ComboBox had no accessible name;
  they now expose "Bluetooth Level 1", "Bluetooth Level 2", "2.4G Level 1",
  "2.4G Level 2" and "Saved profile".
- The DPI sliders reported range `[0..0]`; the custom slider now sets
  AccessKit min/max/step, so UI Automation reports e.g.
  `range=1600[400..4050]` (or the Experimental range when unlocked).

Re-inspection of the live GUI showed the new names and ranges and no
"icon button" names left (`captures/live-phase7-gui/uia-*.txt`). Workspace
tests (200 passed, 0 failed) and the release build (no warnings) were re-run
after this change.

### Not verified by this pass

- Physical button-press confirmation exists for Volume +, keyboard A, Ctrl+B
  and Fire 50 ms / 2 keys on the Forward side button (above). Not physically
  pressed/observed: other fixed actions (Left/Middle/Right/Back/DPI Cycle/
  Play/Pause/Sleep/Wake Up/Power/Copy/Undo), the other keyboard combos
  (confirmed Shift+B and Alt+B; experimental Win, all-modifier, Ctrl+Shift+Z
  and F12), other Fire parameters (10 ms / 3 keys, custom 1/1, 25/4,
  255/255) and the experimental sleep options' durations.
- A real screen-reader speech session (Narrator/NVDA): only the Windows UI
  Automation tree was inspected; no speech output was listened to (the user
  skipped a Narrator session).
- Actual sleep timeout durations (each listed byte value was accepted and read
  back exact, but no timer was waited out) and Linux (no WSL or Linux target
  is installed on this machine).

## Demo screenshot results (hardware-free)

Captured with the release binary `target/release/m725-gui.exe` using the
existing demo flow: `M725_GUI_DEMO=1` (except `error`, which uses
`M725_GUI_DEMO=missing`), a fresh temporary `M725_GUI_DATA_DIR`,
`M725_GUI_SEED_DEMO_BACKUPS=1`, `M725_GUI_SCENARIO=<name>`,
`M725_GUI_SCREENSHOT=<path>` and `M725_GUI_SIZE=1120x780` or `960x640`. The
demo source is in-memory (`DemoSource`, built from the embedded real
baseline capture) and touched no hardware. All PNGs are saved in
`C:\Users\mayzen\AppData\Local\Temp\opencode\m725-shots\phase7\` and every
PNG was opened and inspected.

Required states at both sizes:

- `performance-wide.png`, `performance-min.png`: four polling rows (500 Hz
  selected with accent border, 125/250/1,000 Hz unselected), debounce rows
  below (6/8/12 ms), 500 Hz/8 ms "Factory default" descriptors, scrollbar
  visible with sleep timers below the fold. No clipping at 960 px.
- `performance-dirty-wide.png`, `performance-dirty-min.png`: 250 Hz selected
  with 500 Hz marked "previous setting"; 12 ms selected with 8 ms "previous
  setting"; sidebar shows 5 pending changes badge, Experimental toggle on
  and the "Unlocked: …" description, action bar shows 5 pending changes and
  the Experimental chip. Sleep rows are below the fold at both sizes.
- `buttons-wide.png`, `buttons-min.png`: stale read-back warning, six
  default rows (Left click, Middle click · live-tested, Right click ·
  live-tested, Forward, Back · live-tested, DPI Cycle), records 6/7 with
  Preserved chip and "Unknown factory code"; Experimental off; no choices
  open by default.
- `buttons-extended-wide.png`, `buttons-extended-min.png`: Experimental on;
  record 3 "Fire 25 ms / 4 keys · experimental" with inline Fire timing
  (Interval (ms) 25, Key count 4); record 4 "Keyboard Ctrl + Shift + Z ·
  experimental" with inline modifiers/key editor; record 5 Play/Pause;
  records 6/7 preserved untouched; 6 pending changes.
- `review-wide.png`, `review-min.png`: Review changes, "13 changes", badges
  "Settings block", "Button-map block", "Experimental"; change lines
  include "Polling rate: 500 Hz → 1,000 Hz", "Sleep 2.4G Level 1: 3 min →
  15 min [experimental]", "Button 0 (Left click): Left click → Right click
  [live-tested]", "Button 4 (Back side button): Back → Fire 25 ms / 4 keys
  [experimental]", "Play/Pause", "Sleep", "Copy", "Volume +" and record 12 →
  Left click. Footer and Back up & apply fit at 960 px.

Spot-check states:

- `presets-wide.png`, `presets-min.png`: DPI presets unchanged, LEDs locked
  with Experimental off, no overlap at 960 px.
- `presets-dirty-wide.png`: 3 pending changes, active stage Dpi4, "was"
  hints, sidebar Experimental off.
- `experimental-wide.png`: Experimental on; custom LED pickers, Dpi1 350,
  accent callout, 2 pending changes.
- `backups-wide.png`, `backups-min.png`: seed profiles (Gaming, Work) and
  three saved backups listed newest-first; long temp data path truncates
  cleanly; buttons fit at 960 px.
- `profile-save-wide.png`, `confirm-delete-profile-wide.png`,
  `confirm-restore-wide.png`: dialogs fit, copy readable.
- `toast-wide.png`, `toast-min.png`: warning toast lists settings written,
  stale read-back note, and backup name; wraps within the window at 960 px.
- `error-wide.png`: disconnected state with real error text and Try again.
- `confirm-read-wide.png`, `confirm-read-min.png`: "Read from mouse?"
  dialog with pending discard count, no overflow.
- `review-restore-wide.png`, `review-restore-wide-bottom.png`: restore
  review shows the updated experimental-warning wording, byte diff and
  collapsed "Wire packets (11)".

Supplementary captures for content below the fold / closed menus (not
separate scenarios; window clamped to a 1080 px working height, scrolled
with the mouse wheel, and clicked/dragged in the running demo window):

- Performance: `performance-tall-wide/min.png`,
  `performance-dirty-tall-wide/min.png`, `performance-wide-bottom.png`,
  `performance-min-bottom.png`, `performance-dirty-wide-bottom.png`,
  `performance-dirty-min-bottom.png` show the four SLEEP TIMERS rows
  (Bluetooth Level 1/2, 2.4G Level 1/2), Modified chips with "was 3 min /
  10 min", unmodified 2.4G Level 2, the "About sleep timer options" callout
  and the bottom of the scroll area.
- Sleep menus: `performance-wide-sleep-menu.png`,
  `performance-wide-sleep-menu-drag.png`, `performance-wide-sleep-menu-bottom.png`
  (Experimental off: "1 min · experimental" and "2 min · experimental"
  disabled but legible, 3/5/10/15 min enabled; selected 3 min) and
  `performance-dirty-wide-sleep-menu.png`,
  `performance-dirty-wide-sleep-menu-drag.png` (Experimental on: 1/2/3/5/10
  min enabled, 10 min selected).
- Buttons: `buttons-tall-wide/min.png`, `buttons-wide-mid.png`,
  `buttons-wide-bottom.png`, `buttons-min-bottom.png` show all eight rows,
  preserved rows, the Experimental-off footer and the "Macros and other
  original functions are not offered" callout.
- Buttons extended: `buttons-extended-tall-wide/min.png`,
  `buttons-extended-wide-mid.png`, `buttons-extended-wide-bottom.png`,
  `buttons-extended-min-mid.png`, `buttons-extended-min-bottom.png`,
  `buttons-extended-min-editors.png` show record 3 Fire editor and record 4
  keyboard editor aligned at 960 px, records 8/9/10 Sleep/Copy/Volume +,
  the Experimental-on footer and the callout. Clicking the Ctrl checkbox
  interactively updated the row to "Keyboard Shift + Z · experimental"
  (observed during capture; state was in-memory only).
- Grouped action menu: `buttons-wide-record0-menu.png`,
  `buttons-wide-record2-menu.png`, `buttons-min-record0-menu.png`,
  `buttons-extended-wide-menu.png` (Mouse & DPI group; live-tested entries
  disabled and readable when Experimental is off) and the scrollbar-drag
  captures `buttons-wide-record0-menu-drag1/2/3.png` (Fire keys: Fire 50 ms
  / 2 keys, Fire 10 ms / 3 keys; Multimedia: Play/Pause, Volume +; System
  Function: Sleep, Wake Up, Power; Office Key: Copy, Undo). Key-menu capture
  `buttons-extended-min-key-menu.png` shows the inline key chooser opening
  upward inside the 640 px window with the "Letters A–Z" group.
- Review: `review-tall-wide/min.png`, `review-wide-mid.png`,
  `review-wide-bottom.png`, `review-min-bottom.png` show all 13 lines then
  the three warnings: "Button-map read-back cannot confirm this", "Left
  click warning", "Experimental values included", followed by "Bytes that
  change". `review-restore-wide-bottom.png` shows restore byte diffs.

Result: no UI defect was found (no clipped or overlapping rows, no
truncated selected text, no unreadable disabled option, inline editors
aligned at 960 px, no horizontal overflow). No code, test or asset fix was
needed in Task 9. Scrolled views intentionally clip partial rows at the top
and bottom of the viewport; this is normal scroll behaviour.

## What remains unavailable / unverified

- **Live CLI and GUI hardware sessions were run on 2026-12-26 after separate
  explicit approval** (see "Live hardware verification" above): all confirmed
  and experimental settings writes read back exact, all key-map writes were
  acknowledged with stale read-back as expected, the mouse was restored with
  the baseline block written and acknowledged, and a fresh backup read back
  byte-identical to the pre-test baseline. The GUI read, edited, reviewed,
  applied and reverted polling (500 -> 250 -> 500 Hz) on the mouse. Physical
  button-press confirmation was obtained on the Forward side button for
  Volume + (Windows volume 40% -> 44%), keyboard A (typed `a`), Ctrl+B
  (Ctrl+B key-down) and Fire 50 ms / 2 keys (two left clicks 55 ms apart);
  the other remapped actions, keyboard combos and Fire parameters were
  acknowledged but not physically pressed/observed. The capture evidence for
  the original app came from the original app driving the mouse, not from
  this project's write path.
- Stale key-map read-back (`op07`) after a write cannot confirm the mapping;
  it is never treated as verification. Live confirmation requires pressing
  each assigned button. Settings read-back remains the only post-write
  verification the worker can perform.
- Macros (`0x15` upload, `0x70 00 00` assignment, slot management) are
  never offered; macro references stay read-only and preserved.
- Multimedia entries other than Play/Pause and Volume +, System Function
  values other than Sleep/Wake Up/Power, Office actions other than Copy and
  Undo, standard HID usages outside the curated 79-key table, arbitrary raw
  24-bit codes, wireless/dongle mode, firmware/bootloader/reset paths,
  unobserved opcodes and unknown codes/bytes remain unavailable and are
  preserved read-only when stored.
- A real screen-reader speech session (Narrator/NVDA) and Linux were not
  exercised. The Windows UI Automation tree was inspected and its label/range
  gaps fixed (see "UI Automation (screen-reader exposure) check and fix"
  above); no speech output was listened to.
