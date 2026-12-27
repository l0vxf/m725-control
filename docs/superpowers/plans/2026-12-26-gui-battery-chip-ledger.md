# SDD ledger — plan: docs/superpowers/plans/2026-12-26-gui-battery-chip.md

Note: repository is not a git repo, so no worktree/commits; task checkpoints are recorded here after test runs.

Pre-flight: no shared-interface conflicts found. Task 1 `Event::Battery(Result<BatteryReading, String>)` matches Task 2's app handler; Task 2's `BatteryUi` + `battery_chip_text` / `battery_tooltip` / `battery_fill_percent` match Task 3's hero chip; Task 4 uses the already-built binaries.

## Task 1 checkpoint
- `cargo test -p m725-gui --test worker --test demo`: passed (worker 20, demo 3; includes battery emission on wired/receiver refresh, battery failure not blocking refresh, failure after success replacing the reading, apply with failing battery poll still applying, demo battery 97% not charging).
- `cargo check -p m725-gui --all-targets`: clean.
- worker.rs: `DeviceSession::read_battery`, `HidSession::read_battery` via `Link::read_battery_once`, `Event::Battery(Result<BatteryReading, String>)` emitted before `Refreshed(Ok)` and before `Applied(Ok)`; demo returns 97% NotCharging. Temporary `Event::Battery(_) => {}` arm in app.rs until Task 2.

## Task 2 checkpoint
- `cargo test -p m725-gui --lib`: passed (26 tests; includes battery chip text/tooltip/fill for 98% not charging, charging, 100% fully charged, 0%, unavailable).
- `cargo check -p m725-gui --all-targets`: clean.
- app.rs: `BatteryUi`, `battery_chip_text`, `battery_tooltip`, `battery_fill_percent`, `App.battery`; `Event::Battery` sets Reading/Unavailable, `Refreshed(Err)` clears it.

## Task 3 checkpoint
- `cargo test -p m725-gui --lib`: passed (27 tests; includes narrow-width chip fallback full -> percent-only -> hidden).
- `cargo test -p m725-gui`: passed (lib 27, backup_store 7, demo 3, model 22, profile_store 8, theme 17, worker 20, doc 0).
- `cargo check -p m725-gui --all-targets`: clean, no warnings.
- icons.rs: `Icon::Battery` + `paint_battery` (proportional fill bar); app.rs: `battery_chip_label` and hero chip left of the connected pill with tooltip + accessible label.

## Task 4 checkpoint
- Gates after code tasks: `cargo test --workspace` → 275 passed, 0 failed (26 suites); `cargo check --workspace --all-targets` → clean exit 0; `cargo build -p m725-gui -p m725-cli` ok.
- Demo screenshots (no hardware): `gui-battery-chip-demo.png` (default size) shows the neutral battery chip `[battery icon] 97%` left of `Connected · USB cable`, no overlap; `gui-battery-chip-demo-narrow.png` (960x640) shows `97%` still fitting between `BUTTON MAP` and the pill.
- Live read-only receiver check: `m725-cli battery` → `link: 2.4 GHz receiver (PID 0x226F)`, `battery: 95%`, `charging status: not charging` (`gui-battery-battery-cli.log`); receiver only in `list` (no wired PID). GUI launched with `M725_GUI_DATA_DIR=$env:TEMP\m725-live-receiver` and captured `gui-battery-chip-receiver.png`: chip shows battery icon + `95%` beside `Connected · 2.4 GHz receiver`; sidebar `2.4 GHz receiver`; polling 500 Hz, 6 ms debounce. GUI closed (CloseMainWindow, pid 3244); no Apply and no writes performed.
- Cleanup: no Redragon/m725-gui/m725-cli/USBPcap process running; `.impeccable` absent.
- Docs updated: docs/phase6-gui.md (Overview battery chip paragraph + live battery bullet), captures/INDEX.md (demo + live battery rows), PRODUCT.md (operating context + evidence bullet), this ledger; plan checkboxes ticked.

## Final-review fix checkpoint (fresh-context review)
- Review verdict: no Critical; 1 Important (battery poll emitted before the result could delay the snapshot / Applied toast by up to ~15 s when the receiver poll fails), 2 Minor (failed Apply after a link change kept the old link's percent; duplicated "BUTTON MAP" literal for the chip width budget).
- Important fix (TDD): amended event order so results are emitted first — Refresh: Busy, Link, Refreshed(..), then Battery on success; Apply: Busy, Link, (wake Busy), Applied(..), then Battery on success only. Added `battery_pending` so the UI keeps repainting until the trailing Battery event; `adopt_link` clears the battery when the link changes; `Applied(Err)` clears `battery_pending`. RED observed first (`adopt_link` missing + demo event-order failure); updated worker/demo exact-order tests and added `link_change_drops_previous_link_battery_until_the_new_reading_arrives` (app lib 28 tests).
- Minor fix: `HERO_EYEBROW` constant shared by the hero painter and the chip's width budget.
- Spec and plan amended to record the post-review event order.
- Verification: `cargo test -p m725-gui --lib --test worker --test demo` → lib 28, worker 20, demo 3, all passed. Workspace gates re-run below.
- Final gates after the review fix: `cargo test --workspace` → 276 passed, 0 failed (26 suites); `cargo check --workspace --all-targets` → clean; `cargo build -p m725-gui -p m725-cli` → ok. No Redragon/m725-gui/m725-cli/USBPcap processes running; plan has 0 unchecked boxes; `.impeccable` absent. PRODUCT.md updated to 276 tests.

## Polish follow-up checkpoint (user approved trying the three optional polish items)
- Scope: (1) battery hover tooltip scoped to the painted chip only (hero accessible label unchanged); (2) inset battery fill bar so the outline stays legible at 95-100%; (3) compact charging chip swaps `Icon::Battery` for a new 16px `Icon::Bolt` so charging stays visible at narrow widths.
- TDD RED: added `compact_charging_chip_uses_a_bolt_icon` and `battery_tooltip_only_shows_over_the_painted_chip` (app.rs) plus `battery_fill_stays_clear_of_the_outline_at_full_charge` (icons.rs); compile failed with missing `battery_chip_uses_bolt`, `pointer_over_chip`, `battery_fill_rect`.
- GREEN: `cargo test -p m725-gui --lib` → 31 passed, 0 failed; `cargo check -p m725-gui --all-targets` → clean.
- Implementation: app.rs `battery_chip_uses_bolt` + `pointer_over_chip`; `overview_hero_card` records the chip rect, paints `Icon::Bolt` for a compact charging chip, and only calls `on_hover_text` while the pointer is inside the chip; icons.rs `Icon::Bolt` (closed 16-grid outline), `battery_fill_rect` (x 3.8..3.8+6.8*pct/100, y 6.4..9.6) used by `paint_battery`.
- Visual checks: temporary demo override to 98% Charging (reverted afterwards; demo tests still expect 97% NotCharging) rendered `98% · charging` at default size and a bolt + `98%` at 960x640 with no collision; inspected zoomed crops. Committed demo captures refreshed with the inset fill bar: `gui-battery-chip-demo.png`, `gui-battery-chip-demo-narrow.png`.
- Live read-only refresh: `m725-cli battery` → `link: 2.4 GHz receiver (PID 0x226F)`, `battery: 93%`, `charging status: not charging` (`gui-battery-battery-cli.log`); `gui-battery-chip-receiver.png` refreshed showing battery icon + `93%` beside `Connected · 2.4 GHz receiver`; GUI closed (pid 5856), no Apply, no writes.
- Docs updated: spec (content, tooltip scope, compact bolt, verification), plan (polish follow-up note), docs/phase6-gui.md (Overview paragraph + evidence bullet), captures/INDEX.md rows, PRODUCT.md (279 tests, live 93%), this ledger.
- Final gates: `cargo test --workspace` → 279 passed, 0 failed (26 suites); `cargo check --workspace --all-targets` → clean; `cargo build -p m725-gui -p m725-cli` → ok; no Redragon/m725-gui/m725-cli/USBPcap processes running; `.impeccable` absent.
