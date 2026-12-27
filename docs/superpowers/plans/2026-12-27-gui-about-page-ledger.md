# GUI About page - implementation ledger

Design: `docs/superpowers/specs/2026-12-27-gui-about-page-design.md`
Plan: `docs/superpowers/plans/2026-12-27-gui-about-page.md`

Note: repository is not a git repo, so no worktree/commits; task checkpoints
are recorded here after test runs. User tweak at approval: developer credit is
`mayzen` only (do not add maagli).

## Task 1 checkpoint (page model, version and scenario plumbing)
- TDD RED: new `about_page_is_a_static_sixth_destination` plus updated scenario/pending/restore/hover tests failed to compile (missing `APP_VERSION`, `ABOUT_*` constants, `Page::About`, `is_static_page`).
- Implemented: `APP_VERSION = "v" + CARGO_PKG_VERSION`, `ABOUT_DESCRIPTION`, `ABOUT_INDEPENDENCE`, `ABOUT_DEVELOPER = "mayzen"`; `Page::About` sixth entry (`Icon::Info`, title/nav `About`, subtitle `Version and credits.`); `is_static_page`; `pending_counts` 6 entries with trailing 0 for About; `restore_page_defaults(About) => Ok(())`; `page_defaults_hover(About)` neutral line; `Scenario::About` (`"about"`) with immediate readiness and `apply_scenario` arm; both hardcoded `v0.1` footers now use `APP_VERSION` (`v0.1.0`).
- Temporary `Page::About => {}` arm in `page_body` until Task 2.
- `cargo test -p m725-gui --lib`: 32 passed, 0 failed. `cargo check -p m725-gui --all-targets`: clean except expected unused `is_static_page` warning until Task 2 wires it.

## Task 2 checkpoint (About page UI and static-page shell behavior)
- Implemented `page_about`: standard `widgets::card_frame(CARD(), BORDER())` card with 48px `paint_mark` tile (`SURFACE()`/`BORDER()`/`TEXT()`/`ACCENT()`), `M725 Control` 24px display name, `Redragon M725-LIT` caption, right-aligned `APP_VERSION` in muted mono; wrapped `ABOUT_DESCRIPTION`; hairline; wrapped `ABOUT_INDEPENDENCE`; `DEVELOPER` + `ABOUT_DEVELOPER` (`mayzen`).
- Shell: `is_static_page` hides header actions (`Read from mouse`, `Restore defaults`), bypasses the `snapshot.is_none()` spinner/disconnected gate (so About renders while loading or disconnected), skips the load-error callout and omits the page colophon on About.
- `cargo test -p m725-gui --lib`: 32 passed, 0 failed. `cargo check -p m725-gui --all-targets`: clean, no warnings.


## Task 3 checkpoint (verification, evidence and docs)
- Workspace gates after code: `cargo test --workspace` → 280 passed, 0 failed (26 suites); `cargo check --workspace --all-targets` → clean, no warnings.
- Demo captures (inspect both): `captures/live-receiver-verification/gui-about.png` (`M725_GUI_DEMO=1`, `M725_GUI_SCENARIO=about`, temp data dir) shows About active in the sidebar, header `About` / `Version and credits.` with no device actions, card with mark, `M725 Control`, `Redragon M725-LIT`, `v0.1.0`, one-paragraph description, hairline, independence note and `DEVELOPER mayzen`; sidebar footer `v0.1.0`. `gui-about-disconnected.png` (`M725_GUI_DEMO=missing`) shows the same page while disconnected (`No mouse found`, `No mouse connected`) with no connection-error panel.
- Light theme checked with a temporary capture to `%TEMP%` (not committed): card, text, mark and version contrast read cleanly.
- Docs updated: `docs/phase6-gui.md` (six sidebar items, About page paragraph, evidence bullet, v0.1.0 version note), `captures/INDEX.md` (two About rows), `PRODUCT.md` (About design/plan bullet, 280 tests), plan checkboxes ticked, this ledger.
- Cleanup: demo processes exited on their own; no Redragon/m725-gui/m725-cli/USBPcap processes running; `.impeccable` absent.
