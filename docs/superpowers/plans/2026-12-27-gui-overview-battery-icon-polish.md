# Overview macro labels, larger battery chip, embedded app icon (2026-12-27)

Requested follow-up:
1. Fix the macro names shown on the Overview page (they read `0x700001
   (unknown)` instead of the local library macro name/release).
2. Make the Overview battery chip bigger and more visible.
3. Add an app icon (the exe had no embedded icon resource; only the runtime
   window icon existed).

Constraints: no new crates/dependencies; UI tokens unchanged apart from the
explicitly requested larger battery status glyph; developer credit stays
`mayzen`; automated tests never touch hardware; captures use demo mode and a
temp `M725_GUI_DATA_DIR`.

## Changes

- `crates/m725-gui/src/app.rs`
  - `overview_data(draft, library, backups, profiles)` resolves callout actions
    with `code_display_with_library`, so macro refs show `Macro <name> ·
    <release>` or `Macro #<n> <release> (not in library)`. `page_overview`
    passes `&self.macros`.
  - Battery chip: 32px high, 22px battery/bolt glyph at 2.0px stroke, strong
    14px label, `SURFACE()` + `BORDER_STRONG()` chip, and `battery_charge_color`
    fill/bolt accent (error ≤15%, warning ≤30%, success otherwise). Width
    budget and fallback thresholds updated for the larger geometry.
  - New demo scenario `overview-macro` (seeds demo macros, assigns records 3
    and 4 to `macro_1` Release Stop and `macro_2` 3 times, shows Overview).
  - Tests: overview macro resolution + missing-library labels; charge colour
    thresholds; updated chip fallback thresholds.
- `crates/m725-gui/src/icons.rs`: `paint_battery` takes size, stroke and fill
  colour; test that the 22px/2.0px fill stays clear of the outline.
- `crates/m725-gui/assets/m725.ico` (16/24/32/48/64/128/256 px entries from
  `m725-mark.png`) + `assets/m725-icon.res` (compiled with Windows SDK
  `rc.exe`) + std-only `crates/m725-gui/build.rs` linking the `.res` into
  Windows MSVC binaries via `cargo:rustc-link-arg-bins`.
- Docs: `PRODUCT.md`, `docs/phase6-gui.md`, `captures/INDEX.md`.

## Verification

- Demo captures (no hardware): `gui-overview-macro.png`,
  `gui-overview-macro-dark.png`, `gui-overview-macro-narrow.png` (960x640),
  `gui-overview-battery-light.png`, `gui-overview-battery-dark.png`.
- Icon: `RT_GROUP_ICON` ID 1 present in `target/release/m725-gui.exe`;
  extracted icon renders the mark.
- Gates: `cargo test --workspace` 352 passed / 0 failed; `cargo check
  --workspace --all-targets` clean; `cargo build --workspace --release`
  success; no leftover `m725-gui`/`m725-cli` processes.
