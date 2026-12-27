# M725 Control logo integration plan

**Goal:** apply the approved logo to the app mark and window icon, then rebuild
the release. Design:
`docs/superpowers/specs/2026-12-27-gui-logo-integration-design.md`.

## Task 1: embedded mark + window icon (TDD)

Files: `crates/m725-gui/src/icons.rs`, `crates/m725-gui/src/app.rs`,
`crates/m725-gui/src/main.rs`, `crates/m725-gui/assets/m725-mark.png`.
- [x] Add failing test `mark_asset_is_embedded_transparent_tile` (256x256,
      transparent corners, graphite centre, steel-blue accent, icon data).
- [x] Run `cargo test -p m725-gui --lib mark_asset` and confirm RED.
- [x] Render the approved SVG tile crop to transparent 256x256 PNG; implement
      `MARK_SIZE`, `MARK_PNG`, `mark_image`, `mark_texture`, `mark_icon_data`.
- [x] Replace `paint_mark` body with cached texture + shadow + primitive
      fallback; update the three call sites; add the viewport window icon.
- [x] Lib tests + `cargo check -p m725-gui --all-targets`; ledger checkpoint.

## Task 2: evidence, docs, release

- [x] Build debug GUI; recapture About captures and a disconnected
      connection-note capture; inspect all images.
- [x] `cargo test --workspace`, `cargo check --workspace --all-targets`,
      `cargo build --workspace --release`.
- [x] Update `docs/phase6-gui.md`, `captures/INDEX.md`, `PRODUCT.md`,
      `design/logo/README.md`, tick plan, append ledger; verify no leftover
      processes and `.impeccable` absent.
