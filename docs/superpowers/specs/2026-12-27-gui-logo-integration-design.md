# M725 Control logo integration design

**Date:** 2026-12-27
**Scope:** `crates/m725-gui` product code and `design/logo` status docs only. No
new crates, dependencies or Cargo changes.

## Intent

Apply the approved vector mark (`design/logo/m725-control-mark.svg`) as the app
logo everywhere the old primitive mouse tile is painted, and as the native
window icon. Keep the portrait About page and all other UI unchanged.

## Integration

- Render the tile area of the approved SVG (viewBox region `56 56 400 400`) to a
  transparent 256x256 PNG, `crates/m725-gui/assets/m725-mark.png`, so the mark
  has no baked white margin and keeps transparent rounded corners.
- Embed the PNG with `include_bytes!`; decode once with the existing `image`
  crate (`png` feature only); cache the egui texture in context temp data with
  linear filtering and mipmaps.
- Replace `icons::paint_mark(...)`'s primitive tile/mouse painting with the
  texture, keeping the existing `SHADOW_MARK()` drop shadow and square fit.
  Call sites become `icons::paint_mark(painter, rect)`:
  - sidebar title block (48 px),
  - About identity card (56 px),
  - disconnected connection-note badge (56 px).
  If the asset ever fails to decode, the old primitive tile/mouse fallback
  still paints using the current theme tokens.
- Add `icons::mark_icon_data()` returning `egui::IconData` from the same PNG
  (straight RGBA, 256x256) and pass it to the main viewport via
  `ViewportBuilder::with_icon` when present.

## Verification

- TDD: add a failing test that the embedded mark decodes to a 256x256 image
  with transparent corners, an opaque graphite centre and visible steel-blue
  accent pixels (RED first).
- Lib tests + `cargo check -p m725-gui --all-targets`.
- Recapture About captures (default, disconnected, narrow) and a disconnected
  connection-note capture showing the logo badge; inspect light and reduced
  frames if needed.
- Workspace tests, all-target check, release build; update `docs/phase6-gui.md`,
  `captures/INDEX.md`, `PRODUCT.md`, `design/logo/README.md`, plan and ledger.
