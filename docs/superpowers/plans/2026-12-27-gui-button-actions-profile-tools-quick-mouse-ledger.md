# Ledger - Button actions complete, profile tools and Quick mouse setup

Plan: `docs/superpowers/plans/2026-12-27-gui-button-actions-profile-tools-quick-mouse.md`

## Button actions (#1)

- `crates/m725-protocol/src/keymap.rs`: `FixedAction` extended 22 -> 40
  variants (`DpiPlus 0x130100`, `DpiMinus 0x130200`, 16 new multimedia:
  `OpenPlayer 0x308301`, `Stop 0x30B700`, `PreTrack 0x30B600`,
  `NextTrack 0x30B500`, `VolumeMinus 0x30EA00`, `Mute 0x30E200`,
  `WwwHome 0x302302`, `WwwRefresh 0x302702`, `WwwStop 0x302602`,
  `WwwBack 0x302402`, `WwwForward 0x302502`, `WwwFavorites 0x302A02`,
  `WwwSearch 0x302102`, `MyComputer 0x309401`, `Calculator 0x309201`,
  `Email 0x308A01`). Codes for the multimedia entries come from the original
  app's 18-entry table at `0x2D062C` (Play/Pause and Volume + already
  confirmed in captures `24`/`35`); DPI +/- come from that table and the
  default key-map data. Everything not wire-captured stays
  `Support::Experimental`; the confirmed set is unchanged (`LeftClick`,
  `Forward`, `DpiCycle`, `PlayPause`, `VolumePlus`, `Sleep`, `WakeUp`,
  `Power`, `Undo`, `Copy`); `MiddleClick`/`RightClick`/`Back` stay
  `LiveTested`.
- `KEYBOARD_KEYS` extended 79 -> 106: every non-modifier record of the
  original keyboard table at `0x2D0380` (114 records; 8 modifier-only records
  remain unsupported/preserved). Added `non-us-hash 0x32`, `num-slash 0x54`,
  `num-asterisk 0x55`, `num-minus 0x56`, `num-plus 0x57`, `num-enter 0x58`,
  `num-1..num-9 0x59..0x61`, `num-0 0x62`, `num-decimal 0x63`,
  `non-us-backslash 0x64`, `application 0x65`, `keypad-comma 0x85`,
  `international-1..5 0x87..0x8B`, `lang-1 0x90`, `lang-2 0x91`. Labels use
  standard USB HID names (original labels were placeholders). New keys are
  Experimental in protocol/CLI.
- `KNOWN_KEY_CODES` grew with all new fixed actions; CLI help/error text now
  says "curated 106-key table"; CLI `--experimental` gate covers the new
  entries.
- GUI `action_groups()`: `Mouse & DPI` adds DPI + / DPI -; `Multimedia` lists
  all 18 in original order after `Open Player`. `keyboard_key_groups()` adds
  `Number pad` and `International & extra` (six groups, 26/10/18/26/16/10).
  Chooser total: 42 choices (40 fixed + Fire + Keyboard).
- Tests updated in `crates/m725-protocol/tests/keymap.rs`,
  `crates/m725-cli/tests/cli_logic.rs`, `crates/m725-gui/tests/model.rs`;
  all pass.

## Profile tools (#4)

- `profile_store.rs`: `PROFILE_FORBIDDEN_CHARS = "<>:\"/\\|?#%&*="`,
  `PROFILE_EXPORT_FORMAT = "m725-control-profile"`,
  `PROFILE_EXPORT_VERSION = 1`; `validate_profile_name` refuses forbidden
  chars; `rename_profile`, `copy_profile`, `reset_profile_to_defaults`,
  `json_string_literal`, `export_profile_json`, `export_file_stem`,
  `default_export_path`, `write_export_file`, flat-JSON `JsonScan` /
  `parse_flat_json_object` / `parse_exported_profile`, `import_profile_file`.
- `model.rs`: `factory_default_backup(&Backup)` resets DPI presets (values,
  colours, all enabled, Dpi3 active), polling 500 Hz, debounce 8 ms, sleep
  3/10/3/10 min, key map to `DEFAULT_KEYMAP_CODES` + empty records 8..41,
  keeping unknown settings bytes, descriptor block and name; test
  `factory_default_backup_matches_draft_restore_all_defaults`.
- `tests/profile_store.rs`: 16 tests (forbidden chars, rename in place +
  duplicates + case-only + broken files, copy, reset, JSON export/import
  round trip, plain backup/profile text import, escaping + surrogate pairs,
  bad-file errors, stem/default path).
- `app.rs`: `Modal::{RenameProfile, CopyProfile, ConfirmResetProfile,
  ExportProfile, ImportProfile}`; state `export_path_input`,
  `import_path_input`, `import_name_input`; handlers
  `request_*/confirm_*`, `open_windows_mouse_settings`; modals
  `modal_profile_name`, `modal_confirm_reset_profile`,
  `modal_export_profile`, `modal_import_profile`; `copy_name_suggestion`
  helper; Backups rows gain Rename/Copy/Reset/Export ghost buttons and the
  profiles header gains `Import...`; five new scenarios; tests for scenario
  parsing and copy-name suggestion.
- Original app evidence: decompiled `0x46ed50`, `0x46edb0`, `0x46ede0`,
  `0x46f9c0`, `0x46ee40`, `0x46f080`, `0x46f5b0`, `0x40c940`;
  `DeviceProfile.xml`/`lan_en.xml`. Our export is a custom JSON envelope, not
  byte-compatible with the original app's `profileUUID` JSON. Linker controls
  (hidden in the original UI) remain unsupported.

## Quick mouse setup (#5)

- New `crates/m725-gui/src/mouse_setup.rs` (exported in `lib.rs`):
  `MOUSE_PROPERTIES_PROGRAM = "rundll32.exe"`,
  `MOUSE_PROPERTIES_ARGS = ["shell32.dll,Control_RunDLL", "main.cpl", "@0"]`,
  `mouse_properties_command()`, `open_mouse_properties()` (spawns on Windows,
  plain error on other platforms).
- Performance page first section `QUICK MOUSE SETUP` with card `Windows Mouse
  Properties`, explanatory copy, `Open mouse settings` button (disabled while
  busy or off Windows, tooltip shows the command). Toast on success/failure.
  Nothing sent to the mouse.
- `tests/mouse_setup.rs` (1 test) + module test pin the original
  `ShellExecuteW` arguments (`windowdeviceset_1` handler -> `main.cpl @0`).

## Demo evidence and docs

- Captures added under `captures/live-receiver-verification/`:
  `gui-backups-profile-tools.png` (+ `-narrow`, `-dark`), `gui-rename-profile.png`,
  `gui-copy-profile.png`, `gui-confirm-reset-profile.png`,
  `gui-export-profile.png` (+ `-dark`), `gui-import-profile.png`,
  `gui-performance-quick-mouse.png` (+ `-narrow`, `-dark`). Demo mode only;
  nothing applied or sent to hardware; the quick-mouse button was not clicked
  during captures.
- Docs updated: `PROTOCOL.md` (5.2 fixed-action table, layout notes, section
  7, section 8), `PRODUCT.md` (operating context, capabilities, unavailable
  list, evidence), `docs/phase6-gui.md` (developer hooks, known limits,
  appended 2026-12-27 section), `docs/parity-capture-findings.md` and
  `docs/phase7-implementation.md` (later-update notes), `captures/INDEX.md`
  (new rows), plan + this ledger.

## Gates (2026-12-27)

- `cargo test --workspace`: 298 passed, 0 failed.
- `cargo check --workspace --all-targets`: clean.
- `cargo build --workspace --release`: succeeded (`target/release/m725-gui.exe`
  8,981,504 B, `target/release/m725-cli.exe` 1,153,024 B).
- No `m725-gui`/`m725-cli` process left running; `.impeccable` absent; temp
  demo folders removed.

## Remaining

- Macro Management (#2): blocked on passive captures of the original app
  (macro creation, assignment, release modes, repeat, deletion, `0x15`
  upload). Checklist: `docs/macro-capture-plan.md`. No `0x15` code exists; do
  not send `0x15` without a separate design and explicit approval.
- Profile linker / program-linked profiles: unsupported (original controls
  hidden).
- Performance/Shoot page and generic settings (language/update): not selected
  by the user; out of scope.
