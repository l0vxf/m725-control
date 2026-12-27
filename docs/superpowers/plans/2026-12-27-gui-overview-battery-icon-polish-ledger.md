# Ledger - Overview macro labels, battery chip, app icon (2026-12-27)

Plan: `docs/superpowers/plans/2026-12-27-gui-overview-battery-icon-polish.md`

## Status: DONE

- **Macro names on Overview**: `overview_data` now takes `library: &[Macro]`
  and uses `code_display_with_library`; `page_overview` passes `&self.macros`.
  Test `overview_data_resolves_macro_names_and_missing_library_entries` covers
  `Macro macro_1 · Release Stop`, `Macro #1 3 times (not in library)`,
  library-free unresolved labels and non-macro rows. New scenario
  `overview-macro` (parse test updated) assigns records 3/4 to the demo
  macros; captures show both names on the hero rows 04/05 in light/dark.
- **Battery chip**: `BATTERY_CHIP_HEIGHT = 32`, icon 22px at 2.0px stroke,
  strong 14px text, `BORDER_STRONG()` outline, level fill/bolt via
  `battery_charge_color` (≤15% error, ≤30% warning, else success; unavailable
  muted). `icons::paint_battery` takes size/stroke/fill colour. Tests updated
  for the larger width budget (166/78/62 px thresholds) and added for the
  charge-colour thresholds and 22px/2.0px fill clearance (`m725-gui` 52 lib
  tests, +3). Captures: `gui-overview-battery-light.png`,
  `gui-overview-battery-dark.png`, `gui-overview-macro*.png` (incl. narrow
  960x640 where the chip compacts to `97%`).
- **App icon**: `assets/m725.ico` generated from `m725-mark.png` (multi-size
  PNG entries), compiled to `assets/m725-icon.res` (rc.exe 10.0.26100.0),
  linked by new `crates/m725-gui/build.rs` on Windows MSVC only (no new
  crates, no Cargo.toml edit). Verified `RT_GROUP_ICON` ID 1 exists in
  `target/release/m725-gui.exe` and the extracted 32x32 icon is the mark.
  Runtime `ViewportBuilder::with_icon` unchanged.
- **Docs**: `PRODUCT.md` (Overview battery wording, logo bullet, changelog
  bullet), `docs/phase6-gui.md` (Overview bullet, scenario list, app logo /
  build.rs, new polish section with gates), `captures/INDEX.md` (new demo
  screenshot table + icon resource note).
- **Gates**: `cargo test --workspace` 352 passed / 0 failed; `cargo check
  --workspace --all-targets` clean, no warnings; `cargo build --workspace
  --release` success; release exe icon resource present; no leftover
  `m725-gui`/`m725-cli` processes; temp capture folders cleaned up.

## Notes

- No hardware was accessed for this changeset (demo screenshots only).
- The 16px/1.6px UI icon token is unchanged for UI icons; the Overview battery
  status glyph is the documented exception at 22px/2.0px.
