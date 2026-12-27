# GUI About page - alive iteration ledger

Design: `docs/superpowers/specs/2026-12-27-gui-about-page-alive-design.md`
Plan: `docs/superpowers/plans/2026-12-27-gui-about-page-alive.md`

Constraints: no git repo, so checkpoints are appended here. Developer remains
`mayzen` only (no `maagli`).

## Research checkpoint

- Inspected current About capture: single top card, 12 px developer line, lower
  page empty. Inspected Overview hero/painters, `motion.rs`, theme tokens, mark
  and widget helpers. Web search/fetch unavailable in this environment.
- Chosen direction: two-card row at full column width; app identity left,
  developer spotlight right (clamped 232-300 px, equal height); 88 px silver
  medallion, 24 px name, 6 s halo breath + slow orbit arc, 150 ms hover glow,
  reduced-motion env freeze; only About schedules ambient repaints.
## Task 1 checkpoint (motion helpers)
- RED: `breathe` and `reduced_value` tests failed to compile.
- Implemented in `motion.rs`: `breathe(time, period_secs)` cosine 0..1 wave, cached `M725_GUI_REDUCED_MOTION` opt-out (`1/true/yes/on`), `ambient_time(ctx)` (None when reduced or animation_time <= 0; otherwise 40 ms repaint + clock), and immediate `enter`/`progress` under reduced motion.
- `cargo test -p m725-gui --lib motion`: 5 passed, 0 failed.

## Task 2 checkpoint (two-card About layout + live developer spotlight)
- RED: helper test failed to compile (missing `ABOUT_DEVELOPER_ROLE`, `developer_monogram`, `about_layout`).
- Implemented: `ABOUT_DEVELOPER_ROLE = "Developer of M725 Control"`; `about_layout` (dev = width*0.34 clamped 232..300, 16 px gutter); `developer_monogram`; radial-glow mesh helper (`paint_radial_glow`); arc helper; measured app card height; `about_app_card` (56 px mark + radial halo, version chip, wrapped description, hairline, independence note, hover border/glow); `about_developer_card` (equal height, 16 radius, gradient, clipped breathing radial halo over 6 s, rotating 80° orbit arc, 88 px brushed-silver medallion with monogram, centered tick + DEVELOPER, `mayzen` 24 px, role 14 px, hover border/halo/pointer pull); `page_about` renders both side by side. Only About calls `ambient_time`, so only About schedules the ambient loop.
- `cargo test -p m725-gui --lib`: 35 passed, 0 failed. `cargo check -p m725-gui --all-targets`: clean, no warnings.


## Task 3 checkpoint (visual iteration, evidence, docs, release)
- Captures (all inspected): default `gui-about.png` and `gui-about-disconnected.png` refreshed; new `gui-about-narrow.png` at 960x640. Two-card row fits at minimum: left 408 px identity card (56 px mark + halo, version chip, wrapped description 4 lines, independence note 2 lines) next to 232 px developer card (88 px silver medallion, orbit arc, `mayzen` 24 px, role line). Default width: 525 + 16 + 279. Both cards equal height; no overlap/clipping; About renders disconnected with no error panel and no page actions.
- Temporary checks (not committed): dark light-theme capture `%TEMP%\m725-about-alive-light.png` (tokens and gradients read cleanly; silver medallion contrast good), reduced-motion capture `%TEMP%\m725-about-alive-reduced.png` (`M725_GUI_REDUCED_MOTION=1`; static orbit/halo and settled cards, process exited normally).
- Docs: `docs/phase6-gui.md` (About two-card layout + ambient motion + reduced hook, scenario list includes `about`, evidence bullet), `captures/INDEX.md` (refreshed 2 rows + narrow row), `PRODUCT.md` (kept original About bullet and added alive-iteration bullet), earlier About spec marked with follow-up, plan checkboxes ticked, this ledger.
- Final gates: `cargo test --workspace` → 283 passed, 0 failed (26 suites); `cargo check --workspace --all-targets` → clean; `cargo build --workspace --release` → finished 14.66 s; `target\release\m725-gui.exe` 8,555,520 B, `m725-cli.exe` 1,150,464 B.
- Cleanup: no Redragon/m725-gui/m725-cli/USBPcap processes; `.impeccable` absent.
