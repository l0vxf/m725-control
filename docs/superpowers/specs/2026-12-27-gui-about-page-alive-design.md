# GUI About page - alive iteration (developer spotlight) design

**Date:** 2026-12-27
**Scope:** `crates/m725-gui` only. No new dependencies, palette tokens, icons or
type sizes. Follow-up to `2026-12-27-gui-about-page-design.md`.

## Research findings

- The shipped About page (`captures/live-receiver-verification/gui-about.png`)
  puts everything in one card at the top of the column; the developer credit is
  a single 12 px line beside `DEVELOPER`, and roughly the lower half of the page
  is empty.
- The Overview page already establishes the richer card language: custom
  `Painter` cards (`paint_overview_surface`), `paint_vertical_gradient`,
  `SHADOW_CARD`/`SHADOW_MARK`, and hover settles through
  `motion::progress(..., MOTION_FAST)` (150 ms ease-out).
- `icons::paint_mark` draws the 48-56 px brand mark; `theme` exposes a
  brushed-silver ramp (`METAL_TOP`/`METAL_BOTTOM`/`METAL_BORDER`/`METAL_INK`)
  used for primary actions and the Overview mouse wheel. `TYPE_TITLE` is 24 px,
  the largest allowed type size.
- `motion.rs` is currently 150-200 ms ease-out only and explicitly has no loops.
- Web lookup was unavailable in this environment, so the research is code and
  capture based.

## Design

The About body becomes a balanced two-card row that fills the column at the
960x640 minimum and the 1120x780 default:

- **Left: app identity card** (~66% width, standard card fill, 12 px radius,
  24 px padding). A 56 px brand mark with a soft radial silver glow, `M725
  Control` at 24 px, `Redragon M725-LIT` at 14 px and a `v0.1.0` chip at the
  right; below, the description paragraph (14 px), a hairline, and the
  independence note (12 px). The card grows to fit wrapped text.
- **Right: developer spotlight card** (~34% width, clamped 232-300 px; same
  height as the app card; 16 px radius = `RADIUS_LG` "hero card"). Contents are
  centered: an 88 px circular brushed-silver medallion built from
  `METAL_TOP`/`METAL_BOTTOM` with the monogram `M` (`display(TYPE_TITLE)`,
  `METAL_INK`); below it the `DEVELOPER` eyebrow (with the 4x12 silver tick),
  the name `mayzen` at 24 px and `Developer of M725 Control` at 14 px. Still
  only one developer — no `maagli`.

### Motion (animate + emil-design-eng gates)

- About is an occasional page: standard entrance + restrained delight is
  allowed. Purpose: **feedback** on hover, **delight** for the slow developer
  halo/orbit, plus the existing page-entry transition.
- Existing page fade/settle is unchanged.
- Developer card: soft radial silver halo behind the medallion breathes slowly
  (6 s period, ±10% radius, low alpha) and a thin 80° orbit arc rotates around
  the medallion (about 26 s per turn). Hover brightens the border/halo over
  `MOTION_FAST` and pulls the halo a few pixels toward the pointer, then eases
  back. App card hover only brightens its border/mark halo.
- Only the About page schedules the ambient repaint (40 ms). Nothing else
  loops. `M725_GUI_REDUCED_MOTION=1` (or `true`/`on`/`yes`) freezes ambient
  motion and makes `motion::enter`/`progress` land immediately, so the static
  resting frame is drawn. The ambient phase stays legible at any frame.

## Layout + helpers

- `about_layout(width) -> (app_width, dev_width)`: dev = `(width * 0.34)`
  clamped to `232..=300`, gap `SPACE_4`; app takes the remainder. At 656 px
  (960 window content width): 408 + 232; at 820 px: 525.2 + 278.8.
- `about_app_card_height(painter, app_width)` measures the wrapped description
  and note so the developer card matches the app card height.
- `developer_monogram(name)` returns the first alphanumeric character
  uppercased (`mayzen` -> `M`).
- `about_developer_role` is the constant `Developer of M725 Control`.
- `motion::breathe(time, period_secs)` is a pure 0..=1 cosine wave (0 at the
  phase boundary, 1 at half period); `motion::ambient_time(ctx)` returns `None`
  under reduced motion/animation_time 0, otherwise schedules the 40 ms repaint
  and returns egui's clock.
- Custom paint reuses existing tokens only: `CARD`/`SURFACE` gradient,
  `BORDER`/`ACCENT` borders and glows, `METAL_*` medallion, `TEXT*`,
  `SHADOW_CARD`/`SHADOW_MARK`, `HIGHLIGHT`. A local radial-glow helper builds a
  triangle-fan mesh with a token colour fading to transparent.
- Each card sets a descriptive `WidgetInfo` label for accessibility. No header
  actions and no colophon remain on About; it still renders disconnected.

## Verification

- TDD: pure tests for `breathe`/reduced-value parsing, `about_layout`,
  `developer_monogram`, developer role and existing About metadata; RED then
  GREEN.
- `cargo test --workspace`, `cargo check --workspace --all-targets`.
- Demo captures (`M725_GUI_SCENARIO=about`): refresh `gui-about.png` and
  `gui-about-disconnected.png`, add `gui-about-narrow.png` at 960x640, inspect
  dark + light; hover is exercised interactively if possible, otherwise
  verified by the shared `motion::progress` path.
- Update `docs/phase6-gui.md`, `captures/INDEX.md`, `PRODUCT.md`, plan/ledger;
  rebuild release binaries; no leftover processes, `.impeccable` absent.
