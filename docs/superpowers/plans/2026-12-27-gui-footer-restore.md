# GUI page footer - Restore defaults placement implementation plan

**Goal:** move the per-page `Restore defaults` button from the title row to
the bottom footer of every editing page. Design:
`docs/superpowers/specs/2026-12-27-gui-footer-restore-design.md`.

## Task 1: helper + footer (TDD)

Files: `crates/m725-gui/src/app.rs`.
- [x] Add a failing test asserting `Page::ALL.map(has_page_defaults)` is
      `[false, true, true, true, true, false]` (Overview/About excluded).
- [x] Run `cargo test -p m725-gui --lib page_defaults_only` and confirm RED.
- [x] Implement `has_page_defaults`, `page_footer` (footer strip with hairline,
      ghost `Restore defaults`, right muted caption, then `sheet_colophon`),
      remove the reset button from the `central()` header actions, call
      `page_footer` after `page_body` for non-static pages, and handle the
      returned click after the scroll area.
- [x] Run lib tests + `cargo check -p m725-gui --all-targets`; ledger checkpoint.

## Task 2: evidence, docs, release

- [x] Build debug GUI; capture demo page with tall viewport to show the footer
      above the colophon and a normal-viewport header capture showing no reset
      button in the title row; inspect captures.
- [x] `cargo test --workspace`, `cargo check --workspace --all-targets`,
      `cargo build --workspace --release`.
- [x] Update `docs/phase6-gui.md`, `captures/INDEX.md`, `PRODUCT.md`, tick plan,
      append ledger; verify no leftover processes and `.impeccable` absent.
