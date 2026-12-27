# GUI defaults, reset actions and 10,000 DPI cap design (approved 2026-12-26)

Status: **approved by user answers (2026-12-26), implemented in `m725-gui` only**.

Scope: `crates/m725-gui`. `m725-protocol` and `m725-cli` keep their existing
formula range (up to 12,800), evidence metadata and `--experimental` flags.
No new crates, no `Cargo.toml` changes, no hardware writes in automated tests.

## Factory baseline (captured first-launch defaults)

- DPI presets: 400 / 800 / 1,600 / 2,400 / 4,000 DPI, colours
  `#FF0000` red, `#0000FF` blue, `#00FF00` green, `#00FFFF` cyan,
  `#FF00FF` purple, all five enabled, active stage Dpi3 (index 2).
- Performance: polling 500 Hz, debounce 8 ms, sleep timers
  BT L1 3, BT L2 10, 2.4G L1 3, 2.4G L2 10 minutes.
- Buttons: Left click, Middle click, Right click, Forward, Back, DPI Cycle,
  then the two original unknown factory codes `0xA03000` and `0xA03100`;
  records 8..41 empty. Other preset/settings bytes (second DPI u16, unknown
  bytes) stay as read.

## Decisions

1. **Original value on DPI presets**: every active-stage card shows
   `Default N` and every stage card shows `Default N DPI` (the factory DPI
   above), permanently, next to the current value. The existing `was` hint
   for read-back values stays.
2. **10,000 DPI cap (GUI only)**: `Draft::set_preset_dpi` accepts multiples of
   50 in 50..=10,000 and rejects larger values; plus button, DragValue, slider
   and the range caption (`50 DPI steps · 50–10,000 range`) stop at 10,000.
   A read value above 10,000 is shown truthfully and its minus button moves
   it to 10,000.
3. **Restore defaults stages edits**: `Draft` gets
   `restore_preset_defaults`, `restore_performance_defaults`,
   `restore_button_defaults` and `restore_all_defaults`; each writes the
   factory values into the target blocks only. Nothing touches the mouse until
   Apply; Discard returns to the last read/written state. Errors surface as
   the existing inline error.
4. **Per-page button**: every page header has a secondary `Restore defaults`
   button (stacked under `Read from mouse` so 960x640 never collides).
   DPI presets, Performance and Buttons reset only their own page. Backups
   stages the whole mouse's factory defaults and toasts that the changes are
   pending Apply. Pages with no loaded snapshot or while busy disable it.
5. **Sidebar reset**: a `Restore app defaults` button sits directly above the
   Light/Dark/System switch. It stages all mouse defaults, sets the theme to
   System immediately (saved to `ui-settings.txt`), leaves saved profiles and
   backup files untouched, and pushes a toast explaining theme + pending
   state. Disabled when no snapshot is loaded or while busy.
6. **Remove "Abouts"**: delete the `About DPI and LED colours`, `About sleep
   timer options` and `Macros and other original functions are not offered`
   callouts. Keep the button-map read-back warning, the Backups "Backups are
   manual" callout, the short Buttons paragraph, and error callouts.

## Verification

- `tests/model.rs`: 10,000 cap, reset helpers for presets/performance/buttons,
  reset-all from the live baseline yields exactly Dpi2 750→800 and
  Dpi5 4,050→4,000, Discard after reset, second u16 preserved.
- `app.rs` unit tests: page→reset-scope mapping helper and scenario/helper
  expectations.
- `cargo test --workspace`, `cargo check --workspace --all-targets`.
- Refresh light/dark demo captures and composites; verify 1120x780 and
  960x640 layouts for clipping, the two reset controls, default labels and
  removed callouts.
