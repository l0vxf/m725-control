# Precision Instrument UI Redesign Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Apply the approved Precision Instrument visual system to `m725-gui` — dark-first graphite surfaces (Dark default) with a hot ember accent, bold display type, true mono data, sharper hierarchy and composed page headers — without changing any behavior. A final user-directed pass ("make it dark and bold") deepened the graphite palette, made Dark the default, added Segoe UI Bold titles and chunkier 2px/3px/4px active edges and rules; Light and System remain available.

> **Status: all tasks complete (2026-12-26).** Final state after the
> dark-graphite / brushed-silver polish pass: 87 `m725-gui` tests (theme 17)
> and 222 workspace tests pass with no warnings; 30 baseline and 30 final
> captures (15 scenarios x dark/light at 960x640, 100%), 10 before/after pairs
> and 14 refreshed light/dark composites regenerated and inspected. Final tokens,
> layout values and the verification record live in the spec ("Final polish
> pass"); the task text below predates the bold/ember and final polish passes.

**Architecture:** Tokens and fonts change in `theme.rs`; shared painted controls change in `widgets.rs`; shell, header, action bar, modals and page-specific drawing are refined in `app.rs`. `model.rs`, protocol, CLI and device crates are untouched.

**Tech Stack:** Rust, `eframe`/`egui` 0.38.1, existing crates only.

**Spec:** `docs/superpowers/specs/2026-12-26-precision-instrument-ui-redesign.md`

## Global Constraints

- GUI-only changes in `crates/m725-gui`; no new crates, no `Cargo.toml` changes.
- No hardware writes in automated verification; original Redragon app stays closed.
- WCAG AA contrast in both themes; visible focus rings and AccessKit names preserved.
- `.impeccable` stays absent; no `m725-gui` process left running.

## Review Focus

- 960x640 header: two inline actions on the title row must not collide with the longest title/subtitle; covered by fixed-height title row and visual capture.
- Light/dark contrast of new ember accent and select surfaces; covered by the updated contrast matrix in `tests/theme.rs`.
- Read values above 10,000 DPI and long values in DPI well/slider; covered by existing model tests and presets capture.
- Missing system mono font on Linux: `install_fonts` keeps regular sans fallback; covered by fallback candidate list and `mono()` family choice.
- Long file names/paths in modals, backups and error states at 960x640; covered by existing truncation/wrap and confirm-restore/backups/error captures.

---

### Task 1: Theme tokens, fonts and theme tests

**Files:**
- Modify: `crates/m725-gui/src/theme.rs`
- Modify: `crates/m725-gui/tests/theme.rs`

**Interfaces:**
- Produces: same `Palette` fields, token accessor functions, `ThemeMode` API; new palette values from the spec; `mono(size) -> FontId` now returns `FontFamily::Name("m725-mono")` with true mono face when readable; `RADIUS_*` values `6/8/10/10/8/6`.

- [x] **Step 1: Update `tests/theme.rs`** pinned tokens to the spec palettes, light/dark contrast matrix (including accent-ink on accent-soft, button labels, selected row, borders/focus ≥3), deep-graphite surface test (no pure black requirement relaxed to `>= 0x08`), radius expectations `RADIUS_CARD 10`, `RADIUS_BUTTON 8`, and grain expectation (`grain_tint` alpha 0 in both themes).
- [x] **Step 2: Run `cargo test -p m725-gui --test theme`** and confirm failure on old tokens/fonts/radii/grain.
- [x] **Step 3: Implement spec palette, tightened radii, zero grain tint, subtle shadows, static Segoe UI regular/semibold + mono candidates (`CascadiaMono.ttf`, `consola.ttf`, `DejaVuSansMono.ttf`, `LiberationMono-Regular.ttf`) and `MONO_KEY` family.** Ensure `mono()` returns the mono family and falls back cleanly.
- [x] **Step 4: Run `cargo test -p m725-gui --test theme`**; fix any contrast pair until all pass.

### Task 2: Shared widgets refinement

**Files:**
- Modify: `crates/m725-gui/src/widgets.rs`

**Interfaces:**
- Consumes: Task 1 tokens/fonts.
- Produces: same public widget signatures (`button`, `primary_button`, `secondary_button`, `ghost_button`, `icon_button`, `toggle`, `theme_switch`, `chip`, `chip_with_icon`, `stamp`, `callout`, `section_header`, `row_frame`, `select_row`, `step_slider`, `strike_label`, `redline_arrow`, `card_frame`).

- [x] **Step 1: Restyle buttons/cards** — flatter shadow usage, ember primary, quieter secondary/ghost, `RADIUS_BUTTON`; `card_frame` uses `RADIUS_CARD` low-alpha shadow/border.
- [x] **Step 2: Restyle `theme_switch`** as a compact segmented control with accent-soft selected segment, mono/strong labels, hairline border, visible focus.
- [x] **Step 3: Restyle callouts** as flat tinted panels with a 3px left status rule and matching 1px border; title strong, body muted/secondary.
- [x] **Step 4: Restyle `section_header`** to mono uppercase 11px title with muted right caption inside padded right boundary; keep wrapping-safe layout.
- [x] **Step 5: Restyle `select_row`** with ember radio ring/dot, selected `surface_selected`, 2px ember left rule, `ON MOUSE`/`PENDING` stamps and mono numeric emphasis; keep role/name and click logic.
- [x] **Step 6: Restyle chips/stamps** to `RADIUS_CHIP` mono uppercase-ish captions, and `step_slider` to slimmer track/ember fill/crisp thumb; keep snapping, AccessKit and keyboard behavior.
- [x] **Step 7: Run `cargo test -p m725-gui --lib`** and fix compile/test failures.

### Task 3: Shell, header, sidebar, action bar, modals, stage cards

**Files:**
- Modify: `crates/m725-gui/src/app.rs`

**Interfaces:**
- Consumes: Tasks 1–2.
- Produces: inline header actions row (title+actions, subtitle below), mono eyebrow header, relocated demo stamp near brand/profile (`DEMO · NO HARDWARE`, tooltip keeps full sentence), sidebar nav ember indicator + mono badges, restyled footer controls, action bar, modal frame and toast overlay, `stage_station(..., default_readout, rgb, enabled)` signature.

- [x] **Step 1: Header** — place `Restore defaults` and `Read from mouse` inline on the title row (right aligned), subtitle below full width, title display 28, subtitle body 13.5. Keep same click handlers/hover copy.
- [x] **Step 2: Sidebar** — refine brand mark/wordmark; add mono `PROFILE` label; demo stamp near brand with tooltip; keep footer order status → theme switch → `Restore app defaults` directly above theme switch; nav active ember bar and mono count badges; mono status/version row.
- [x] **Step 3: Action bar** — 60px panel, top hairline, refined pending status and button order; no behavior change.
- [x] **Step 4: Stage cards and rows** — update `stage_station` with LED rail, mono eyebrow/value/default, ember active border; pass each preset's rgb/enabled from `page_presets`; restyle stage row header/LED row spacing, mono DPI field/hex, keep controls/labels.
- [x] **Step 5: Modals/toasts/callouts layout** — apply new frame paddings, mono eyebrows, mono filename wells; restyle toast overlay with status rule; keep all copy and actions.
- [x] **Step 6: Run `cargo test -p m725-gui`** and ensure all tests pass.

### Task 4: Page-specific polish

**Files:**
- Modify: `crates/m725-gui/src/app.rs`

**Interfaces:** no signature changes; existing copy/controls preserved.

- [x] **Step 1: Performance** — row spacing/cards alignment, section caption padding fix, sleep timer group styling, selected row hierarchy.
- [x] **Step 2: Buttons** — warning callout, assignment rows with mono index/code, refined select controls/inline editors, preserve all labels and macros note paragraph.
- [x] **Step 3: Backups** — callout, mono folder label/path well, profile/backup ledger rows with mono index/stamps, compact action buttons.
- [x] **Step 4: Disconnected/error states** — align with new callout/card treatment.
- [x] **Step 5: Run `cargo test -p m725-gui`** and fix any regressions.

### Task 5: Docs, build, captures and visual review

**Files:**
- Modify: `PRODUCT.md`, `docs/phase6-gui.md`, `captures/INDEX.md`, plan checkboxes.
- Rebuild: `target/debug/m725-gui.exe`; refresh `captures/silver/` composites.

- [x] **Step 1:** Update docs with Precision Instrument visual language, tokens, fonts, demo stamp placement, and test counts.
- [x] **Step 2:** Run `cargo test --workspace` (0 failed, 0 warnings) and `cargo check --workspace --all-targets`; rebuild binary.
- [x] **Step 3:** Regenerate 34 light/dark demo captures at 1120x780 / 960x640 and 13 composites via the existing capture and composite scripts.
- [x] **Step 4:** Inspect all changed screenshots for clipping/overlap/contrast; fix and recapture if needed.
- [x] **Step 5:** Confirm no `m725-gui` process remains and `.impeccable` is absent.
