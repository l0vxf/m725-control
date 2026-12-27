# GUI battery chip on Overview — implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [x]`) syntax for tracking.

**Goal:** Show the M725-LIT battery percentage and charging state as a read-only chip beside the Overview connected pill, fed by the existing captured `op1A` poll on every GUI read/apply.

**Architecture:** The GUI worker gains `DeviceSession::read_battery` (wrapping the existing `Link::read_battery_once`), emits `Event::Battery(Result<BatteryReading, String>)` on Refresh and Apply, and the app stores a `BatteryUi` state. Pure display helpers turn that state into chip text, tooltip text and icon fill; the Overview hero card paints the chip left of the connected pill with a narrow-width fallback.

**Tech Stack:** Rust workspace: `m725-gui` (egui 0.38 / eframe), reusing `m725-protocol::{BatteryReading, PowerState}` and `m725-device::Link::read_battery_once`. No new crates or Cargo changes.

**Spec:** `docs/superpowers/specs/2026-12-26-gui-battery-chip-design.md`

## Global Constraints

- Product code changes only in `crates/m725-gui`; reuse the existing protocol `BatteryReading` / `PowerState` and device `read_battery_once`. No protocol, device, CLI, model or storage semantics change; no new crates or `Cargo.toml` edits.
- Battery traffic is only the existing captured read polls: `opAA` handshake then `op1A` over the receiver, `op1A` only wired. No writes, firmware, bootloader or unknown opcodes. Original Redragon app closed for live checks.
- UI: spacing 4/8/12/16/24/32, type 24/14/12, 16 px icons at one 1.6 px stroke, pinned graphite/silver palette tokens only, 40 px controls unchanged, no emoji, no `.impeccable`.
- Repo is not a git repo: no commits. Record task checkpoints in `docs/superpowers/plans/2026-12-26-gui-battery-chip-ledger.md` after each task's tests pass.
- Leave no Redragon, m725-gui, m725-cli or USBPcap process running.
- Tests: `cargo test --workspace` and `cargo check --workspace --all-targets` must be clean.

## Review Focus

- **Battery poll fails after a good reading:** the chip must switch to `—` with the reason, never keep showing the stale percent, while the settings snapshot still loads.
- **Link changed or reconnect after failure:** a new reading replaces the old one; a failure shows unavailable rather than the previous link's percent.
- **Apply with a failing battery poll:** the write result and `Applied` toast must be unaffected; only the chip changes.
- **Narrow window (960 px minimum) or long charging text:** the chip drops to percent-only, then hides, instead of colliding with the `BUTTON MAP` eyebrow.
- **Extreme readings (0%, 100%, fully charged):** text, tooltip and icon fill stay inside 0..=100 and the suffix matches the power state.

---

#- **Post-review amendment (final review, after all tasks):** the pinned event
  order above was changed so results precede the battery poll. Refresh now
  emits `Busy`, `Link`, `Refreshed(..)`, then `Battery(..)` on success; Apply
  emits `Busy`, `Link`, (wake `Busy`), `Applied(..)`, then `Battery(..)` on
  success only. Rationale: sending `Battery` first let a failing receiver poll
  (3 × 5 s timeout) delay the snapshot and the `Applied` toast. `App` keeps a
  `battery_pending` repaint flag until the trailing `Battery` event and clears
  the stored battery when `Link` reports a different connection (`adopt_link`).
  Tests and the design doc were updated to the new order; the checkbox steps
  above remain as originally executed and recorded in the ledger.
- **Polish follow-up (post-review, after all tasks):** (1) the battery tooltip
  is shown only while the pointer is over the painted chip (the hero card
  still carries the accessible label); (2) the icon fill bar is inset to
  3.8..3.8+6.8·pct/100 by 6.4..9.6 on the 16-grid so the outline stays
  legible near 100%; (3) a compact (percent-only) charging chip swaps
  `Icon::Battery` for a new 16 px `Icon::Bolt` so the charging state remains
  visible at narrow widths. Covered by unit tests and recorded in the ledger.
## Task 1: Worker and demo battery read path

**Files:**
- Modify: `crates/m725-gui/src/worker.rs` (`DeviceSession`, `HidSession`, `Event`, `run_command`, `apply`)
- Modify: `crates/m725-gui/src/demo.rs` (`DemoSession`)
- Test: `crates/m725-gui/tests/worker.rs`, `crates/m725-gui/tests/demo.rs`

**Interfaces:**
- Consumes: `Link::read_battery_once(&mut self, LinkKind) -> Result<BatteryReading, SessionError>`; `m725_protocol::{BatteryReading, PowerState}`.
- Produces:
  - `DeviceSession::read_battery(&mut self) -> Result<BatteryReading, SessionError>`
  - `Event::Battery(Result<BatteryReading, String>)`
  - Refresh event order on success: `Busy`, `Link`, `Battery(..)`, `Refreshed(Ok(snapshot))`; on failed read: `Busy`, `Link`, `Refreshed(Err(..))` (no `Battery`).
  - Apply success order: `Busy`, `Link`, (wake `Busy`), `Battery(..)`, `Applied(Ok(report))`; apply failure before the final refresh emits no `Battery`.
  - `DemoSession::read_battery` returns `BatteryReading { percent: 97, power: PowerState::NotCharging }`.

- [x] **Step 1: Write the failing tests (and update existing exact-event assertions)**

In `crates/m725-gui/tests/worker.rs`:
- Import `BatteryReading, PowerState` from `m725_protocol`.
- Add to `FakeState`: `battery: BatteryReading` (default `{ percent: 98, power: PowerState::NotCharging }`), `battery_failure: Option<SessionError>` (default `None`), `battery_calls: usize` (default `0`).
- In `FakeSession`, add:
  ```rust
  fn read_battery(&mut self) -> Result<BatteryReading, SessionError> {
      let mut state = self.state.lock().unwrap();
      state.battery_calls += 1;
      if let Some(err) = state.battery_failure.clone() {
          return Err(err);
      }
      Ok(state.battery)
  }
  ```
- Update the exact-vector tests: `refresh_reads_snapshot_and_emits_busy_then_result` and `refresh_reports_receiver_link` expect `Event::Battery(Ok(BatteryReading { percent: 98, power: PowerState::NotCharging }))` between `Event::Link(..)` and `Event::Refreshed(Ok(baseline))`.
- In `apply_writes_settings_and_keymap_and_reports_exact_readback` and `apply_over_receiver_wakes_reports_link_and_applies_both_blocks`: `events.len()` is 4, `events[2]` is `Event::Battery(Ok(..))`, `events[3]` is `Event::Applied(..)`; assert `battery_calls == 1`.
- In `spawn_worker_processes_commands_over_channels`: after `Event::Link(LinkKind::Wired)` read `Event::Battery(Ok(reading))` (assert `reading.percent == 98`) before `Event::Refreshed(Ok(snapshot))`.
- `refresh_retries_sleeping_receiver_and_emits_wake_busy`: keep the last-event check and add `assert_eq!(source.state().lock().unwrap().battery_calls, 1);`.
- Add tests:
  - `refresh_emits_battery_even_when_the_battery_poll_fails`: wired, `state.battery_failure = Some(SessionError::Timeout)`; expect 4 events `Busy`, `Link(Wired)`, `Battery(Err(msg))` with `msg.contains("timed out")`, `Refreshed(Ok(baseline))`; `battery_calls == 1`; no writes.
  - `battery_failure_after_a_successful_read_replaces_the_reading_with_an_error`: first Refresh has `Battery(Ok(98% NotCharging))`; set `state.battery = BatteryReading { percent: 41, power: PowerState::Charging }` and expect a second Refresh to emit `Battery(Ok(41% Charging))` at index 2; then set `battery_failure = Some(SessionError::Timeout)` and expect a third Refresh to emit `Battery(Err(..))` at index 2 and end with `Refreshed(Ok(baseline))`.
  - `refresh_over_receiver_emits_battery_after_the_wake_retry`: receiver link, `read_all_failures.push_back(SessionError::HandshakeRejected { reply: 0 })`, `state.battery = BatteryReading { percent: 0, power: PowerState::FullyCharged }`; expect exactly one `Battery(Ok(0% FullyCharged))` immediately before `Refreshed(Ok(..))`, `battery_calls == 1`, no writes.
  - `apply_reports_battery_failure_but_still_applies`: `battery_failure = Some(SessionError::Timeout)`, settings-only ApplyRequest (1000 Hz); expect `events[2]` is `Battery(Err(..))`, last event is `Applied(Ok(report))` with `settings_applied` and `settings_verdict == Some(ReadbackVerdict::Exact)`; `battery_calls == 1`.

In `crates/m725-gui/tests/demo.rs`, add:
```rust
#[test]
fn demo_source_reports_battery_on_refresh_and_apply() {
    let mut source = DemoSource::new();
    let expected = Event::Battery(Ok(BatteryReading { percent: 97, power: PowerState::NotCharging }));
    let events = process_command(&mut source, Command::Refresh);
    assert!(events.contains(&expected), "{events:?}");
    let snapshot = match events.last().unwrap().clone() {
        Event::Refreshed(Ok(snapshot)) => snapshot,
        other => panic!("expected refresh, got {other:?}"),
    };
    let mut settings = snapshot.settings.clone();
    settings.set_polling(PollingRate::Hz1000);
    let apply_events = process_command(
        &mut source,
        Command::Apply(ApplyRequest {
            settings: Some(settings),
            keymap: None,
            previous_keymap: snapshot.keymap.clone(),
        }),
    );
    assert!(apply_events.contains(&expected), "{apply_events:?}");
    assert!(matches!(apply_events.last(), Some(Event::Applied(Ok(_)))), "{apply_events:?}");
}
```
(import `BatteryReading, PowerState` in that file).

- [x] **Step 2: Run tests to verify they fail**

Run: `cargo test -p m725-gui --test worker --test demo`
Expected: compile errors for missing `read_battery` / `Event::Battery` in the fakes and event vectors.

- [x] **Step 3: Implement the worker and demo changes**

`worker.rs`:
- `use m725_protocol::{BatteryReading, KeyMapBlock, SettingsBlock};`
- Add `fn read_battery(&mut self) -> Result<BatteryReading, SessionError>;` to `DeviceSession`.
- `HidSession::read_battery`: `let kind = self.link.kind(); self.link.read_battery_once(kind)`.
- Add `Event::Battery(Result<BatteryReading, String>),` (after `Link`).
- `Command::Refresh`: after `retry_while_waking(.. session.read_all())`, if the result is `Ok`, emit `Event::Battery(session.read_battery().map_err(|e| e.to_string()))` before emitting `Event::Refreshed(..)`. If the read failed, emit only `Refreshed(Err)`.
- `apply`: after the final `session.read_all()` snapshot block and before `Ok(ApplyReport { .. })`, emit `Event::Battery(session.read_battery().map_err(|e| e.to_string()))`. Do not add retries or writes; one battery attempt only.

`demo.rs`:
- `use m725_protocol::{BatteryReading, KeyMapBlock, PowerState, SettingsBlock};`
- `DemoSession::read_battery` returns `Ok(BatteryReading { percent: 97, power: PowerState::NotCharging })`.

- [x] **Step 4: Run tests to verify they pass**

Run: `cargo test -p m725-gui --test worker --test demo` — all pass.
Run: `cargo check -p m725-gui --all-targets` — clean (the `App` match will need the new `Event::Battery` arm; add only `Event::Battery(_) => {}` temporarily if needed until Task 2, or expect Task 2 to add the real arm).

- [x] **Step 5: Checkpoint**

Append a Task 1 checkpoint to `docs/superpowers/plans/2026-12-26-gui-battery-chip-ledger.md` with the test counts. No commit (not a git repo).

---

### Task 2: App battery state and pure display helpers

**Files:**
- Modify: `crates/m725-gui/src/app.rs` (imports, `BatteryUi`, helpers near `connected_pill_text` ~line 207, `App` struct/init, `handle_events`, unit tests)
- Test: `crates/m725-gui/src/app.rs` `mod tests`

**Interfaces:**
- Consumes: `Event::Battery(Result<BatteryReading, String>)` from Task 1; `m725_protocol::{BatteryReading, PowerState}`.
- Produces:
  - `pub enum BatteryUi { Reading(BatteryReading), Unavailable(String) }`
  - `pub fn battery_chip_text(battery: &BatteryUi) -> String`
  - `pub fn battery_tooltip(battery: &BatteryUi) -> String`
  - `pub fn battery_fill_percent(battery: &BatteryUi) -> Option<u8>`
  - `App` field `battery: Option<BatteryUi>`.

- [x] **Step 1: Write the failing unit test**

Add to `mod tests` in `app.rs`:
```rust
#[test]
fn battery_chip_text_tooltip_and_fill_cover_all_states() {
    let reading = |percent, power| BatteryUi::Reading(BatteryReading { percent, power });
    assert_eq!(battery_chip_text(&reading(98, PowerState::NotCharging)), "98%");
    assert_eq!(battery_tooltip(&reading(98, PowerState::NotCharging)), "Battery 98%, not charging");
    assert_eq!(battery_fill_percent(&reading(98, PowerState::NotCharging)), Some(98));

    assert_eq!(battery_chip_text(&reading(98, PowerState::Charging)), "98% · charging");
    assert_eq!(battery_tooltip(&reading(98, PowerState::Charging)), "Battery 98%, charging");

    assert_eq!(battery_chip_text(&reading(100, PowerState::FullyCharged)), "100% · fully charged");
    assert_eq!(battery_tooltip(&reading(100, PowerState::FullyCharged)), "Battery 100%, fully charged");
    assert_eq!(battery_fill_percent(&reading(100, PowerState::FullyCharged)), Some(100));

    assert_eq!(battery_chip_text(&reading(0, PowerState::NotCharging)), "0%");
    assert_eq!(battery_fill_percent(&reading(0, PowerState::NotCharging)), Some(0));

    let unavailable = BatteryUi::Unavailable("timed out waiting for a matching device reply".into());
    assert_eq!(battery_chip_text(&unavailable), "—");
    assert_eq!(
        battery_tooltip(&unavailable),
        "Battery level unavailable: timed out waiting for a matching device reply"
    );
    assert_eq!(battery_fill_percent(&unavailable), None);
}
```

- [x] **Step 2: Run the test to verify it fails**

Run: `cargo test -p m725-gui --lib battery_chip_text_tooltip_and_fill_cover_all_states`
Expected: compile errors for missing `BatteryUi` / helpers.

- [x] **Step 3: Implement the state and helpers**

In `app.rs`:
- Extend the `m725_protocol` import with `BatteryReading, PowerState`.
- Next to `connected_pill_text` add:
  - `BatteryUi` enum with `Reading(BatteryReading)` and `Unavailable(String)`.
  - `battery_chip_text`: `Reading` → `format!("{}%", percent)` for `NotCharging`, `format!("{}% · charging", percent)` for `Charging`, `format!("{}% · fully charged", percent)` for `FullyCharged`; `Unavailable` → `"—".into()`.
  - `battery_tooltip`: `Reading` → `format!("Battery {}%, {}", percent, power.label())`; `Unavailable(reason)` → `format!("Battery level unavailable: {reason}")`.
  - `battery_fill_percent`: `Reading(r)` → `Some(r.percent.min(100))`; `Unavailable` → `None`.
- `App`: add `battery: Option<BatteryUi>` after `link`, initialised `None`.
- `handle_events`:
  - New arm `Event::Battery(result) => { self.battery = Some(match result { Ok(reading) => BatteryUi::Reading(reading), Err(reason) => BatteryUi::Unavailable(reason) }); }` (replace any temporary `Event::Battery(_) => {}`).
  - In `Event::Refreshed(Err(message))`, add `self.battery = None;` next to `self.link = None;`.
  - Leave `Event::Applied(Err(..))` unchanged (it keeps the last shown battery, matching the kept snapshot on apply failure).

- [x] **Step 4: Run the test to verify it passes**

Run: `cargo test -p m725-gui --lib battery_chip_text_tooltip_and_fill_cover_all_states`
Expected: PASS.
Run: `cargo test -p m725-gui --lib` and `cargo check -p m725-gui --all-targets` — pass/clean.

- [x] **Step 5: Checkpoint**

Append a Task 2 checkpoint to the ledger with test counts.

---

### Task 3: Battery icon and Overview hero chip

**Files:**
- Modify: `crates/m725-gui/src/icons.rs` (`Icon::Battery`, `paint`, new `paint_battery`)
- Modify: `crates/m725-gui/src/app.rs` (`page_overview` call site ~line 1479, `overview_hero_card` ~line 4096, new pure helper `battery_chip_label`, unit tests)
- Test: `crates/m725-gui/src/app.rs` `mod tests`

**Interfaces:**
- Consumes: `BatteryUi`, `battery_chip_text`, `battery_tooltip`, `battery_fill_percent` from Task 2; `icons::{ICON_SIZE, paint_sized}`; theme tokens `SPACE_2`, `TYPE_CAPTION`, `RADIUS_CHIP`, `SURFACE()`, `BORDER()`, `TEXT()`, `TEXT_MUTED()`, `TEXT_SECONDARY()`.
- Produces:
  - `Icon::Battery` variant.
  - `pub fn paint_battery(painter: &Painter, rect: Rect, color: Color32, fill_percent: Option<u8>)`
  - `fn battery_chip_label(battery: &BatteryUi, available_width: f32, measure: &dyn Fn(&str) -> f32) -> Option<String>`
  - `overview_hero_card(ui, width, height, data, link, battery: Option<&BatteryUi>) -> Response`.

- [x] **Step 1: Write the failing helper test**

Add to `mod tests` in `app.rs`:
```rust
#[test]
fn battery_chip_falls_back_to_percent_then_hides_when_narrow() {
    let charging = BatteryUi::Reading(BatteryReading { percent: 98, power: PowerState::Charging });
    let measure = |text: &str| text.chars().count() as f32 * 6.0;
    // chip width = 8 + 16 + 4 + measure(text) + 8
    assert_eq!(
        battery_chip_label(&charging, 200.0, &measure).as_deref(),
        Some("98% · charging")
    );
    assert_eq!(battery_chip_label(&charging, 120.0, &measure).as_deref(), Some("98% · charging"));
    assert_eq!(battery_chip_label(&charging, 93.0, &measure).as_deref(), Some("98%"));
    assert_eq!(battery_chip_label(&charging, 40.0, &measure), None);

    let unavailable = BatteryUi::Unavailable("timed out".into());
    assert_eq!(battery_chip_label(&unavailable, 50.0, &measure).as_deref(), Some("—"));
    assert_eq!(battery_chip_label(&unavailable, 40.0, &measure), None);
}
```
(Full text `"98% · charging"` is 13 chars → 78 px → chip 114 px, fits 120; short `"98%"` → 18 px → chip 54 px, fits 93; 40 fits neither; `"—"` → 6 px → chip 42 px, fits 50, not 40.)

- [x] **Step 2: Run the test to verify it fails**

Run: `cargo test -p m725-gui --lib battery_chip_falls_back_to_percent_then_hides_when_narrow`
Expected: compile error for missing `battery_chip_label`.

- [x] **Step 3: Implement the icon and the chip**

`icons.rs`:
- Add `Battery` to `Icon` with a doc comment ("Battery outline with a level bar — Overview battery chip").
- In `paint`'s match add:
  ```rust
  Icon::Battery => {
      rrect(painter, rect, 1.8, 4.6, 12.6, 11.4, 1.8, stroke, Color32::TRANSPARENT);
      line(painter, rect, stroke, &[(13.8, 7.2), (13.8, 8.8)]);
  }
  ```
- Add:
  ```rust
  /// Paint the battery glyph with an optional charge-level fill bar inside the
  /// body; `None` leaves the body empty (unavailable reading).
  pub fn paint_battery(painter: &Painter, rect: Rect, color: Color32, fill_percent: Option<u8>) {
      paint_sized(painter, Icon::Battery, rect, color);
      let Some(percent) = fill_percent else { return };
      let box_rect = Rect::from_center_size(rect.center(), egui::vec2(ICON_SIZE, ICON_SIZE));
      let width = 7.4 * f32::from(percent.min(100)) / 100.0;
      if width < 0.6 {
          return;
      }
      let fill = Rect::from_min_max(pt(box_rect, 3.6, 6.0), pt(box_rect, 3.6 + width, 10.0));
      painter.rect_filled(fill, CornerRadius::same(1), color);
  }
  ```
  (`pt(rect, x, y)` is the existing grid-to-pixel helper in `icons.rs`.)

`app.rs`:
- Add pure helper:
  ```rust
  fn battery_chip_label(battery: &BatteryUi, available_width: f32, measure: &dyn Fn(&str) -> f32) -> Option<String>
  ```
  Candidate order: full `battery_chip_text(battery)`, then the short text (`format!("{}%", r.percent)` for `Reading`, `"—"` for `Unavailable`), skipping the short candidate when it equals the full text. Chip width for a text is `8.0 + icons::ICON_SIZE + 4.0 + measure(text) + 8.0`; return the first candidate whose width `<= available_width`, else `None`.
- `page_overview`: pass `self.battery.as_ref()` to `overview_hero_card` (sixth argument, after `self.link`).
- `overview_hero_card(ui, width, height, data, link, battery: Option<&BatteryUi>)`:
  - Keep the existing pill position/width maths and painting unchanged.
  - If `battery` is `Some`, compute `eyebrow_right = content.left() + 12.0 + painter.layout_no_wrap("BUTTON MAP".into(), strong(TYPE_CAPTION), TEXT()).size().x`, `available = (pill.left() - SPACE_2 - SPACE_2) - eyebrow_right`, and `label = battery_chip_label(battery, available, &|text| painter.layout_no_wrap(text.to_owned(), strong(TYPE_CAPTION), TEXT()).size().x)`. (One `SPACE_2` is the gap to the pill, the other keeps the chip clear of the eyebrow.)
  - If `Some(label)`: chip height 24, right edge `pill.left() - SPACE_2`, top `content.top()`, width `8 + ICON_SIZE + 4 + text_width + 8`; paint `SURFACE()` fill, 1.0 px `BORDER()` stroke, `RADIUS_CHIP` radius, `StrokeKind::Inside`. Paint the icon with `icons::paint_battery(painter, icon_rect, TEXT_SECONDARY(), battery_fill_percent(battery))` (16 px box, left padding 8, vertically centered). Paint `label` at the icon's right + 4, `Align2::LEFT_CENTER`, `strong(TYPE_CAPTION)`, colour `TEXT()` for `Reading` and `TEXT_MUTED()` for `Unavailable`.
  - If `battery` is `Some` (whether or not the chip fits): set `response = response.on_hover_text(battery_tooltip(battery))` and `response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &format!("{pill_text}. {}", battery_tooltip(battery))))`. Leave the no-battery path as today (no tooltip/widget info).
  - No colour changes, no new interactive control, no layout height changes.

- [x] **Step 4: Run the tests to verify they pass**

Run: `cargo test -p m725-gui --lib` — all pass (including the new chip label test).
Run: `cargo test -p m725-gui` — all GUI test binaries pass.
Run: `cargo check -p m725-gui --all-targets` — clean, no warnings.

- [x] **Step 5: Checkpoint**

Append a Task 3 checkpoint to the ledger with test counts.

---

### Task 4: Demo screenshot, live read-only check, docs and final checks

**Files:**
- Create: `captures/live-receiver-verification/gui-battery-chip-demo.png`, `captures/live-receiver-verification/gui-battery-chip-demo-narrow.png`, `captures/live-receiver-verification/gui-battery-chip-receiver.png`, `captures/live-receiver-verification/gui-battery-battery-cli.log`
- Modify: `docs/phase6-gui.md`, `captures/INDEX.md`, `PRODUCT.md`, `docs/superpowers/plans/2026-12-26-gui-battery-chip-ledger.md`, this plan's checkboxes

**Interfaces:**
- Consumes: built `target/debug/m725-gui.exe` and `target/debug/m725-cli.exe`; the existing demo capture hooks (`M725_GUI_DEMO`, `M725_GUI_SCENARIO=overview`, `M725_GUI_SCREENSHOT`, `M725_GUI_SIZE`, `M725_GUI_DATA_DIR`).

- [x] **Step 1: Run the workspace gates**

Run: `cargo test --workspace` — all pass (record the new total and suite count).
Run: `cargo check --workspace --all-targets` — clean exit 0.
Run: `cargo build -p m725-gui -p m725-cli` — builds the binaries used below.

- [x] **Step 2: Demo screenshots (no hardware)**

Run the demo capture at default size:
```powershell
$env:M725_GUI_DEMO = '1'; $env:M725_GUI_SCENARIO = 'overview'; $env:M725_GUI_DATA_DIR = "$env:TEMP\m725-battery-demo"
$env:M725_GUI_SCREENSHOT = (Join-Path (Get-Location) 'captures\live-receiver-verification\gui-battery-chip-demo.png')
$p = Start-Process -FilePath .\target\debug\m725-gui.exe -PassThru; $null = $p.WaitForExit(20000)
```
Expected: the process exits itself after saving; the screenshot shows the chip left of the pill with `97%`, no overlap with `BUTTON MAP` or the pill. Repeat with `$env:M725_GUI_SIZE = '960x640'` and output `gui-battery-chip-demo-narrow.png`; expected: chip still readable with no overlap (percent-only fallback is acceptable at this width). Clear the `M725_GUI_*` env vars after.

- [x] **Step 3: Live read-only check over the receiver**

Preconditions: mouse awake, receiver attached (charging cable unplugged), original Redragon app and any prior `m725-gui` closed.
1. `.\target\debug\m725-cli.exe battery` → record output (expected `link: 2.4 GHz receiver (PID 0x226F)`, percent + state) in `captures/live-receiver-verification/gui-battery-battery-cli.log`.
2. Launch `target\debug\m725-gui.exe` with `M725_GUI_DATA_DIR=$env:TEMP\m725-live-receiver`; wait ~4 s; capture the window (repositioning as in earlier checks) to `captures/live-receiver-verification/gui-battery-chip-receiver.png`.
3. Inspect: chip is visible left of the pill, shows the same percent as the CLI reading (and matches the CLI's charging state; chip shows `—` only if the poll failed). No Apply, no writes performed.
4. Close the GUI (`CloseMainWindow`, force if still present after 2 s).
5. Verify no `Redragon|m725-gui|m725-cli|USBPcap` process remains and `.impeccable` is absent.

- [x] **Step 4: Update docs and evidence**

- `docs/phase6-gui.md`: in the Overview description add the hero-header battery chip (placement, `98%` / `98% · charging` / `100% · fully charged` / `—`, neutral styling, narrow fallback, read on Refresh/Apply with a failed poll not blocking the load) and a live-check bullet with the new screenshots.
- `captures/INDEX.md`: add rows for `gui-battery-chip-demo.png`, `gui-battery-chip-demo-narrow.png`, `gui-battery-chip-receiver.png`, `gui-battery-battery-cli.log`.
- `PRODUCT.md`: add the GUI battery chip to the capabilities/evidence text where the GUI Overview is described.
- Ledger: Task 4 checkpoint with test totals, screenshot inspection results, CLI vs GUI battery values, cleanup results.
- Tick every checkbox in this plan (`- [x]`), including Task 4 steps once done.

- [x] **Step 5: Final verification**

Run: `cargo test --workspace` and `cargo check --workspace --all-targets` one last time (record totals).
Verify no Redragon/m725-gui/m725-cli/USBPcap process is running and `.impeccable` is absent; mouse left at its current state (no writes this plan).
