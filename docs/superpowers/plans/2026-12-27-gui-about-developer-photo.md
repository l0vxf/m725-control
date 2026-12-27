# About developer photo implementation plan

**Goal:** replace the `M` monogram in mayzen's About spotlight medallion with
the supplied photo. Design:
`docs/superpowers/specs/2026-12-27-gui-about-developer-photo-design.md`.

## Task 1: embedded circular portrait + medallion paint (TDD)

Files: `crates/m725-gui/src/app.rs`, `crates/m725-gui/assets/mayzen-portrait.png`.
- [x] Add failing test `mayzen_portrait_asset_is_embedded_circular_png`
      (decode, 320x320, transparent corners, opaque centre).
- [x] Run `cargo test -p m725-gui --lib mayzen_portrait` and confirm RED.
- [x] Generate the circular 320 px PNG from the user's source photo; add
      `MAYZEN_PORTRAIT_SIZE`, `MAYZEN_PORTRAIT_PNG`, `mayzen_portrait_image`,
      `mayzen_portrait_texture`.
- [x] Paint the texture inside the existing 88 px silver medallion at 76 px,
      add inner border, keep monogram fallback.
- [x] Run lib tests + `cargo check -p m725-gui --all-targets`; ledger checkpoint.

## Task 2: evidence, docs, release

- [x] Build debug GUI; recapture `gui-about.png`, `gui-about-disconnected.png`,
      `gui-about-narrow.png`; inspect plus light and reduced-motion temp frames.
- [x] `cargo test --workspace`, `cargo check --workspace --all-targets`,
      `cargo build --workspace --release`.
- [x] Update `docs/phase6-gui.md`, `captures/INDEX.md`, `PRODUCT.md`, tick plan,
      append ledger; verify no leftover processes and `.impeccable` absent.
