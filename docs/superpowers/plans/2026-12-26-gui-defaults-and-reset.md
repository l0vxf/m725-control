# GUI Defaults, Reset and 10,000 DPI Cap Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans (or subagent-driven-development) to implement this plan task-by-task. Steps use checkbox (`- [x]`) syntax for tracking.

**Goal:** Show factory DPI values on presets, cap GUI DPI at 10,000, add per-page and whole-app restore-defaults actions (staged edits; theme resets immediately), and remove the selected "About"/macros callouts.

**Architecture:** Pure defaults/reset logic goes in `m725-gui::model::Draft`; `app.rs` adds header/sidebar buttons and thin handlers; `protocol`/`cli` stay untouched.

**Tech Stack:** Rust, `eframe`/`egui` 0.38.1, existing crates only.

**Spec:** `docs/superpowers/specs/2026-12-26-gui-defaults-and-reset-design.md`

## Global Constraints

- GUI-only changes in `crates/m725-gui`; no new crates or `Cargo.toml` edits.
- No hardware writes in automated verification; original Redragon app closed.
- `.impeccable` must stay absent.
- Only `m725-gui` docs/captures updated for the new behaviour.

## Review Focus

- DPI values above 10,000 read from a mouse: must display truthfully and stage a valid value via minus/slider/reset without error loops.
- Restore defaults on a mouse already at defaults: no bogus pending changes; Discard still restores last-read state.
- Resetting from Backups page: stages whole-mouse defaults (not just a dead no-op) and shows pending counts.
- Sidebar reset while busy or disconnected: button disabled, no panic, theme unchanged on failure.
- 960x640 header with two stacked buttons and default labels must not clip or overlap.

---

### Task 1: Model defaults, reset helpers, 10,000 cap

**Files:**
- Modify: `crates/m725-gui/src/model.rs`
- Test: `crates/m725-gui/tests/model.rs`

**Interfaces:**
- Produces: `pub const GUI_DPI_MAX: u32 = 10_000;`
- Produces: `pub const DEFAULT_PRESET_DPIS: [u32; PRESET_COUNT]`, `pub const DEFAULT_PRESET_RGBS: [[u8; 3]; PRESET_COUNT]`, `pub const DEFAULT_ACTIVE_PRESET: u8`, `pub const DEFAULT_POLLING: PollingRate`, `pub const DEFAULT_DEBOUNCE: Debounce`, `pub const DEFAULT_SLEEP_MINUTES: [(SleepField, u8); 4]`, `pub const DEFAULT_KEYMAP_CODES: [u32; 8]`
- Produces: `Draft::restore_preset_defaults(&mut self) -> Result<(), String>`, `restore_performance_defaults`, `restore_button_defaults`, `restore_all_defaults`.
- `Draft::set_preset_dpi` rejects values above `GUI_DPI_MAX`.

- [x] Step 1: Add failing tests in `tests/model.rs` for 10,000 acceptance / 10,050 and 12,800 rejection and for the four reset helpers (assert defaults, pending lines, Discard, preserved second u16).
- [x] Step 2: Run `cargo test -p m725-gui --test model` and confirm failure.
- [x] Step 3: Implement constants, cap in `set_preset_dpi` plus error text, and reset helpers (setters only on target blocks; `set_code` for all 42 records).
- [x] Step 4: Run `cargo test -p m725-gui --test model` (pass).

### Task 2: GUI wiring — labels, buttons, callout removal

**Files:**
- Modify: `crates/m725-gui/src/app.rs`
- Modify: `crates/m725-gui/src/app.rs` tests (`mod tests`)

**Interfaces:**
- Consumes: Task 1 constants/helpers.
- Produces: helper `reset_page_defaults(draft: &mut Draft, page: Page) -> Result<(), String>` (Presets/Performance/Buttons reset own page; Backups → `restore_all_defaults`); App methods `restore_page_defaults(page)` and `restore_app_defaults(ctx)`.

- [x] Step 1: Update existing tests (`12800` → `10000`) and add failing tests for the page→scope helper.
- [x] Step 2: In `page_presets`, replace `DPI_FORMULA_MAX` bounds with `model::GUI_DPI_MAX`, update caption, show `Default N` on stage stations and `Default N DPI` on stage cards, remove the About callout; handle `current > GUI_DPI_MAX` on minus.
- [x] Step 3: Add `Restore defaults` secondary button stacked under `Read from mouse` in the central header for every page; Backups click toasts pending whole-mouse defaults.
- [x] Step 4: Add `Restore app defaults` button directly above the theme switch in the sidebar footer; handler stages all defaults, sets `ThemeMode::System`, toasts; keep profiles/backups.
- [x] Step 5: Remove the Performance About callout and Buttons macros callout.
- [x] Step 6: Run `cargo test -p m725-gui` then `cargo test --workspace` and `cargo check --workspace --all-targets` (all pass, no warnings).

### Task 3: Docs and visual verification

**Files:**
- Modify: `PRODUCT.md`, `docs/phase6-gui.md`
- Rebuild: `target/debug/m725-gui.exe`; regenerate light/dark demo captures and `captures/silver/` composites.

- [x] Step 1: Update docs for 10,000 GUI cap, default labels, factory defaults, reset buttons and removed callouts.
- [x] Step 2: Capture light/dark screenshots at 1120x780 (and presets/backups/performance at 960x640), verify no clipping/overlap and all expected controls, update composites.
- [x] Step 3: Confirm no `m725-gui` process remains and `.impeccable` is absent.
