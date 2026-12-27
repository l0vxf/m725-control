# GUI About page - implementation plan

**Goal:** a minimal, always-available About page (sixth sidebar item) showing
the app mark, name, Cargo-derived version, a one-paragraph description, the
independence note and developer `mayzen`, with version labels unified from
`Cargo.toml`.

**Context:** workspace is not a git repo, so each task closes with a ledger
checkpoint instead of a commit. Product changes stay in `crates/m725-gui`;
no new crates, dependencies or Cargo changes. Reuse existing tokens, icons
(`Icon::Info`, `paint_mark`) and `widgets::card_frame`.

**Design:** `docs/superpowers/specs/2026-12-27-gui-about-page-design.md`.

## Task 1: page model, version and scenario plumbing (TDD)

Files: `crates/m725-gui/src/app.rs`.

- [x] **Step 1: failing tests**
  - Add `pub const APP_VERSION: &str = concat!("v", env!("CARGO_PKG_VERSION"));`
    expectation in a new test `about_page_is_a_static_sixth_destination`:
    assert `Page::ALL == [Overview, Presets, Performance, Buttons, Backups, About]`,
    `Page::About` nav label/title `About`, subtitle `Version and credits.`, icon
    `Icon::Info`, `APP_VERSION == concat!("v", env!("CARGO_PKG_VERSION"))`,
    `ABOUT_DEVELOPER == "mayzen"`, `ABOUT_DESCRIPTION` mentions USB cable,
    2.4 GHz receiver and Apply, `ABOUT_INDEPENDENCE` says independent/unofficial
    and Redragon, `is_static_page` true only for About.
  - Assert `Scenario::parse("about") == Some(Scenario::About)` in the scenario
    parse test.
  - Update `pending_counts` tests to 6-element arrays with a trailing `0` for
    About; add About to the no-op check in
    `restore_page_defaults_scopes_pages_and_backups_reset_the_whole_mouse`.
  - Update `page_defaults_hover_explains_pending_behaviour_for_every_editing_page`
    to skip About and assert `page_defaults_hover(Page::About)` mentions About.
- [x] **Step 2: run `cargo test -p m725-gui --lib` and confirm RED**
  (missing `About`, constants, `is_static_page`).
- [x] **Step 3: implement**
  - constants `APP_VERSION`, `ABOUT_DESCRIPTION`, `ABOUT_INDEPENDENCE`,
    `ABOUT_DEVELOPER = "mayzen"`;
  - `Page::About` + metadata + `[Page; 6]`;
  - `is_static_page(page)`; `pending_counts` -> `[usize; 6]` with trailing 0;
  - `restore_page_defaults(Page::About) => Ok(())`, `page_defaults_hover`
    arm;
  - `Scenario::About` + `"about"` parse + immediate readiness (`true`) +
    `apply_scenario` arm setting `self.page = Page::About`;
  - replace both hardcoded `"v0.1"` labels (sidebar bottom line and
    `sheet_colophon`) with `APP_VERSION`.
- [x] **Step 4: run `cargo test -p m725-gui --lib` (GREEN) and
  `cargo check -p m725-gui --all-targets`; append ledger checkpoint.**

## Task 2: About page UI and static-page shell behavior

Files: `crates/m725-gui/src/app.rs`.

- [x] **Step 1: implement `page_about` and shell changes**
  - `page_about(&mut self, ui)`: `widgets::card_frame(CARD(), BORDER())` card:
    - top row: 48px `paint_mark` tile (`SURFACE()` fill, `BORDER()` stroke,
      `TEXT()` ink, `ACCENT()` accent), name `M725 Control` in
      `display(TYPE_TITLE)`, `Redragon M725-LIT` caption under it, right-aligned
      `APP_VERSION` in `mono(TYPE_CAPTION)` `TEXT_MUTED()`;
    - `SPACE_4`, wrapped `ABOUT_DESCRIPTION` in `body(TYPE_BODY)`
      `TEXT_SECONDARY()`;
    - `SPACE_4`, `widgets::hairline(ui)`, `SPACE_4`;
    - wrapped `ABOUT_INDEPENDENCE` and the `DEVELOPER` / `ABOUT_DEVELOPER` row
      in `TYPE_CAPTION` tokens.
  - `page_body`: skip the global load-error callout for static pages; match
    `Page::About => self.page_about(ui)`.
  - `central()`: when `is_static_page(page)`, omit the right-side header
    actions (`Read from mouse`, `Restore defaults`); bypass the
    `snapshot.is_none()` busy/disconnected gate; skip `sheet_colophon` (keep
    bottom spacing).
- [x] **Step 2: run `cargo test -p m725-gui --lib` and
  `cargo check -p m725-gui --all-targets`; append ledger checkpoint.**

## Task 3: verification, evidence and docs

- [x] `cargo test --workspace` and `cargo check --workspace --all-targets`
  (expect 0 failures, clean check).
- [x] Build `m725-gui` and capture demo screenshots:
  - `M725_GUI_DEMO=1 M725_GUI_SCENARIO=about M725_GUI_SCREENSHOT=...gui-about.png`
    with `M725_GUI_DATA_DIR=$env:TEMP\m725-about-demo`;
  - `M725_GUI_DEMO=missing M725_GUI_SCENARIO=about M725_GUI_SCREENSHOT=...gui-about-disconnected.png`
    with `M725_GUI_DATA_DIR=$env:TEMP\m725-about-demo-missing`.
  - Inspect both images (sidebar has About active, no page actions, developer
    `mayzen`, version `v0.1.0`; disconnected capture still renders About).
- [x] Optionally re-capture one page colophon? Not required; existing captures
  stay historical.
- [x] Update `docs/phase6-gui.md` (sixth sidebar item, About page paragraph,
  version derived from Cargo), `captures/INDEX.md` rows, `PRODUCT.md`, tick
  this plan's checkboxes and append the final ledger checkpoint.
- [x] Final gates: `cargo test --workspace`, `cargo check --workspace --all-targets`,
  no Redragon/m725-gui/m725-cli/USBPcap processes, `.impeccable` absent.
