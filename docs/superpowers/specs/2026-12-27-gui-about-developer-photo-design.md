# About developer spotlight - mayzen photo design

**Date:** 2026-12-27
**Scope:** `crates/m725-gui` only. No dependency or Cargo change.

## Intent

Use the photo supplied by mayzen as the developer spotlight portrait in the
About page's right-hand card, replacing the `M` monogram inside the brushed
silver medallion. The name `mayzen`, role line, halo, orbit arc and hover
behaviour stay unchanged. No `maagli` credit is introduced.

## Asset

- Source: `NC_IMG_20261210_104737~2.jpg` (2334x2334, provided by the user).
- Uses the entire original square frame with no crop or zoom, scaled down to
  320x320 with high-quality bicubic filtering and masked to an anti-aliased
  circle with a transparent surround, saved as
  `crates/m725-gui/assets/mayzen-portrait.png`.
- Embedded at compile time with `include_bytes!` so the release binary stays
  self-contained. Decoded once via the existing `image` crate (`png` feature
  only) and uploaded as an egui texture cached in the context temp data.

## Painting

- Medallion remains 88 px with the existing soft shadow, brushed-silver
  vertical gradient, `METAL_BORDER` outline and top highlight arc.
- The circular portrait is painted at 76 px centered in the ring (6 px silver
  rim), followed by a 1 px `METAL_INK` inner border so the photo separates
  cleanly from the metal.
- If the texture ever fails to load, the existing `M` monogram is painted as
  a fallback, so `developer_monogram` remains covered by tests.

## Verification

- TDD: test first that the embedded asset decodes to a 320x320 RGBA image with
  transparent corners and an opaque centre (RED, then implement).
- Lib tests + `cargo check -p m725-gui --all-targets`.
- Recapture `gui-about.png`, `gui-about-disconnected.png`,
  `gui-about-narrow.png`; inspect dark, disconnected, narrow, light and
  reduced-motion frames.
- Workspace tests, all-target check, release rebuild; update
  `docs/phase6-gui.md`, `captures/INDEX.md`, `PRODUCT.md`, plan and ledger.
