# About developer photo ledger

Design: `docs/superpowers/specs/2026-12-27-gui-about-developer-photo-design.md`
Plan: `docs/superpowers/plans/2026-12-27-gui-about-developer-photo.md`

Note: repository is not a git repo; checkpoints are appended here. The photo
replaces only the medallion monogram; developer credit stays `mayzen` only.
## Task 1 checkpoint (embedded portrait + medallion paint)
- RED: `mayzen_portrait_asset_is_embedded_circular_png` failed to compile (missing `MAYZEN_PORTRAIT_SIZE`, `mayzen_portrait_image`).
- Asset: `crates/m725-gui/assets/mayzen-portrait.png` (320x320 RGBA PNG, ~178 KB) generated from the user-supplied 2334x2334 photo using the entire frame scaled down with no crop or zoom, masked to an anti-aliased circle with transparent corners (2x supersampled).
- Implemented in `app.rs`: `MAYZEN_PORTRAIT_SIZE`, `MAYZEN_PORTRAIT_PNG` (`include_bytes!`), `mayzen_portrait_image` (OnceLock decode via existing `image` png feature, validates 320x320), `mayzen_portrait_texture` (texture uploaded once per context and cached in egui temp data), `ABOUT_DEV_PORTRAIT = 76.0`. The 88px brushed-silver medallion now paints the circular portrait at 76px with a 1px `METAL_INK` inner border; the `M` monogram is kept only as a decode-failure fallback. Orbit arc, halo, hover, reduced motion unchanged (fallback monogram still covered by existing test).
- `cargo test -p m725-gui --lib`: 37 passed, 0 failed. `cargo check -p m725-gui --all-targets`: clean, no warnings.
- Visual checks (inspected): recaptured `gui-about.png`, `gui-about-disconnected.png`, `gui-about-narrow.png`; temp light and reduced-motion frames show the full-frame circular portrait in the silver ring cleanly in both themes.


## Task 2 checkpoint (evidence, docs, release)
- Captures (all inspected): `gui-about.png`, `gui-about-disconnected.png`, `gui-about-narrow.png` recaptured with the full-frame circular portrait in the silver medallion at default, disconnected and 960x640 sizes. Temporary light and reduced-motion frames (`%TEMP%\m725-portrait-light.png`, `%TEMP%\m725-portrait-reduced.png`) show clear portrait contrast in both themes and a stable static frame; about/missing/narrow/light/reduced runs all self-exited.
- Docs updated: `docs/phase6-gui.md` (About medallion portrait + evidence bullet), `captures/INDEX.md` (`gui-about.png` row), `PRODUCT.md` (alive bullet + photo spec/plan bullet), plan ticked, this ledger.
- Final gates: `cargo test --workspace` -> 285 passed, 0 failed (26 suites); `cargo check --workspace --all-targets` -> clean; `cargo build --workspace --release` -> finished 18.86 s; `target\release\m725-gui.exe` 8,740,352 B, `m725-cli.exe` 1,150,464 B.
- Cleanup: no Redragon/m725-gui/m725-cli/USBPcap processes; `.impeccable` absent.
