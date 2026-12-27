# Phase 7 Confirmed Features Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add the confirmed Phase 7 controls — all four polling rates, debounce, the four sleep timers, Fire keys, standard keyboard keys, two multimedia keys, three system functions, and Copy/Undo — through the existing safe review/backup/write pipeline, with focused Experimental extensions and honest evidence labels.

**Architecture:** Extend the pure protocol types/central key-action codec in `m725-protocol`, mirror them in the pure CLI plan helpers and GUI `Draft` model, then render them on the existing Performance and Buttons pages. The generic settings/key-map diff, packet, backup, `op06`/`op09`, and read-back paths stay unchanged. No new opcode, dependency, or hardware access is added.

**Tech Stack:** Rust, `eframe` / `egui` 0.38.1, `clap`, existing pure workspace crates, no new dependencies.

**Spec:** `docs/superpowers/specs/2026-12-26-phase7-confirmed-features-design.md`

## Global Constraints

- Work only from `PROTOCOL.md` and the approved design; never copy decompiled code. Keep confirmed, live-tested, and experimental evidence distinct in protocol, CLI, GUI, tests, and docs.
- Safety allowlist stays the captured `op06` (86-byte settings) and `op09` (126-byte key-map) writes. Never add `0x15`, firmware/bootloader/reset paths, wireless mode, macro upload/assignment, or raw unverified codes.
- Preserve every unknown settings byte, unlisted sleep minute byte, unknown key-map code, macro reference, and unsupported code verbatim unless the user explicitly replaces that field/record with an allowed action. Never send anything to a real mouse during this plan.
- Settings write template stays unchanged (`write_bytes()` writes `03` at bytes 61, 62, 70, 71); all other bytes outside the edited field are copied verbatim.
- Normal paths allow only confirmed values/actions. Existing live-tested Right/Middle/Back mappings still need Experimental; newly extrapolated sleep options, custom Fire pairs, standard HID keys/modifier combinations/Win need Experimental and visible labels.
- CLI stays dry-run by default with exact diffs/packets; GUI writes still require Review, pre-apply backup, and honest read-back reporting (never treat stale key-map read-back as verification).
- No new dependencies and no `Cargo.toml` changes. Workspace is not a git repository: do not run git or commit. Every task ends with its focused tests green and no warnings.
- TDD: write the failing tests first, run them, see them fail for the right reason, then implement the minimum. Keep existing tests passing after updating expectations that intentionally replace “guessed/500–1000 only” wording.

## Review Focus

- **Evidence and gating:** the three support levels must be distinguishable and a central classifier must gate protocol, CLI, and GUI alike. Pinned by `support_levels_distinguish_confirmed_live_tested_and_experimental`, `action_support_and_write_gate_distinguish_confirmed_live_tested_and_experimental`, `toggling_experimental_off_is_refused_while_any_new_edit_depends_on_it`.
- **Exact wire values:** only the captured settings bytes and key-action vectors encode/decode as allowed; keyboard usages and Fire ranges reject everything outside the curated rules. Pinned by `captured_action_vectors_encode_and_decode_exactly`, `keyboard_modifiers_and_hid_usages_round_trip_only_from_curated_table`, `sleep_setters_accept_only_captured_or_original_options`.
- **Preservation:** unknown bytes, unlisted sleep values, zero/unknown/unsupported codes, and macros pass through read-modify-write untouched and are never offered as writable. Pinned by `unknown_debounce_raw_is_preserved_until_explicitly_replaced`, `sleep_unlisted_raw_value_is_preserved_until_replaced`, `unknown_and_macro_codes_are_not_rounded_into_actions`, `typed_action_validation_preserves_unknown_keys_and_backup_bytes`.
- **No hidden bypass:** CLI hex input works only when it decodes to an allowed action; the Experimental flag cannot unlock macros, unsupported prefixes, or arbitrary HID usages; no `0x15` shape/builder exists. Pinned by `raw_hex_resolution_accepts_only_decodable_actions_and_respects_support`, `op15_and_macro_codes_have_no_captured_shape_or_action`.
- **GUI honesty and state:** dirty badges/was hints, disabled uncaptured sleep options, inline Fire/keyboard validation, preserved unsupported rows, and review warnings all agree with the model. Pinned by the model and app tests in Tasks 5–8.
- **Minimum window:** the longer Performance/Buttons pages stay scrollable and free of overlap at 960×640 as well as 1120×780. Pinned by the Task 9 screenshot inspection.

---

### Task 1: Protocol settings — polling, debounce, sleep timers

**Files:**
- Modify: `crates/m725-protocol/src/settings.rs`, `crates/m725-protocol/src/lib.rs`
- Test: `crates/m725-protocol/tests/settings.rs`

**Interfaces:**
- Produces in `settings.rs` (re-exported from `lib.rs`):
  - `pub const SLEEP_BT_L1_OFFSET: usize = 77;`, `SLEEP_BT_L2_OFFSET = 78`, `SLEEP_G24_L1_OFFSET = 79`, `SLEEP_G24_L2_OFFSET = 80`, `DEBOUNCE_OFFSET: usize = 81`
  - `PollingRate { Hz125, Hz250, Hz500, Hz1000 }` with `code()`, `hz()`, `from_code(code)` (codes `0x00..=0x03`; others `None`)
  - `Debounce { Ms6, Ms8, Ms12 }` with `code()`, `ms()`, `from_code(code)` (codes `0x00..=0x02`)
  - `SleepField { BtLevel1, BtLevel2, G24Level1, G24Level2 }` with `pub const ALL: [SleepField; 4]`, `offset(self) -> usize`, `label(self) -> &'static str` (`"Bluetooth Level 1"`, `"Bluetooth Level 2"`, `"2.4G Level 1"`, `"2.4G Level 2"`)
  - `pub struct SleepOption { pub minutes: u8, pub confirmed: bool }`
  - `pub fn sleep_options(field: SleepField) -> &'static [SleepOption]`
  - `pub enum SleepError { NotAnOption { field: SleepField, minutes: u8 }, NotCaptured { field: SleepField, minutes: u8 } }`; add `SettingsError::Sleep(SleepError)` with `From<SleepError>`
  - `SettingsBlock::{debounce_raw(&self)->u8, debounce(&self)->Option<Debounce>, set_debounce(&mut self, Debounce), sleep_minutes(&self, SleepField)->u8, set_sleep_minutes(&mut self, SleepField, u8)->Result<(), SettingsError>, set_sleep_minutes_unverified(&mut self, SleepField, u8)->Result<(), SettingsError>}`

**Data fixed by the spec:**

| Field | Byte | Options (minutes) | Confirmed options |
|---|---:|---|---|
| Bluetooth Level 1 | 77 | 1, 2, 3, 5, 10, 15 | 3, 5, 10, 15 |
| Bluetooth Level 2 | 78 | 1, 2, 3, 5, 10, 15, 30 | 10, 15, 30 |
| 2.4G Level 1 | 79 | 1, 2, 3, 5, 10, 15 | 3, 5 |
| 2.4G Level 2 | 80 | 1, 2, 3, 5, 10, 15, 30 | 10, 15 |

- [ ] **Step 1: Write the failing tests** in `crates/m725-protocol/tests/settings.rs`

Add tests covering:
- `polling_rates_round_trip_four_codes_and_unknown_is_none`: codes/hz for all four; `0x04`, `0xFF` -> `None`; `set_polling` changes only byte 11.
- `debounce_round_trips_and_set_changes_only_byte_81`: all three codes; helper `assert_only_changed`.
- `unknown_debounce_raw_is_preserved_until_explicitly_replaced`: an unknown raw debounce byte decodes to `None`, survives edits to other fields byte-for-byte, and changes only byte 81 when explicitly replaced.
- `sleep_fields_map_to_bytes_77_through_80_and_preserve_other_bytes`: each `field.offset()`; setting each option changes only that byte and leaves bytes 61, 62, 70, 71 and all unlisted tail bytes unchanged.
- `sleep_setters_accept_only_captured_or_original_options`: for every field, every `confirmed` option succeeds through `set_sleep_minutes`; every uncaptured option returns `SettingsError::Sleep(SleepError::NotCaptured { .. })` without mutating; `set_sleep_minutes_unverified` accepts every option in that field's list; `0`, `4`, `99`, `255` return `NotAnOption` without mutating; lists match the table above exactly.
- `sleep_unlisted_raw_value_is_preserved_until_replaced`: build a block with byte 77/80 set to `0x07`; `sleep_minutes` reports `7`; replacing another field leaves `7` verbatim; explicitly setting the field to a listed option changes that byte only.
- Extend the existing write-template coverage to assert the captured baseline block still produces `03` at bytes 61, 62, 70, 71 and identical other bytes.

- [ ] **Step 2: Run the tests and watch them fail**

Run: `cargo test -p m725-protocol --test settings`
Expected: compile failures for the missing variants/methods/constants.

- [ ] **Step 3: Implement the minimal settings changes**

- Extend `PollingRate`; update the doc comments in `settings.rs` and `PROTOCOL.md` references only where they still claim 500/1000 only (do not rewrite capture evidence).
- Implement `Debounce`, offsets, `SleepField`, the static option tables, `SleepError`, and the three new `SettingsBlock` methods. `sleep_minutes` reads the raw byte directly; `set_sleep_minutes*` touches only `field.offset()`. Leave `write_bytes()` and every existing setter unchanged.
- Re-export the new public types/functions from `m725-protocol/src/lib.rs`.

- [ ] **Step 4: Run the focused and protocol suites**

Run: `cargo test -p m725-protocol`
Expected: all protocol tests pass, no warnings.

---

### Task 2: Protocol key-map actions — central codec and evidence levels

**Files:**
- Modify: `crates/m725-protocol/src/keymap.rs`, `crates/m725-protocol/src/lib.rs`
- Test: `crates/m725-protocol/tests/keymap.rs`, `crates/m725-protocol/tests/ops.rs`

**Interfaces:**
- Produces in `keymap.rs` (re-exported from `lib.rs`):
  - `Support { Confirmed, LiveTested, Experimental }` replacing `Guessed`
  - `FixedAction { LeftClick, MiddleClick, RightClick, Back, Forward, DpiCycle, PlayPause, VolumePlus, Sleep, WakeUp, Power, Copy, Undo }` with `pub const ALL: &'static [FixedAction]`, `code(self) -> u32`, `name(self) -> &'static str` (existing CLI names plus `play-pause`, `volume-plus`, `sleep`, `wake-up`, `power`, `copy`, `undo`), `display(self) -> &'static str`, `support(self) -> Support`
  - `pub struct KeyboardKey { pub usage: u8, pub name: &'static str, pub label: &'static str }`
  - `pub const KEYBOARD_KEYS: &[KeyboardKey]` and `pub fn keyboard_key_by_name(name: &str) -> Option<KeyboardKey>`, `pub fn keyboard_key_by_usage(usage: u8) -> Option<KeyboardKey>`
  - `pub struct KeyboardModifiers(u8)` with `bits(self)->u8`, `from_bits(bits:u8)->Option<Self>` (only `0..=0x0F`), `contains(self, Self)->bool`, `union(self, Self)->Self`, constants `CTRL=0x01`, `SHIFT=0x02`, `ALT=0x04`, `WIN=0x08`
  - `pub enum KeyAction { Fixed(FixedAction), Fire { interval_ms: u8, count: u8 }, Keyboard { modifiers: KeyboardModifiers, key: KeyboardKey } }` (derives `Copy`)
  - `pub enum KeyActionError { FireZeroInterval, FireZeroCount, KeyboardModifierBits(u8), KeyboardUsage(u8) }`
  - `pub fn encode_key_action(KeyAction) -> Result<u32, KeyActionError>`, `pub fn decode_key_action(u32) -> Option<KeyAction>`, `pub fn action_support(KeyAction) -> Support`, `pub fn action_display(KeyAction) -> String`

**Curated keyboard table (USB HID Keyboard usages):**

- Letters `a..z` = `0x04..=0x1D`, names lowercase, labels `A..Z`; digits `0..9` = `0x27, 0x1E..=0x26` (so `0` is `0x27`), labels `0..9`.
- `enter 28`, `escape 29`, `backspace 2A`, `tab 2B`, `space 2C`, `minus 2D`, `equal 2E`, `left-bracket 2F`, `right-bracket 30`, `backslash 31`, `semicolon 33`, `quote 34`, `grave 35`, `comma 36`, `period 37`, `slash 38`, `caps-lock 39`.
- `f1..f12` = `3A..=45`; `print-screen 46`, `scroll-lock 47`, `pause 48`, `insert 49`, `home 4A`, `page-up 4B`, `delete 4C`, `end 4D`, `page-down 4E`, `right 4F`, `left 50`, `down 51`, `up 52`, `num-lock 53` (79 keys total). Labels use normal titles (`Left Arrow`, `Page Up`, etc.). Do not add any other usage (notably not `0x32`).

**Wire and support rules:**
- Fixed codes: mouse `0x100100/0x100400/0x100200/0x100800/0x101000`, DPI cycle `0x130300`; multimedia `0x30CD00`, `0x30E900`; system `0x400100`, `0x400200`, `0x400400`; Office `0x201006`, `0x20101D`. Middle/Right/Back are `LiveTested`; all other fixed actions are `Confirmed`.
- Fire `0x14 II NN`: decode only when both bytes are non-zero; support is `Confirmed` only for `(50,2)` and `(10,3)`, otherwise `Experimental`. Encoding rejects zero interval or count.
- Keyboard `0x20 MM UU`: `MM` in `0..=0x0F` and a curated `UU` decodes as Keyboard; support is `Confirmed` only for no-mods+A, Ctrl+B, Shift+B, Alt+B; all other curated keys/modifier combinations (including any Win bit) are `Experimental`. `0x20 0x10 UU` decodes only as Office Copy (`0x06`) or Undo (`0x1D`); any other usage/prefix/macro code returns `None`. Encoding rejects modifier bits above `0x0F` and usages outside the curated table.
- `action_display`: fixed actions use `FixedAction::display`; Fire is `"Fire {interval} ms / {count} keys"`; Keyboard is `"Keyboard A"` / `"Keyboard Ctrl + Shift + Z"` in Ctrl, Shift, Alt, Win order.
- `KNOWN_KEY_CODES` keeps only the 13 fixed-action entries (each name/code/support matching `FixedAction`); update `key_code_by_name`/`key_code_info` docs. `KeyMapBlock` storage/setters stay byte-preserving and unchanged.

- [ ] **Step 1: Write the failing tests**

In `keymap.rs` tests, replace old `Guessed` expectations and add:
- `support_levels_distinguish_confirmed_live_tested_and_experimental`: fixed classification, Fire pairs vs custom, four keyboard captures vs another key/combo/Win.
- `captured_action_vectors_encode_and_decode_exactly`: round-trip every fixed code above plus `14 32 02`, `14 0A 03`, `20 00 04`, `20 01 05`, `20 02 05`, `20 04 05`; assert support for each.
- `fire_decode_rejects_zero_and_support_requires_experimental_outside_captured_pairs`: `0x140002`, `0x143200`, `0x140000` -> `None`; encode errors for zero; `25/4` encodes/decodes as Experimental.
- `keyboard_modifiers_and_hid_usages_round_trip_only_from_curated_table`: all 79 keys with each single modifier round-trip; `from_bits(0x10)` is `None`; unknown usage `0x32`, `0x00`, `0x65` fail encode; modifier order/display examples (`Ctrl + B`, `Win + A` with Win experimental).
- `office_marker_is_not_keyboard_and_only_copy_undo_decode`: `0x201006`/`0x20101D` are Fixed Copy/Undo; other `0x2010UU` are `None`; `0x201005` is not keyboard (0x10 is not a keyboard modifier mask).
- `unknown_and_macro_codes_are_not_rounded_into_actions`: `0x700000`, `0x30CD01`, `0x400300`, `0x600000`, `0xA03000`, `0xA03100`, `0xFFFFFF`, `0x130100` all decode `None`; `0x20` shapes with unsupported usages do not decode.
- `keyboard_key_table_covers_the_curated_standard_set`: length 79, no duplicate usage/name, spot-check boundaries (`a 0x04`, `z 0x1D`, `0 0x27`, `9 0x26`, `f12 0x45`, `num-lock 0x53`).

In `ops.rs`, add `op15_and_macro_codes_have_no_captured_shape_or_action`: `is_captured_shape(0x15, len, offset)` is false for representative observed-macro lengths/offsets, `write_settings_chunks`/`write_keymap_chunks` still use only `OP_WRITE_SETTINGS`/`OP_WRITE_KEYMAP`, and keymap op09 test data can carry a macro code only as preserved bytes.

- [ ] **Step 2: Run the tests and watch them fail**

Run: `cargo test -p m725-protocol --test keymap --test ops`
Expected: compile failures for missing action/table APIs.

- [ ] **Step 3: Implement the codec and update exports**

Replace `Support::Guessed` with the three-level enum across the crate; build the fixed-action table, keyboard table, modifiers, encode/decode/support/display helpers; update `KNOWN_KEY_CODES`, `lib.rs` re-exports (add the new types/functions, keep old key-map block helpers), and existing tests that intentionally referenced `Guessed`.

- **Workspace compatibility in the same task:** update every existing `Support::Guessed` reference so dependent crates still compile and their existing tests stay green: in `m725-cli/src/lib.rs` map the three support labels (`confirmed`/`live-tested`/`experimental`) and treat any non-`Confirmed` support as requiring the flag; in `m725-cli/tests/cli_logic.rs`, `m725-gui/src/model.rs`, `m725-gui/src/app.rs`, and existing tests replace `Guessed` with `LiveTested` while keeping their current behavior/messages until Tasks 4–7 deliberately replace those paths (including any formatted expectation that still says `guessed`, which now says `live-tested`). Do not add new behavior here beyond the mechanical enum rename.

- [ ] **Step 4: Run the protocol and existing workspace compatibility tests**

Run: `cargo test -p m725-protocol` and `cargo test --workspace`
Expected: all tests pass with the mechanical rename (no warnings); new behavior for CLI/GUI arrives in later tasks.

---

### Task 3: CLI settings — polling, debounce, sleep

**Files:**
- Modify: `crates/m725-cli/src/lib.rs`, `crates/m725-cli/src/main.rs`
- Test: `crates/m725-cli/tests/cli_logic.rs`

**Interfaces:**
- Clap:
  - `Command::Debounce { cmd: DebounceCmd }`, `DebounceCmd::Set { ms: u32, apply: bool }` (`ms` validated by the plan helper)
  - `Command::Sleep { cmd: SleepCmd }`, `SleepCmd::Set { field: String, minutes: u32, experimental: bool, apply: bool }`
  - update help text: polling supports 125/250/500/1000; add debounce/sleep command docs and key-map docs for the Task 4 grammar.
- Produces in `lib.rs`:
  - `pub fn parse_sleep_field(input: &str) -> Result<SleepField, String>` accepting exactly `bt-l1`, `bt-l2`, `2g4-l1`, `2g4-l2`
  - `pub fn plan_debounce_set(old: &SettingsBlock, ms: u32) -> Result<(SettingsBlock, String), String>`
  - `pub fn plan_sleep_set(old: &SettingsBlock, field: SleepField, minutes: u32, experimental: bool) -> Result<(SettingsBlock, String), String>`
  - extend `plan_polling_set(old, rate)` to accept 125/250/500/1000 and reject anything else with a message listing all four.

**Behaviour/messages:**
- `plan_debounce_set`: map 6/8/12 ms; otherwise `Err("unsupported debounce {ms} ms; supported values: 6, 8, 12")`; unchanged summary `"Debounce: already 8 ms (no change)"`; changed summary `"Debounce: {before} -> {ms} ms"` where unknown raw is `"unknown code 0xNN"`.
- `plan_sleep_set`: reject values not in that field’s original option list before any gating; uncaptured original options require `experimental` and otherwise error mentioning `--experimental` and that the option was not captured. Summary names `field.label()` and minutes, e.g. `"Sleep 2.4G Level 1: 3 min -> 15 min [experimental]"`; unchanged `"Sleep Bluetooth Level 1: already 10 min (no change)"`. Add `[experimental]` only when the chosen option is uncaptured.
- Main: dispatch `Command::Debounce`/`Command::Sleep`. Resolve/validate field/ms before opening the device; read settings; plan; reuse `apply_or_dry_run_settings`. No other write path changes.
- `format_settings`: add debounce and all four sleep lines after polling. Examples:
  - `"  debounce: 8 ms (byte 81 = 0x01)"` or `"  debounce: unknown code 0x03 (byte 81)"`
  - `"  sleep Bluetooth Level 1: 3 min (byte 77 = 0x03)"`
  - `"  sleep Bluetooth Level 2: 10 min (byte 78 = 0x0A)"`
  - for an uncaptured but listed value append `" [not captured]"`; for an unlisted raw value use `"  sleep {label}: unlisted {raw} min (byte {offset} = 0xNN, preserved)"`.
  - Replace the stale “500/1000 only” wording in help/docs/comments.

- [ ] **Step 1: Write failing tests** in `cli_logic.rs`
  - Update `parses_all_subcommands` for all four polling rates, debounce (default and `--apply`), and sleep field/experimental flags; add malformed/out-of-range arguments to `rejects_out_of_range_arguments`.
  - `polling_plan_covers_all_four_rates_and_rejects_others`: transition 500 -> 125/250/1000 each changes only byte 11; unknown raw replaced; `0`, `100`, `501`, `2000` rejected with all supported rates in the error.
  - `debounce_set_plan_changes_only_byte_81_and_rejects_other_values`: 6/8/12 accept/change only byte 81; already-set summary; reject 0/7/1000.
  - `sleep_set_plan_gates_uncaptured_options_and_rejects_non_options`: parse all four field aliases and reject `bt-l3`/empty; each confirmed option works without flag; e.g. 2.4G L1 `10`/`15` changes only byte 79 only with `experimental`, summary has `[experimental]`; `7`/`0` rejected with or without flag; unchanged confirmed output.
  - `settings_format_names_polling_debounce_and_sleep_honestly`: baseline output includes 500 Hz, 8 ms debounce, four sleep values; a modified block with uncaptured listed 15 on 2.4G L1 shows `[not captured]`; raw 7 on byte 77 shows `unlisted 7 min ... preserved`; unknown debounce raw shows unknown code.

- [ ] **Step 2: Run the CLI tests and watch them fail**

Run: `cargo test -p m725-cli --test cli_logic`
Expected: compile failures for missing commands/planners and stale polling test failure.

- [ ] **Step 3: Implement command plumbing, planners, and formatting**

Keep `apply_or_dry_run_settings` unchanged; make sure errors return before `open()` where input is invalid.

- [ ] **Step 4: Run `cargo test -p m725-cli`**

Expected: current tests pass; Task 4 will update key-map-specific CLI code.

---

### Task 4: CLI key-map — typed actions, grammar, gating

**Files:**
- Modify: `crates/m725-cli/src/lib.rs`, `crates/m725-cli/src/main.rs`
- Test: `crates/m725-cli/tests/cli_logic.rs`

**Interfaces:**
- Replace `resolve_key_code`/`code_write_allowed` with:
  - `pub fn resolve_key_action(input: &str) -> Result<KeyAction, String>`
  - `pub fn action_write_allowed(action: KeyAction, experimental: bool) -> bool` (`action_support(action) == Support::Confirmed || experimental`)
  - `pub fn plan_keymap_set(old: &KeyMapBlock, record: usize, action: KeyAction, experimental: bool) -> Result<(KeyMapBlock, String), String>`
- Main `cmd_keymap`: resolve action and check `action_write_allowed` before opening the device; then read keymap, plan, and reuse `apply_or_dry_run_keymap`.
- Keep `KeymapCmd::Set { record, code, experimental, apply }` unchanged.

**Accepted `--code` grammar (trimmed, lowercase fixed/modifier/key names except accepted hex digits):**
- Fixed names: `left-click`, `middle-click`, `right-click`, `back`, `forward`, `dpi-cycle`, `play-pause`, `volume-plus`, `sleep`, `wake-up`, `power`, `copy`, `undo`.
- Fire: `fire:<interval>:<count>`, both decimal `u8` in `1..=255` (`fire:50:2` and `fire:10:3` confirmed; others need `--experimental`).
- Keyboard: `key:<key-name>` or `<mods>+key:<key-name>`, where `<mods>` is one or more of `ctrl`, `shift`, `alt`, `win` joined by `+` (no duplicates, e.g. `ctrl+shift+key:z`, `win+key:a`). `<key-name>` must be one of the 79 curated names from Task 2. The four captured forms work normally; all others (and anything with `win`) need `--experimental`.
- Hex: `0x...`, `0X...`, or bare hex (existing rules); decode with `decode_key_action`. Accept only when it decodes to an allowed action; reject unknown/malformed/out-of-24-bit codes with clear messages. A code needing Experimental is returned by `resolve_key_action` but refused by the command/plan without the flag; unknown/macro/unsupported codes are always refused.
- `plan_keymap_set`: validate record `0..=41`, gate on support (refuse non-confirmed without Experimental), encode via `encode_key_action`, call `KeyMapBlock::set_code`, preserve all other bytes. Summary uses `record {record}: {desc(old)} -> {desc(new)}` and `already ... (no change)`; `desc(0) = "empty"`, decodable = `0xNNNNNN {action_display} ({support label})`, other = `0xNNNNNN unknown`.
- `format_keymap`: decode non-zero codes with `decode_key_action`; line suffix uses `(confirmed)`, `(live-tested)`, or `(experimental)`, or `unknown`; zero runs unchanged.
- Update `support_label` (`confirmed`/`live-tested`/`experimental`) and all stale comments/help mentioning guessed/500–1000/only three codes.

- [ ] **Step 1: Write failing tests** in `cli_logic.rs`
  - `typed_key_code_resolution_covers_fixed_fire_and_keyboard_grammar`: every fixed name resolves; `fire:50:2`/`fire:10:3` and custom `fire:25:4`; `key:a`, `ctrl+key:b`, `shift+key:b`, `alt+key:b`, `ctrl+shift+key:z`, `win+key:a`; support values match.
  - `typed_key_code_resolution_rejects_bad_grammar`: empty, `fire:0:2`, `fire:50:0`, `fire:50`, `fire:300:2`, `key:not-a-key`, `key:` , `ctrl++key:b`, `ctrl+ctrl+key:b`, `super+key:a`, uppercase known names, unknown names.
  - `raw_hex_resolution_accepts_only_decodable_actions_and_respects_support`: known fixed hex, Fire and keyboard hex decode/support correctly; `0x700000`, `0xA03000`, `0xA03100`, `0x130100`, `0x2010FF`, `0x30CD01`, `0xFFFFFF` rejected; `0x201006` resolves Copy.
  - `action_support_and_write_gate_distinguish_confirmed_live_tested_and_experimental`: confirmed allowed without flag; `back`/`right-click`/`middle-click` are live-tested; custom Fire, other keyboard combos/Win and sleep-style new extrapolations are experimental; all non-confirmed allowed with `experimental`.
  - Update `plan_keymap_set_...` tests to the new typed signature and add: confirmed Fire/keyboard/fixed changes only the 3 record bytes; custom Fire (25/4), `ctrl+shift+key:z`, `win+key:a` refused without flag, accepted with flag; `back` still refused/accepted by flag; record 42 rejected; no-op summary.
  - `keymap_format_names_new_actions_and_support_levels`: baseline fixed codes show confirmed/live-tested; block with `14 32 02`, `14 19 04`, `20 00 04`, `20 08 04`, `30 CD 00`, `40 02 00`, `20 10 06` formats names and `(confirmed)/(experimental)` honestly; `0x700000` formats unknown.

- [ ] **Step 2: Run `cargo test -p m725-cli --test cli_logic` and watch failures.**

- [ ] **Step 3: Implement resolution, planner/gating, formatting, and main dispatch changes.**

- [ ] **Step 4: Run `cargo test -p m725-cli`**

Expected: all CLI tests pass, no warnings.

---

### Task 5: GUI pure model — draft setters, gating, review labels/warnings

**Files:**
- Modify: `crates/m725-gui/src/model.rs`
- Test: `crates/m725-gui/tests/model.rs`

**Interfaces (exact public additions in `model.rs`):**
- `Draft`:
  - `debounce(&self) -> Option<Debounce>`, `base_debounce(&self) -> Option<Debounce>`, `set_debounce(&mut self, Debounce)`
  - `sleep_minutes(&self, SleepField) -> u8`, `base_sleep_minutes(&self, SleepField) -> u8`, `set_sleep_minutes(&mut self, SleepField, u8) -> Result<(), String>`
  - `set_action(&mut self, record: usize, action: KeyAction) -> Result<(), String>`
  - `set_fire(&mut self, record: usize, interval_ms: u8, count: u8) -> Result<(), String>`
  - `set_keyboard(&mut self, record: usize, modifiers: KeyboardModifiers, key: KeyboardKey) -> Result<(), String>`
  - existing `set_key(&mut self, record, code)` stays and delegates: decode via `decode_key_action`, reject undecodable code, then `set_action`.
  - `set_polling`, preset setters, `discard`, dirty state, and `experimental` toggling remain.
- Free helpers:
  - keep `key_code_display(code) -> &'static str` for fixed actions only (unchanged values for fixed codes; new fixed actions included; other codes `"Unknown"`), if useful to existing UI.
  - add `pub fn key_action_display(code: u32) -> String` (0 -> `"Unassigned"`, decodable -> `action_display`, else `"Unknown"`), `pub fn key_action_support(code: u32) -> Option<Support>`, `pub fn key_action_change_label(code: u32) -> String` (0 -> `"Empty"`, decodable -> display, else `"0xNNNNNN (unknown)"`).

**Rules:**
- `set_sleep_minutes`: reject non-option values with a clear “not an option for {label}; options are ...” message; reject uncaptured original options without Experimental with a message naming the option, “not captured”, and Experimental controls; write confirmed options normally. Reverting to the base value removes the dirty/experimental dependency.
- `set_action`: reject record >= 42, encode with `encode_key_action` (error maps to clear zero/usage/mods message), then classify `action_support`; Confirmed writes normally; LiveTested/Experimental require `self.experimental` and are refused with support-specific wording otherwise. `set_fire` and `set_keyboard` construct the action and route through `set_action`.
- `pending_experimental`: returns true for existing RGB/extended DPI, any pending sleep field whose target differs and is not a confirmed option, and any pending key-map record whose target differs and is either undecodable (non-zero) or not `Support::Confirmed`. Debounce and all polling rates are confirmed.
- `review()` `ChangeLine`s:
  - keep polling line; add if changed: `"Debounce: {base} → {target}"` using `"{ms} ms"` or `"unknown (0xNN)"`, `experimental: false`.
  - add changed sleep fields in `SleepField::ALL` order: `"Sleep {label}: {base} → {target}"`; format listed minutes as `"{n} min"`, unlisted raw as `"{n} min (unlisted, preserved)"`; append `" [experimental]"` and set `experimental: true` when target is a listed uncaptured option.
  - key-map ChangeLine area/notes stay: `"Button {record} ({physical}): {base label} → {target label}"`; suffix `" [live-tested]"` for LiveTested, `" [experimental]"` for Experimental or undecodable non-zero target; `ChangeLine.experimental = support != Confirmed`. Update existing expectations from `[experimental]` where the target is live-tested.
  - Experiment warning text: `"This write includes experimental choices: experimental sleep options, custom Fire interval/count, standard keyboard keys or modifier combinations/Win, live-tested Right/Middle/Back mouse mappings, custom LED colours, or DPI outside 400–4,050. Extrapolated choices were not individually captured on this mouse."`
  - Keep stale key-map read-back and left-click warnings unchanged in meaning. Diffs still come from generic `diff_bytes`.

- [ ] **Step 1: Write failing tests** in `crates/m725-gui/tests/model.rs`
  - `fresh_draft_reads_debounce_and_sleep_fields`: baseline debounce 8 ms and sleep bytes [3,10,3,10].
  - `debounce_and_confirmed_sleep_changes_are_summarized_without_opt_in`: set debounce 12, sleep BtL2 30 / G24L2 15; change lines exact, settings diff offsets only 78/80/81, no experimental flag.
  - `uncaptured_sleep_options_require_experimental_and_preserve_raw_values`: 2.4G L1 15 refused off, accepted on, `pending_experimental` true, diff byte 79, `[experimental]`; reverting to 3 clears pending; non-option 7 rejected; manually crafted base with raw 7 round-trips unmodified through unrelated edits and review labels it unlisted/preserved.
  - `typed_actions_set_fixed_fire_keyboard_and_new_fixed_codes`: confirmed fixed actions (`play-pause`, `sleep`, `copy`, etc.), captured Fire pairs and four captured keyboard actions work without opt-in; unsupported/unknown code via `set_key` rejected and leaves bytes unchanged; setting same action is no-op.
  - `toggling_experimental_off_is_refused_while_any_new_edit_depends_on_it`: for custom Fire, non-captured keyboard key/combo/Win, uncaptured sleep option: refused without flag; accepted with flag; `pending_experimental` true; `set_experimental(false)` refused until reverted; after revert allowed and `pending_experimental` false. Existing live-tested back also keeps its behavior.
  - `review_labels_and_warnings_name_new_features`: exact display strings (`Fire 50 ms / 2 keys`, `Keyboard Ctrl + B`, `Play/Pause`, `Volume +`, `Sleep`, `Wake Up`, `Power`, `Copy`, `Undo`), `[live-tested]` for Back/Right/Middle, `[experimental]` for extrapolated choices, updated warning text, unchanged stale read-back/left-click warnings.
  - `format_helpers_label_new_actions_and_live_tested_vs_experimental`: `key_action_display`, `key_action_support`, `key_action_change_label` for zero, fixed, Fire, keyboard, unknown/macro.
  - `typed_action_validation_preserves_unknown_keys_and_backup_bytes`: record 6/7 unknown baseline records remain byte-identical when editing other records; unknown code cannot be written; `discard()` restores all blocks; invalid record index rejected.

- [ ] **Step 2: Run the model tests and watch failures**

Run: `cargo test -p m725-gui --test model`
Expected: compile failures/new expectations fail.

- [ ] **Step 3: Implement model methods and labels**, replacing `Support::Guessed`/`key_code_info` classification with the central decoder/support classifier.

- [ ] **Step 4: Run `cargo test -p m725-gui --test model`**

Expected: green, no warnings.

---

### Task 6: GUI Performance page

**Files:**
- Modify: `crates/m725-gui/src/app.rs`
- Test: unit tests in `crates/m725-gui/src/app.rs`

**UI helpers/tests:**
- Add pure app helpers:
  - `fn sleep_option_text(option: SleepOption, experimental: bool) -> String` → `"{n} min"`, appending `" · experimental"` when `!option.confirmed && !experimental`.
  - `fn sleep_selected_text(field: SleepField, raw: u8, experimental: bool) -> String` → listed captured `"{n} min"`; listed uncaptured with Experimental off `"{n} min · experimental"`; unlisted raw `"Unlisted value {raw} min (preserved)"`.
  - `fn polling_title(rate: PollingRate) -> String` → `"125 Hz"`, `"250 Hz"`, `"500 Hz"`, `"1,000 Hz"`.
- Add unit tests: `performance_sleep_labels_distinguish_experimental_and_preserved_values` (covers listed captured, listed uncaptured on/off, raw 7 unlisted, all four fields), `performance_polling_titles_use_thousands_separator`, and `pending_counts_attribute_debounce_and_sleep_edits_to_performance` (review settings total minus presets yields new Performance count; buttons remains 0).

**Page changes in `page_performance`:**
- Replace polling rows with `[Hz125, Hz250, Hz500, Hz1000]` via `polling_title`; keep `selectable`, base “previous setting” marker, `set_polling`, inline error clearing. Descriptions: 125/250 calm compatibility/load wording; 500 `"Factory default. Lowest USB load."`; 1000 existing wording. No row selected when raw polling is unknown; selecting overwrites only via explicit click.
- Add `widgets::section_header(ui, "DEBOUNCE", Some("Click response delay in milliseconds"))`; three `select_row`s for `Debounce::Ms6`, `Ms8` (`"Factory default"`), `Ms12`, selected from `draft.debounce()`, base marker from `draft.base_debounce()`, click calls `draft.set_debounce`.
- Add `widgets::section_header(ui, "SLEEP TIMERS", Some("Idle minutes before sleep; preserved if an unlisted value was read"))`. For each `SleepField::ALL`, a `row_frame_with` row showing label, `Modified`/`was {base} min` hints when changed, right-aligned `ComboBox::from_id_salt(("sleep-field", field.offset()))` (width ~190) with `sleep_selected_text`. In the menu iterate `sleep_options(field)`: `Button::selectable(selected, sleep_option_text(option, experimental))`, enabled only when `option.confirmed || experimental`; clicking calls `draft.set_sleep_minutes(field, option.minutes)` and `note_result(..., inline_error)`. Unlisted raw values remain in selected text and are untouched unless the user picks another option.
- Remove the old “Not available in this build” callout; add a calm Info callout: title `"About sleep timer options"`, body explaining direct-minute values that were captured are confirmed, remaining original-app options are marked experimental and unlock from the sidebar (not individually captured), and values outside the original lists are preserved but never offered.
- Sidebar Experimental copy: off `"Locks custom LED colours, extended DPI, live-tested mouse buttons, uncaptured sleep options, custom Fire settings, and extra keyboard keys."`; on `"Unlocked: custom LED colours, 50–12,800 DPI, live-tested mouse buttons, uncaptured sleep options, custom Fire settings, and standard keyboard keys/Win (extrapolated)."`
- Keep `!busy` gating and existing layout/colors; page already renders inside the vertical ScrollArea.

- [ ] **Step 1: Write failing helper/pending-count tests in `app.rs`.**
- [ ] **Step 2: Run `cargo test -p m725-gui --lib` and watch them fail.**
- [ ] **Step 3: Implement the page and sidebar copy.**
- [ ] **Step 4: Run `cargo test -p m725-gui --lib` (other app tests may depend on Task 7/8 items; keep additions compiling).**

---

### Task 7: GUI Buttons page — grouped actions and inline editors

**Files:**
- Modify: `crates/m725-gui/src/app.rs`
- Test: unit tests in `crates/m725-gui/src/app.rs`

**Helpers (pure, testable):**
- `fn action_menu_label(action: KeyAction) -> String`: `action_display` plus `" · live-tested"` for `Support::LiveTested` or `" · experimental"` for `Support::Experimental`; confirmed unchanged.
- `fn action_choice_enabled(action: KeyAction, experimental: bool) -> bool`: `action_support(action) == Support::Confirmed || experimental`.
- `fn action_groups() -> Vec<(&'static str, Vec<KeyAction>)>` (or equivalent) returning the ordered groups: Mouse & DPI (all six fixed), Fire keys (`Fire {50,2}`, `Fire {10,3}`), Keyboard (four captured actions `key:a`, `ctrl+key:b`, `shift+key:b`, `alt+key:b`), Multimedia (Play/Pause, Volume +), System Function (Sleep, Wake Up, Power), Office Key (Copy, Undo). Tests: `button_action_menu_groups_and_labels_cover_all_categories` and `button_action_choices_gate_live_tested_and_experimental`.

**Row behaviour:**
- Keep read-only `"Preserved"` handling for codes where `decode_key_action(current).is_none() && current != 0` (includes unknown factory codes and macros); keep hex/display meta and `was` hint. Use `key_action_change_label`/`key_action_display` so decoded new actions show friendly labels.
- For writable records, selected text: zero -> `"Unassigned"`; decodable -> `key_action_display(current)`, and when its support is non-confirmed append `" · live-tested"`/`" · experimental"` (honest even when Experimental is off); undecodable -> preserved path. Width may grow to ~190 but must fit at 960 px (row uses constraints; test visually).
- Dropdown `ComboBox::from_id_salt(("key-record", record))` lists grouped choices with muted non-interactive category headings (e.g. `ui.label(RichText::new(title).size(11.0).color(TEXT_MUTED))` inside a vertical block). Each action is `ui.add_enabled(action_choice_enabled(action, experimental), Button::selectable(selected, action_menu_label(action)))`. Clicking calls `note_result(draft.set_action(record, action), inline_error)`. With Experimental off, only confirmed fixed/Fire presets/four keyboard/multimedia/system/Office are enabled; live-tested mouse actions and any stored extrapolated action are disabled/preserved.
- **Inline Fire editor:** when current decodes to `KeyAction::Fire { interval_ms, count }` and `experimental` is on (and row enabled), render below the main row inside the same row frame: muted label `"Fire timing"`, `egui::DragValue::new(&mut interval).range(1..=255).speed(1.0)` labelled `"Interval (ms)"`, and same for count labelled `"Key count"`. If either changed, call `note_result(draft.set_fire(record, interval, count), inline_error)`. With Experimental off no editor: captured pairs remain selectable; an uncaptured stored pair shows its experimental label and is preserved unless replaced.
- **Inline keyboard editor:** when current decodes to `KeyAction::Keyboard { modifiers, key }` and `experimental` is on, render a compact editor below the row: checkboxes for `Ctrl`, `Shift`, `Alt`, `Win · experimental` reflecting bits; changing a checkbox updates modifiers and calls `draft.set_keyboard(record, new_mods, key)` (note error). Beside/below, a `ComboBox::from_id_salt(("keyboard-key", record))` selected text `key.label` listing all `KEYBOARD_KEYS` grouped for readability: Letters A–Z, Digits 0–9, Editing & symbols, Function & navigation. Selecting a key calls `set_keyboard(record, modifiers, key)`. With Experimental off no editor; four captured actions remain selectable; stored extrapolated keyboard actions show decoded label + experimental suffix and stay untouched unless replaced.
- Ensure borrowers (`draft` mutable, `inline_error`) follow existing row pattern; do not mutate unknown records. Keep left-click warning after row content unchanged.
- Rewrite footer note: off `"Pick captured controls from Mouse & DPI, Fire, Keyboard, Multimedia, System Function, and Office. Live-tested mouse buttons and extrapolated choices unlock with Experimental controls."`; on `"Experimental controls are on: live-tested mouse buttons, other original sleep options, custom Fire timing, standard USB HID keyboard keys, modifier combinations, and Win are available and labelled. Macros, other multimedia/system/Office entries, and HID keys outside the curated table are not offered; unknown factory codes stay preserved."`
- Replace the old “Not available in this build” callout with an honest Info callout: macros are not available (no upload support), and other original multimedia/system/Office functions or HID usages outside the curated list are not offered; unknown/macro codes remain read-only. Keep the stale read-back and left-click warnings.

- [ ] **Step 1: Write failing helper tests in `app.rs`.**
- [ ] **Step 2: Run `cargo test -p m725-gui --lib` and watch failures.**
- [ ] **Step 3: Implement grouped dropdown, inline editors, selected labels, and callout/copy changes.**
- [ ] **Step 4: Run `cargo test -p m725-gui --lib`**
Expected: app unit tests pass.

---

### Task 8: Demo scenarios for the new pages

**Files:**
- Modify: `crates/m725-gui/src/app.rs` (`Scenario`, `parse`, `apply_scenario`, scenario-parse test)
- Test: scenario-parse unit test in `app.rs`; existing `m725-gui/tests/demo.rs`

**Scenarios:**
- Keep `performance`, `buttons`, and all existing scenario names unchanged.
- Add `Scenario::PerformanceDirty` parsed from `"performance-dirty"`: set page Performance, `self.experimental = true`; on the draft call `set_experimental(true)`, `set_polling(PollingRate::Hz250)`, `set_debounce(Debounce::Ms12)`, `set_sleep_minutes(SleepField::BtLevel1, 10)`, `set_sleep_minutes(SleepField::BtLevel2, 30)`, `set_sleep_minutes(SleepField::G24Level1, 15)` (the last is the uncaptured experimental option). Ignore errors only if none expected, or assert debug.
- Add `Scenario::ButtonsExtended` parsed from `"buttons-extended"`: page Buttons, `self.experimental = true`; on draft call `set_experimental(true)`, record 3 = custom Fire `25` ms / `4` keys (`set_fire`), record 4 = `Keyboard` `CTRL|SHIFT` + `z` (`keyboard_key_by_name("z")`), record 5 = Play/Pause fixed, record 8 = Sleep, record 9 = Copy, record 10 = Volume +. Leave baseline unknown records 6/7 untouched so Preserved rows remain visible.
- Update `Scenario::Review` to include at least one new experimental setting (e.g. `set_sleep_minutes(G24Level1, 15)`), one uncaptured Fire/keyboard action, and captured multimedia/system/Office labels so the review dialog screenshot exercises new lines/warnings while retaining stale read-back and left-click coverage where possible.
- Update `scenario_names_parse_and_reject_unknown` for both new names while still rejecting unknown values.

- [ ] **Step 1: Update the scenario parse test first and watch it fail.**
- [ ] **Step 2: Add variants and apply arms; run `cargo test -p m725-gui --lib` and `cargo test -p m725-gui --test demo`.**
- [ ] **Step 3: Review no scenario triggers a real write (demo source only).**

---

### Task 9: Demo visual verification, docs, release build

**Files:**
- Read screenshots from `C:\Users\mayzen\AppData\Local\Temp\opencode\m725-shots\`
- Modify: `docs/phase6-gui.md`, `docs/phase7-implementation.md` (new), `PRODUCT.md`, `docs/parity-capture-findings.md`, `docs/superpowers/specs/2026-12-26-phase7-confirmed-features-design.md` (status)

- [ ] **Step 1: Run workspace tests**

Run: `cargo test --workspace`
Expected: all tests pass, no warnings. Record the test count for the docs.

- [ ] **Step 2: Build release**

Run: `cargo build --workspace --release`
Expected: success, no warnings.

- [ ] **Step 3: Capture demo screenshots at both sizes**

Use the existing hardware-free demo flow: `M725_GUI_DEMO=1`, a temp `M725_GUI_DATA_DIR`, `M725_GUI_SEED_DEMO_BACKUPS=1`, `M725_GUI_SCENARIO=<name>`, `M725_GUI_SCREENSHOT=<path>`, and `M725_GUI_SIZE=1120x780` / `960x640` (omit size for default if preferred). Capture:
- `performance` and `performance-dirty` at both sizes (polling rows, debounce, sleep states/disabled experimental options, badges/was hints, callout);
- `buttons` and `buttons-extended` at both sizes (grouped menus are closed by default; inspect row labels, editors, preserved rows, footer/callout);
- `review` (new labels/warnings) and spot-check existing `presets`, `experimental`, `backups`, `profile-save`, `toast`, `error`, `confirm-read`.

Open each PNG with the image reader. Inspect for clipped/overlapping rows, ComboBox selected text truncation, inline editor alignment at 960 px, unreadable disabled options, focus/contrast, scroll behavior, and vertical overflow. Fix any UI defect; if logic changes, add a failing test first and re-run affected checks.

- [ ] **Step 4: Update documentation**

- `PRODUCT.md`: replace stale “not confirmed/not read or written” statements for polling 125/250, debounce, sleep timers, Fire, standard keyboard, Play/Pause, Volume +, Sleep/Wake Up/Power, Copy/Undo; keep macros, other multimedia/system/Office entries, arbitrary HID usages, wireless/firmware and unknown codes explicitly unavailable; explain confirmed vs live-tested vs experimental gating.
- `docs/phase6-gui.md`: append a “Phase 7 confirmed features” section covering Performance rows/labels, Buttons groups/inline editors, sidebar/callout copy, new scenarios, verification screenshots, test/build results, remaining limits, and the fact that stale key-map read-back is still never treated as verification.
- Create `docs/phase7-implementation.md`: protocol additions (settings offsets/options, key-action codec/table/support), CLI commands and grammar, safety matrix, TDD/verification record, demo screenshot results, and explicit “live hardware writes not run in this pass; need separate approval”.
- `docs/parity-capture-findings.md`: change status to implemented per approved design while preserving capture evidence; update unsupported wording where confirmed features are now supported.
- Mark the design spec status approved and implemented (keeping the approved design content) and note the implementation plan.

- [ ] **Step 5: Final verification**

Run `cargo test --workspace` and `cargo build --workspace --release` again after any fixes/docs. Expected: all green, no warnings; no new dependencies. Do not run git/commit or any live mouse command.
