# Overview page and minimal applied toast — design

**Date:** 2026-12-26
**Scope:** `crates/m725-gui` only. Visual/read-only addition; no protocol, device, model, CLI, or storage behaviour changes.

## Intent

The app now has a brushed-graphite and silver visual system, but landing on the
DPI editor makes the first screen feel like a settings form. Add a read-only
**Overview** dashboard as the first sidebar item and default landing page, and
shrink the applied confirmation toast to a compact `Applied` status.

## What the user sees

- **Sidebar:** five items — Overview (home icon), DPI presets, Performance,
  Buttons, Backups. Overview is selected on launch. Pending badges stay on the
  page that owns each edit.
- **Overview header:** title "Overview", subtitle explaining it is a quick read
  with edits on the other pages, and the existing **Read from mouse** button.
  No Restore defaults button on Overview.
- **Hero card (left, 388 × 236 at 960px):**
  - top row: `BUTTON MAP` eyebrow and a `Mouse connected` pill when a snapshot
    is loaded;
  - six numbered callouts `01`–`06` for Left, Middle, Right, Forward, Back and
    DPI, each showing the current draft action label;
  - a painted top-down mouse with numbered silver badges matching the
    callouts and a small LED strip in the active stage colour.
- **Right column (252px wide, two 110px cards):**
  - `ACTIVE STAGE`: active DPI readout (`1,600 DPI`) with LED dot, stage name
    and hex colour; opens DPI presets.
  - `POLLING`: current polling readout (`500 Hz`) with debounce caption;
    opens Performance.
- **Bottom row (two 320 × 88 cards):**
  - `BUTTON MAP`: count of assigned primary buttons and "Open button map";
    opens Buttons.
  - `SAVED STATE`: readable backup and profile counts and "Open Backups";
    opens Backups.
- Every card is a 40px-style keyboard-focusable button with hover, pressed and
  focus states; whole card is clickable and carries an accessible name.

## Single-word applied confirmation

- A completed Apply shows one row: 16px success/warning icon, `Applied`, close
  button. No extra line, stamp, paragraph or accent rails.
- The accent is success unless the worker warnings include any note other than
  the benign write-template read-back note; then it is the warning accent.
- The complete worker notes (success summary plus every full warning) live in
  the hover tooltip on the toast. No shortened warning copy is rendered.
- Other toasts (profile saved, backup saved, defaults staged, errors) keep the
  current layout.

## Constraints preserved

- Direct Apply, manual-only backups, confirmed Delete, immediate Restore/Load
  with pending-edit confirm, no Experimental gating, factory defaults visible,
  GUI DPI cap 10,000, per-page defaults staging, sidebar reset → Dark, Dark
  default with Light/System available.
- No hardware writes; demo/capture env hooks unchanged.
- Spacing ladder, three type sizes, two weights, one 16px/1.6px icon set,
  pinned palettes and 12px card radius reused; no new crates or Cargo changes.
- `model.rs`, protocol, CLI and device crates untouched.

## Approaches considered

1. **Read-only Overview home (chosen):** new first/default page, summaries and
   links only. Preserves all edit semantics.
2. **Editable control-center home:** duplicates DPI/polling/LED editing on the
   dashboard. Closer to the reference configurator but risks divergence from
   per-page reset and Apply rules.
3. **Overview band on DPI presets:** no new nav item, but lengthens that page
   and muddies its Reset scope.

## Implementation record (2026-12-26)

- `Page::Overview` is first in `Page::ALL` and the default `App.page`; sidebar
  uses the new 16-grid `Icon::Home`; `central()` hides `Restore defaults` on
  Overview, and `restore_page_defaults(Page::Overview)` is a no-op.
- `overview_data` is pure and tested for baseline values, pending stage /
  polling / debounce / button edits, `Unknown` fallbacks, and readable-only
  backup and profile counts. `pending_counts` is `[0, presets, performance,
  buttons, 0]`.
- Hero mouse, six silver badges (active-stage LED strip), summary cards and
  link cards are painted in `app.rs` using existing theme/widget/icon
  primitives; no new crates or `Cargo.toml` changes, and `model.rs`, protocol,
  CLI, device crates and storage behaviour are untouched.
- `compact_apply_feedback` / `compact_apply_warning` map worker notes; the
  `Applied` toast branch in `toast_overlay` is a single row and stores complete
  notes in `Toast.detail` for hover tooltips. Other toasts keep their layout.
- Verification: `cargo test --workspace` 226 passed / 0 failed (`m725-gui` 91);
  `cargo check --workspace --all-targets` clean; 30 baseline captures, 34 final
  captures, 10 before/after pairs, 17 light/dark composites at 960x640 / 100%;
  Overview and both compact toasts inspected in Dark and Light; no hardware
  writes, no `.impeccable` directory, no `m725-gui` process left running.
