# Overview Page and Minimal Applied Toast Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add a read-only Overview dashboard as the default landing page and shrink applied confirmation toasts to a compact `Applied` status.

**Architecture:** Extend `Page` with `Overview`, compute a pure `OverviewData` from the current draft/lists, and render it with custom painted cards in `app.rs` using existing theme/widget/icon primitives. Add a compact applied-toast branch and a detail tooltip field on `Toast`.

**Tech Stack:** Rust, eframe/egui 0.38, existing `m725-gui` modules.

**Spec:** `docs/superpowers/specs/2026-12-26-gui-overview-and-minimal-toast-design.md`

## Global Constraints

- `crates/m725-gui` only; no Cargo changes; no behavior changes to `model.rs`, protocol, CLI, or device crates.
- Palette, 4/8/12/16/24/32 spacing, 24/14/12 type, two weights, 16px/1.6px icons, 40px controls, 12px card radius.
- Direct Apply, manual backups, confirmed delete, immediate restore/load with pending confirm, GUI DPI cap 10,000, per-page defaults staging, sidebar reset → Dark.
- No hardware writes; leave no `m725-gui` process running.

## Review Focus

- **Long remapped action labels in callouts:** should truncate without colliding with the physical button name.
- **Missing/invalid draft values:** active DPI, LED colour, polling or debounce can be absent; cards must show readable placeholders without panic.
- **Empty profile/backup stores:** counts show `0` wording without misleading "0 backups · 0 profiles" ambiguity.
- **Narrow 960×640 window:** hero and cards must not clip text or require horizontal scrolling; vertical scroll is allowed.
- **Worker warnings with benign template note only:** the compact toast shows success-style `Applied` while the complete note stays in the tooltip.

---

### Task 1: Overview data and page wiring

**Files:** Modify `crates/m725-gui/src/app.rs`; modify `crates/m725-gui/src/icons.rs`.

**Interfaces:**
- Produces `Page::Overview`, `Icon::Home`, `OverviewData`, `OverviewCallout`, `overview_data(draft, backups, profiles) -> OverviewData`, `Page::destination` usage.

- [x] Add `Icon::Home` with a 16-grid house outline at 1.6px stroke; unit test existing icon contract still passes.
- [x] Add `Page::Overview` as first variant in `Page::ALL`, nav/title "Overview", home icon; default `App.page` to `Page::Overview`.
- [x] Extend `pending_counts` to `[0, presets, performance, buttons, 0]` and update tests.
- [x] `restore_page_defaults(Page::Overview)` is a no-op; hide Restore defaults and its click path in `central()` when `page == Page::Overview`.
- [x] Add `Scenario::Overview` (`"overview"`) setting `self.page = Page::Overview`.
- [x] Add pure `overview_data` helper reading: active stage DPI/RGB/name, polling/debounce, first six keymap records with short physical names and display labels, assigned count among first eight records, readable backup/profile counts.
- [x] Tests: overview data matches baseline; pending edit updates dashboard data; counts reflect pending arrays; scenario parses `overview`.

### Task 2: Overview visual cards

**Files:** Modify `crates/m725-gui/src/app.rs`.

**Interfaces:**
- Consumes `OverviewData`.
- Produces `page_overview(&mut self, ui)`, `overview_hero_card(...)`, `overview_action_card(...)`, `overview_link_card(...)`, `truncate_text_to_width(...)`.

- [x] Hero card 388px wide (flex min 340) × 236px: card surface, `BUTTON MAP` eyebrow, connected pill, six callout rows with mono index + short physical name + right-aligned action, painted mouse with six numbered silver badges and active-stage LED strip.
- [x] Right column 252px: two 110px link cards for Active stage and Polling with eyebrow, 24px value, caption, LED dot where applicable, arrow icon.
- [x] Bottom row: two equal 88px link cards for Button map and Saved state with 40px icon tile, eyebrow, value, caption, arrow.
- [x] All clickable cards animate hover border/fill, draw focus ring, support Enter/Space, expose `Role::Button` accessible names, and navigate to their target page.
- [x] Add card hover/focus/press and text truncation tests where pure helpers exist; run `cargo check -p m725-gui`.

### Task 3: Minimal applied confirmation

**Files:** Modify `crates/m725-gui/src/app.rs`.

**Interfaces:**
- Extend `Toast { ..., detail: Vec<String> }`; add `push_toast_with_detail`.
- Produces `compact_apply_feedback(report) -> (CalloutKind, Vec<String>)` (returns kind, full tooltip detail lines) and testable `apply_warning_is_benign(&str) -> bool`.
- Produces `toast_overlay` compact path for `title == "Applied"`.

- [x] Map write success to kind Success, title `Applied`, no visible lines; any warning other than the benign write-template note switches the accent to warning kind; full details stored separately.
- [x] On apply with only write-template note, show success-accent `Applied`; stale button-map or refresh-failure warnings switch the accent to warning while the single word stays `Applied`.
- [x] Update `Scenario::Toast` to warning-accent single-word toast with full tooltip; add `Scenario::ToastSuccess` (`"toast-success"`) for success-accent toast.
- [x] Applied toast renders one row: 16px icon, `Applied` strong 14px, 40px close button; no stamp, no accent rails, no paragraph, no secondary line; full notes in the hover tooltip. Other toasts unchanged.
- [x] Unit tests for benign-note classification, success report, warning report with full detail, and template-only warning.

### Task 3 revision: single-word confirmation (2026-12-26, user request)

- [x] User asked to turn the applied confirmation message into a single word: the applied toast now renders only the icon, `Applied`, and close; warnings no longer render a secondary line and are tooltip-only.
- [x] `compact_apply_warning`/`truncate_chars` and their mapping/truncation test were replaced by `apply_warning_is_benign` and `compact_apply_feedback_has_no_extra_copy_and_keeps_full_detail`.
- [x] Recaptured `toast` and `toast-success` at 960x640 (dark + light) and regenerated the affected pair and composites; refreshed docs counts unchanged (91 `m725-gui` tests).

### Task 4: Verification, captures, docs

**Files:** `docs/phase6-gui.md`, `PRODUCT.md`, `captures/INDEX.md`, capture harness/scripts in temp, capture outputs under `captures/silver/polish/`.

- [x] Run `cargo test --workspace` (all pass) and `cargo check --workspace --all-targets` (clean).
- [x] Update `capture-polish.ps1` to 100% only and add `overview`, `toast-success`; capture all 17 scenarios × dark/light to temp `polish/final`, inspect Overview and both toast captures in both themes at 960×640.
- [x] Copy updated 34 after captures to `captures/silver/polish/after`; regenerate before/after pairs and light/dark composites with `make-polish-composites.ps1`; keep before captures untouched.
- [x] Update docs counts and Overview/minimal-toast notes; verify `.impeccable` absent and no `m725-gui` process running.

## Verification record (2026-12-26)

- `cargo check --workspace --all-targets` clean; `cargo test --workspace`: **226 passed, 0 failed** (`m725-gui` 91: lib unit 24, bin unit 2, model 22, backup_store 7, profile_store 8, worker 9, demo 2, theme 17; `m725-protocol` 73; `m725-device` 25; `m725-cli` 37).
- New unit tests cover Overview data (baseline, pending edits, readable counts), reset no-op, scenario parsing for `overview`/`toast-success`, single-word applied feedback (no visible lines, warning accent only for non-benign notes, full tooltip detail), and benign-note classification.
- Captures: `capture-polish.ps1` runs 100% scaling only for 17 scenarios x dark/light = 34 PNGs at 960x640 in temp `polish/final`; all 34 copied to `captures/silver/polish/after`; 30 baseline PNGs in `before/` untouched. `make-polish-composites.ps1` rebuilt 10 before/after pairs and 17 light/dark composites in `captures/silver/`; 150% pair entries removed from the script.
- Visual review at 960x640: Overview hero, right cards, bottom link cards and five sidebar items fit without clipping in Dark and Light; the success-accent and warning-accent `Applied` toasts are a single row at bottom-right containing only the 16px icon, `Applied` and the 40px close button; no `m725-gui` process left running; `.impeccable` absent; `m725-gui` only code changes (`icons.rs`, `app.rs`).

### Single-word revision verification (2026-12-26)

- `cargo test -p m725-gui`: all 91 tests pass after replacing warning-line mapping with single-word tooltip-only notes.
- Recaptured `toast` and `toast-success` (dark + light) at 960x640 / 100% into temp `polish/final-toast`; copied to `captures/silver/polish/after` and temp `polish/after`; `make-polish-composites.ps1` regenerated 10 pairs and 17 composites, refreshing `before-after-dark-toast-960x640.png`, `side-by-side-toast-960x640.png` and `side-by-side-toast-success-960x640.png`.
- No `m725-gui` process left running after captures; `.impeccable` absent.
