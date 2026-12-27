# M725 Control logo

Status: **approved and applied to the `m725-gui` app mark and window icon;**
release rebuilt after integration.

## Files

- `m725-control-mark.svg` — primary hand-built vector mark (transparent
  outside the rounded tile; 512x512 viewBox).
- `m725-control-logo-preview.png` — 1024x1024 white-background preview.
- `m725-control-logo-sizes.png` — size and dark-surface legibility check
  (128 / 64 / 48 / 32 px, plus 64 / 32 px on a dark panel).

## Direction

A deep graphite rounded-square app tile with a satin top highlight and thin
brushed-silver rim. Inside, a single brushed-silver outline reads as both a
top-down mouse and an `M`: two arched button shoulders dip to the centre scroll
wheel, and the outline closes into a rounded mouse body. The wheel is the only
accent — a restrained steel-blue ring and dot drawn from the app palette
(`#91BED3` / `#2F6178`) with a soft highlight (`#D6EDF7`).

Original artwork: no Redragon branding or dragon imagery, no neon/red gamer
styling. The mark stays legible at 32 px on both light and dark surfaces.

### Applied integration

The approved tile is already wired into `m725-gui`:

- `design/logo/m725-control-mark.svg` is the source vector.
- `crates/m725-gui/assets/m725-mark.png` (256x256 transparent tile crop) is
  embedded and painted by `icons::paint_mark` for the 48px sidebar title, the
  56px About identity card and the 56px disconnected connection-note badge.
- The same PNG feeds the native window icon via `icons::mark_icon_data()` and
  `ViewportBuilder::with_icon`.
- Evidence captures: `gui-about.png`, `gui-about-disconnected.png`,
  `gui-about-narrow.png`, `gui-disconnected-note.png`.
