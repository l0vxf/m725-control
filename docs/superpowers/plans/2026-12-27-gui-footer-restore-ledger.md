# GUI page footer - Restore defaults placement ledger

Design: `docs/superpowers/specs/2026-12-27-gui-footer-restore-design.md`
Plan: `docs/superpowers/plans/2026-12-27-gui-footer-restore.md`

Note: repository is not a git repo; checkpoints are appended here. The header
keeps `Read from mouse`; only the page-scoped reset moves to the footer.
Overview (read-only) and About (static) remain action-free.
## Task 1 checkpoint (footer helper + placement)
- RED: `page_defaults_only_apply_to_editing_pages` failed to compile (missing `has_page_defaults`).
- Implemented `has_page_defaults(Page)` true for Presets/Performance/Buttons/Backups, false for Overview/About; `page_footer(ui, page, can_restore) -> bool` draws (on editing pages) SPACE_6 + hairline + SPACE_4 + row with ghost `Restore defaults` (same `Icon::Restore`, `page_defaults_hover` tooltip, `can_restore`) left and `Stages page defaults · nothing is written until Apply` right, then calls `sheet_colophon`; `central()` header now only renders `Read from mouse`, and scroll column calls `page_footer` after `page_body`; click handled after the scroll area via `restore_page_defaults`.
- `cargo test -p m725-gui --lib`: 36 passed, 0 failed. `cargo check -p m725-gui --all-targets`: clean, no warnings.
- Capture `gui-page-footer-backups.png` (demo Backups with empty temp data folder, 1120x780): header shows only `Read from mouse`; bottom footer shows hairline, enabled ghost `Restore defaults` and staged-only caption above the bottom action bar; colophon is below the fold in the scroll area. Taller viewport attempts were clamped by the window manager to 1120x780, so the shortest (empty Backups) page was used for the footer capture; temp `gui-page-footer-performance.png` removed.

## Task 2 checkpoint (evidence, docs, release)
- Captures: `captures/live-receiver-verification/gui-page-footer-backups.png` (demo Backups, empty temp data dir, 1120x780) inspected: header has only `Read from mouse`; footer strip shows hairline + ghost `Restore defaults` + right caption; colophon continues below fold in the scroll area. Earlier 960x1600/2600 tall viewport attempts were clamped by the window manager to 1120x780; temporary `gui-page-footer-performance.png` removed. Normal 1120x780 pages unaffected; About capture unchanged.
- Docs updated: `docs/phase6-gui.md` (Restore defaults buttons paragraph + evidence bullet), `captures/INDEX.md` (footer capture row), `PRODUCT.md` (page action placement + footer bullet), plan ticked, this ledger.
- Final gates: `cargo test --workspace` → 284 passed, 0 failed (26 suites); `cargo check --workspace --all-targets` → clean; `cargo build --workspace --release` → finished 19.25 s; `target\release\m725-gui.exe` 8,557,568 B, `m725-cli.exe` 1,150,464 B.
- Cleanup: no Redragon/m725-gui/m725-cli/USBPcap processes; `.impeccable` absent.
