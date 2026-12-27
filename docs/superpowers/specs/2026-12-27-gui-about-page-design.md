# GUI About page - design

**Date:** 2026-12-27
**Scope:** `crates/m725-gui` product code only. No protocol, device, CLI or
storage change. No new dependencies or Cargo changes.
**Follow-up:** the visual layout was later expanded into the two-card
developer-spotlight iteration in
`2026-12-27-gui-about-page-alive-design.md`; the metadata, version, copy,
static-page rules and scenario from this document still apply.

## Intent

Add a calm, permanent place in the GUI that says what M725 Control is, which
version it is, who built it and that it is independent of Redragon. The app
currently only shows a hardcoded `v0.1` in two footers.

## What the user sees

A sixth sidebar item, **About**, after Backups, with the existing 16 px
`Icon::Info` glyph and no pending badge. Its page has:

- the standard page header title `About` and subtitle `Version and credits.`
  with **no** `Read from mouse` or `Restore defaults` actions;
- one card in the standard column (existing `widgets::card_frame` surface,
  `CARD()` fill, `BORDER()` stroke, 12px radius, 16px padding):
  - top row: 48px `paint_mark` tile, **M725 Control** (24px display),
    `Redragon M725-LIT` caption underneath, and `v0.1.0` in muted mono at the
    right;
  - one paragraph: `M725 Control is a focused configuration tool for the
    Redragon M725-LIT over its USB cable or 2.4 GHz receiver. It reads the
    mouse's current state first and writes only when you click Apply.`
  - hairline divider;
  - independence note: `Independent, unofficial tool. Not affiliated with or
    endorsed by Redragon.`
  - developer line: `DEVELOPER` eyebrow + `mayzen` (only the developer the
    user named; maagli is not included).
- no page-foot colophon on About (the card is already the identity block).

### Behavior

- About is static: it renders even while the mouse is disconnected, still
  loading, or after a failed read. It does not call the device and does not
  show the "Could not read from the mouse" banner.
- The page-entry motion, scroll area and column stay the same as other pages.
- Version shown in About, the sidebar bottom line and every page colophon is
  derived from `Cargo.toml` (`APP_VERSION = "v" + CARGO_PKG_VERSION`, so
  `v0.1.0` today) instead of the hardcoded `v0.1`.

## Approaches considered

1. **Sixth sidebar page (chosen):** matches the user's request and the
   existing page shell (title, subtitle, card, tokens); works while
   disconnected once the snapshot gate is skipped for it.
2. **Sidebar footer link / click version:** less discoverable and would add a
   new control to the footer; rejected.
3. **Modal dialog:** would need new modal plumbing and differs from the
   requested "page"; rejected.

## Plumbing

- `Page::About` added at the end of `Page::ALL` (`[Page; 6]`), metadata
  `nav_label`/`title` = `About`, subtitle `Version and credits.`, icon
  `Icon::Info`.
- `pending_counts` returns 6 entries (About is always 0).
- `restore_page_defaults(Page::About)` is a no-op `Ok(())` (button hidden) and
  `page_defaults_hover(Page::About)` gives a short neutral line.
- `is_static_page(page)` is true only for About; `central()` uses it to hide
  header actions, skip the snapshot loading/disconnected gate, and skip the
  colophon; `page_body` skips the load-error banner for static pages.
- `Scenario::About` (`"about"`) sets the page to About without waiting for a
  snapshot, so demo captures can show it connected (`M725_GUI_DEMO=1`) and
  disconnected (`M725_GUI_DEMO=missing`).
- Constant copy `ABOUT_DESCRIPTION`, `ABOUT_INDEPENDENCE`, `ABOUT_DEVELOPER`
  and `APP_VERSION` live near the top of `app.rs`; unit tests cover metadata,
  version derivation, developer copy, pending counts and the static-page rule.

## Verification

- `cargo test --workspace` and `cargo check --workspace --all-targets`.
- Demo screenshots via `M725_GUI_SCENARIO=about`:
  `captures/live-receiver-verification/gui-about.png` (demo mouse) and
  `gui-about-disconnected.png` (`M725_GUI_DEMO=missing`), both inspected.
- Update `docs/phase6-gui.md`, `captures/INDEX.md`, `PRODUCT.md`, plan and
  ledger. Clean up processes; `.impeccable` absent.
