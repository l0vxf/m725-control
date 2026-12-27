# GUI page footer - Restore defaults placement design

**Date:** 2026-12-27
**Scope:** `crates/m725-gui` only. No behaviour, palette, spacing/type token or
dependency change.

## Intent

The per-page `Restore defaults` button currently sits inline in the title row
immediately left of `Read from mouse`. Move it to the bottom of each page so
the header only carries the device read action and the reset action sits at
the end of the content it resets.

## Placement

- Applies to the four editing pages that own defaults: **DPI presets**,
  **Performance**, **Buttons**, **Backups**. Overview is read-only and About is
  static, so both remain action-free (their reset path is a no-op).
- Inside the page scroll area, after the page content and before the colophon:
  ```
  ──────────────────────────────────────────────────────────
  [↺ Restore defaults]   Stages page defaults · nothing is written until Apply
  ──────────────────────────────────────────────────────────
  M725 Control · Redragon M725-LIT                      v0.1.0
  ```
  The button keeps the existing 40px ghost style, 16px `Icon::Restore`, and
  the per-page hover tooltip. It is disabled while busy or with no snapshot,
  exactly as before. Clicking it stages pending changes using the existing
  `restore_page_defaults` logic; it never writes to the mouse.
- `Read from mouse` remains in the title row (unchanged).
- Overview keeps its colophon only; About keeps neither button nor colophon.

## Plumbing

- `has_page_defaults(page)` is true for Presets, Performance, Buttons and
  Backups; false for Overview and About. Unit-tested across `Page::ALL`.
- `page_footer(ui, page, can_restore) -> bool` draws the footer strip (when
  `has_page_defaults`) and the existing `sheet_colophon`; returns whether the
  restore button was clicked.
- `central()` no longer draws the page reset button in the header; it calls
  `page_footer` in the scroll column and handles the returned click after the
  scroll area.

## Verification

- TDD: add the `has_page_defaults` test first (RED), then implement.
- `cargo test --workspace`, `cargo check --workspace --all-targets`.
- Demo capture evidence: refreshed header capture (no `Restore defaults` in
  the title row, footer strip visible when the page is tall enough) plus a
  tall-viewport capture showing the footer above the colophon; inspect both.
- Update `docs/phase6-gui.md`, `captures/INDEX.md`, `PRODUCT.md`, plan/ledger;
  rebuild release binaries; no leftover processes; `.impeccable` absent.
