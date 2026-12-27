# M725 Control logo integration ledger

Design: `docs/superpowers/specs/2026-12-27-gui-logo-integration-design.md`
Plan: `docs/superpowers/plans/2026-12-27-gui-logo-integration.md`

Note: repository is not a git repo; checkpoints are appended here. The logo
was approved by the user ("proceed at building release") after the standalone
vector concept in `design/logo/`.
## Task 1 checkpoint (embedded mark + window icon)
- RED: `mark_asset_is_embedded_transparent_tile` failed to compile (missing `MARK_SIZE`, `mark_image`, `mark_icon_data`).
- Asset: rendered the approved SVG tile crop (`viewBox` region 56 56 400 400) through Edge headless with transparent background to `crates/m725-gui/assets/m725-mark.png` (256x256 RGBA, 20,075 B; corner alpha 0, top-centre alpha 255, graphite centre 28/31/36).
- Implemented in `icons.rs`: `MARK_SIZE`, `MARK_PNG` (`include_bytes!`), `mark_image` (OnceLock decode via existing `image` png feature, 256x256 validation), `mark_texture` (cached egui temp texture with linear filtering + linear mipmap mode), `mark_icon_data` (straight RGBA for the native window icon), rewritten `paint_mark(painter, rect)` using the cached texture + `SHADOW_MARK()` at the tile radius (0.24 side), with the old primitive tile/mouse as decode-failure fallback.
- Call sites updated to `paint_mark(painter, rect)`: sidebar title block 48px, About identity card 56px, disconnected badge 56px. `main.rs` passes `icons::mark_icon_data()` to `ViewportBuilder::with_icon`. No new dependency or Cargo change.
- `cargo test -p m725-gui --lib`: 38 passed, 0 failed. `cargo check -p m725-gui --all-targets`: clean, no warnings.
- Captures inspected: refreshed `gui-about.png`, `gui-about-disconnected.png`, `gui-about-narrow.png`; new `gui-disconnected-note.png` (missing + error scenario); temp light-theme frame shows the graphite logo tile cleanly on light surfaces. Logo reads clearly at 48/56px in sidebar, About card and connection-note badge.


## Task 2 checkpoint (evidence, docs, release)
- Captures (all inspected): `gui-about.png`, `gui-about-disconnected.png`, `gui-about-narrow.png` recaptured with the new logo tile in the sidebar (48px) and About identity card (56px); new `gui-disconnected-note.png` (`M725_GUI_DEMO=missing`, `M725_GUI_SCENARIO=error`) shows the same tile at 56px in the connection-note badge. Temporary light-theme capture (`%TEMP%\m725-logo-light.png`, since removed) showed clean contrast for the graphite tile on the light sidebar/card. All runs self-exited.
- Docs updated: `docs/phase6-gui.md` (Look and feel app-logo bullet, About 56px logo tile wording, logo integration evidence bullet), `captures/INDEX.md` (refreshed About rows + new disconnected-note row), `PRODUCT.md` (new logo integration bullet; restored/preserved photo bullet), `design/logo/README.md` (status applied + integration details), plan ticked, this ledger.
- Final gates: `cargo test --workspace` -> 286 passed, 0 failed (26 suites); `cargo check --workspace --all-targets` -> clean; `cargo build --workspace --release` -> finished 20.74 s; `target\release\m725-gui.exe` 8,747,520 B, `m725-cli.exe` 1,150,464 B.
- Cleanup: no Redragon/m725-gui/m725-cli/USBPcap processes; `.impeccable` absent.
