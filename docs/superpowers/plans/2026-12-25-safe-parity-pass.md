# Safe Parity Pass Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [x]`) syntax for tracking.

**Goal:** Add the confirmed parity features from the original Redragon screenshots: per-stage DPI sliders, named local profiles, and honest in-app notes for unconfirmed features.

**Architecture:** A new filesystem-only `profile_store` module reuses the v1 backup text format plus a `# profile:` comment. The egui shell in `app.rs` adds the sidebar selector, Backups profiles section, two modals, and a custom painted slider in `widgets.rs`. No protocol crate or HID write path changes.

**Tech Stack:** Rust, `eframe` / `egui` 0.38.1, existing `m725-cli` `Backup` parser, no new dependencies.

**Spec:** `docs/parity-pass-design.md`

## Global Constraints

- Only already-confirmed protocol fields may be edited: DPI 400..=4050 step 50 normally, 50..=12800 step 50 with Experimental controls; no new wire bytes, opcodes, or protocol-crate changes.
- No new dependencies, no live device access, no hardware writes during this pass.
- Profiles are local files only; loading a profile always goes through the existing review dialog and pre-apply backup.
- Workspace is not a git repository: do not run git or commit; each task ends with tests green.
- Keep all existing 152 workspace tests passing; output must stay free of warnings.
- TDD: write the failing test, run it, watch it fail for the right reason, then implement the minimum.
- Existing visual language: dark graphite, one ember accent, calm callouts, no emoji, no new decoration.

## Review Focus

- Profile names with Unicode, surrounding spaces, or names differing only in case: trimmed, accepted/rejected clearly, duplicates refused case-insensitively. Pinned by `validate_profile_name_trims_and_rejects_bad_input`, `save_profile_rejects_duplicate_name_case_insensitively`.
- Two saves in the same second and corrupt/legacy files in the profile folder: no overwrite, newest-first order, unreadable entries flagged and not loadable. Pinned by `save_profile_never_overwrites_same_second_saves`, `list_profiles_flags_unreadable_files`.
- Saving during busy, disconnected, or pending-edit states: Save is gated, and loading with pending edits still asks first. Pinned by `profile_save_requires_snapshot_no_busy_and_no_pending_edits` plus the existing `ConfirmRestore` path.
- A mouse left at an extended DPI (outside 400..=4050) with Experimental controls off: the slider shows the true position, spans the value, and is disabled instead of silently clamping or writing; invalid encodings show no slider. Pinned by `dpi_slider_spec_*`.
- Minimum 960x640 window with long profile names: sidebar selector and profile rows truncate or wrap without overlapping controls. Pinned by the demo screenshot checks in Task 5.

---

### Task 1: Profile store (`profile_store`)

**Files:**
- Create: `crates/m725-gui/src/profile_store.rs`
- Modify: `crates/m725-gui/src/lib.rs` (export `pub mod profile_store;`), `crates/m725-gui/src/backup_store.rs` (make `parse_stamp_key` `pub(crate)`)
- Test: `crates/m725-gui/tests/profile_store.rs`

**Interfaces:**
- Consumes: `m725_cli::Backup::to_text/from_text`, `backup_store::{format_utc_stamp, format_utc_display, summarize_backup, parse_stamp_key, backups_dir}`.
- Produces (exact signatures):
  - `pub const PROFILE_MAX_NAME_CHARS: usize = 40;`
  - `pub fn profiles_dir_under(data_dir: &Path) -> PathBuf` -> `data_dir.join("profiles")`
  - `pub fn profiles_dir() -> PathBuf` (uses `M725_GUI_DATA_DIR/profiles` if set, else `backup_store::data_dir()/profiles`)
  - `pub fn validate_profile_name(raw: &str) -> Result<String, String>`
  - `pub fn profile_text(backup: &Backup, name: &str) -> String` (inserts `# profile: <name>` on its own line after the first header line)
  - `pub fn profile_name_from_text(text: &str) -> Option<String>`
  - `pub struct ProfileEntry { pub path: PathBuf, pub name: String, pub stamp_key: Option<u64>, pub size_bytes: u64, pub readable: bool, pub summary: String }`
  - `pub fn save_profile(dir: &Path, backup: &Backup, raw_name: &str, now: SystemTime) -> Result<ProfileEntry, String>`
  - `pub fn list_profiles(dir: &Path) -> Result<Vec<ProfileEntry>, String>`
  - `pub fn read_profile(path: &Path) -> Result<(Backup, String), String>`
  - `pub fn delete_profile(path: &Path) -> Result<(), String>`

- [x] **Step 1: Write the failing tests** in `crates/m725-gui/tests/profile_store.rs`

Use a `unique_temp_dir(tag: &str) -> PathBuf` helper under `std::env::temp_dir()` with process id + an atomic counter, and a `baseline() -> Backup` helper from `include_str!("../../../captures/live-backup-2026-12-25.txt")`. Cover:

```rust
#[test]
fn validate_profile_name_trims_and_rejects_bad_input() {
    assert_eq!(validate_profile_name("  Gaming  "), Ok("Gaming".to_string()));
    assert_eq!(validate_profile_name(&"x".repeat(40)), Ok("x".repeat(40)));
    assert!(validate_profile_name("").is_err());
    assert!(validate_profile_name("   ").is_err());
    assert!(validate_profile_name(&"x".repeat(41)).is_err());
    assert!(validate_profile_name("Bad\nName").is_err());
    assert!(validate_profile_name("Bad\tName").is_err());
    assert_eq!(validate_profile_name("Préférence 2"), Ok("Préférence 2".to_string()));
}

#[test]
fn profile_text_round_trips_and_stores_name_comment() {
    let base = baseline();
    let text = profile_text(&base, "Gaming");
    assert_eq!(text.lines().nth(1), Some("# profile: Gaming"));
    assert_eq!(Backup::from_text(&text).unwrap(), base);
    assert_eq!(profile_name_from_text(&text), Some("Gaming".to_string()));
    assert_eq!(profile_name_from_text(&base.to_text()), None);
}

#[test]
fn save_profile_writes_file_and_lists_newest_first() { /* "Work" at 1_700_000_000; "Gaming" at 1_700_000_100; filenames profile-20231114-221320Z.txt and profile-20231114-221340Z.txt; list order ["Gaming", "Work"], readable, summaries match summarize_backup; read_profile returns name+backup */ }

#[test]
fn save_profile_never_overwrites_same_second_saves() { /* save "One" and "Two" with the same now, different DPI; both exist, paths differ, both list entries readable; second filename has "-1" suffix */ }

#[test]
fn save_profile_rejects_duplicate_name_case_insensitively() { /* save "Gaming"; save "gaming" and " Gaming " fail; still one file on disk */ }

#[test]
fn list_profiles_flags_unreadable_files() { /* valid profile + "not a profile\n" in a profile-*.txt file; list keeps readable=false entry sorted by stamp; read_profile(unreadable) is Err; a legacy readable backup text without comment gets file-stem name */ }

#[test]
fn delete_profile_removes_only_target() { /* save two, delete one, it is gone and the other remains listed; deleting again is Err */ }

#[test]
fn profiles_dir_under_appends_profiles() {
    assert_eq!(profiles_dir_under(Path::new("data")), Path::new("data").join("profiles"));
}
```

- [x] **Step 2: Run the test and watch it fail**

Run: `cargo test -p m725-gui --test profile_store`
Expected: compile failure because `m725_gui::profile_store` does not exist.

- [x] **Step 3: Implement `profile_store.rs` minimally**

Rules fixed by the spec:
- Name validation: trim; 1..=40 `chars()`; reject `char::is_control()`; messages: `"Enter a profile name."`, `"Profile names are limited to 40 characters."`, `"Profile names cannot contain control characters."`.
- `save_profile`: validate name; `create_dir_all(dir)`; list readable existing profiles and reject duplicates with `eq_ignore_ascii_case` (use `to_lowercase()` for Unicode-safe comparison); build `profile_text`; loop `n in 0..1000` with `profile-{stamp}.txt` then `profile-{stamp}-{n}.txt`; `OpenOptions::create_new(true)`; write; return entry.
- `list_profiles`: missing dir -> `Ok(vec![])`; read `.txt` files; parse for sort key with `parse_stamp_key`; parse entry name via `profile_name_from_text` falling back to file stem; readable when `Backup::from_text` succeeds, summary via `summarize_backup`, otherwise `readable=false` and summary `"Not a valid profile: {e}"`; sort by `stamp_key` descending then name then path.
- `read_profile`: read text; parse `Backup`; name = `profile_name_from_text(&text).unwrap_or_else(|| file_stem)`; errors mention the path.
- `delete_profile`: `fs::remove_file(path)` mapped to `Err("could not delete profile {path:?}: {e}")`.
- Export the module in `lib.rs`; change `parse_stamp_key` visibility to `pub(crate)`.

- [x] **Step 4: Run the test and verify green**

Run: `cargo test -p m725-gui --test profile_store`
Expected: all profile_store tests pass.

---

### Task 2: Profiles in the app (sidebar selector, Backups section, modals)

**Files:**
- Modify: `crates/m725-gui/src/icons.rs` (add `Icon::Trash`), `crates/m725-gui/src/app.rs`, `crates/m725-gui/src/main.rs`
- Test: unit tests in `crates/m725-gui/src/app.rs`

**Interfaces:**
- Consumes: all Task 1 functions; `backup_store::{list_backups, read_backup, save_backup, ...}`; existing `Draft::from_backup(snapshot, backup, label)`, `Modal::{ConfirmRestore, Review}`, `begin_restore`, `push_toast`.
- Produces in `App`:
  - fields `profiles_dir: PathBuf`, `profiles: Vec<ProfileEntry>`, `profiles_error: Option<String>`, `selected_profile: Option<String>`, `profile_name_input: String`
  - `Modal::SaveProfile`, `Modal::ConfirmDeleteProfile { path: PathBuf, name: String }`
  - `Scenario::ProfileSave`, `Scenario::ConfirmDeleteProfile` (parse names `"profile-save"`, `"confirm-delete-profile"`)
  - helpers `fn can_save_profile(has_snapshot: bool, busy: bool, pending: bool) -> bool` and `fn profile_restore_label(name: &str) -> String`
  - methods `reload_profiles`, `open_save_profile`, `confirm_save_profile`, `request_load_profile`, `request_delete_profile`, `begin_restore_profile`, `modal_save_profile`, `modal_confirm_delete_profile`

- [x] **Step 1: Write failing tests in `app.rs`**

```rust
#[test]
fn profile_save_requires_snapshot_no_busy_and_no_pending_edits() {
    assert!(can_save_profile(true, false, false));
    assert!(!can_save_profile(false, false, false));
    assert!(!can_save_profile(true, true, false));
    assert!(!can_save_profile(true, false, true));
}

#[test]
fn profile_restore_label_quotes_name() {
    assert_eq!(profile_restore_label("Gaming"), "Profile \"Gaming\"");
}
```
Update `scenario_names_parse_and_reject_unknown` so `"profile-save"` and `"confirm-delete-profile"` parse and an unknown still returns `None`.

- [x] **Step 2: Run tests and watch them fail**

Run: `cargo test -p m725-gui --lib`
Expected: compile errors for missing helper/variants.

- [x] **Step 3: Implement app state and helpers**

- Initialize fields in `App::new`; call `self.reload_profiles()` next to `reload_backups()`.
- `can_save_profile = has_snapshot && !busy && !pending`.
- `profile_restore_label(name) = format!("Profile \"{name}\"")`.
- `reload_profiles`: `profile_store::list_profiles(&self.profiles_dir)` into `profiles` / `profiles_error`.
- `open_save_profile`: only when `can_save_profile`; clear `profile_name_input` and `modal_error`; open `Modal::SaveProfile`.
- `confirm_save_profile`: take `self.snapshot`; `profile_store::save_profile(&self.profiles_dir, &Backup::from_snapshot(&snapshot), &self.profile_name_input, SystemTime::now())`; on Ok: reload profiles, set `selected_profile = Some(entry.name.clone())`, clear modal/error, toast `CalloutKind::Success`, `"Profile saved"`, `[format!("{} - {}", entry.name, entry.summary)]`; on Err: keep `Modal::SaveProfile` open and set `modal_error`.
- `begin_restore_profile(path, name)`: same checks as `begin_restore`; call `profile_store::read_profile(&path)`; on Ok build `Draft::from_backup(&snapshot, &backup, &profile_restore_label(&name))`, adopt experimental, set `selected_profile = Some(name)`, clear `inline_error`/`modal_error`, open `Modal::Review`; on Err set `modal_error` (when called without a modal, surface as error toast like the existing backup path).
- `request_load_profile(path, name)`: if draft has pending changes open `Modal::ConfirmRestore { path, file_name: profile_restore_label(&name) }`, else call `begin_restore_profile` (toast error when no modal remains).
- `request_delete_profile(path, name)`: open `Modal::ConfirmDeleteProfile { path, name }` with cleared error.
- Clear `selected_profile = None` when a refresh adopts a snapshot, when an apply succeeds, and on Discard in the action bar.

- [x] **Step 4: Implement UI**

- **Sidebar**, after the brand block and before the nav items: add `ui.add_space(14.0);` a small `PROFILE` section header (11.5 muted, letter-spaced like existing section headers), then a horizontal row: `egui::ComboBox::from_id_salt("profile-selector")` with selected text `selected_profile.clone().unwrap_or_else(|| "Select a profile".into())`, width `ui.available_width() - 36.0`, listing readable profiles by name (newest first) and calling `request_load_profile` on click; beside it a `widgets::icon_button(ui, Icon::Plus, can_save)` with hover text `"Save current mouse state as a profile"` calling `open_save_profile`. When no readable profiles exist, the combo shows `"No profiles yet"` with one disabled line explaining the `+` button. Incomplete/unreadable profile rows do not appear in the selector.
- **Backups page**: after the existing top callout and backup-folder row, insert a profiles section before `SAVED BACKUPS`: a row with `widgets::section_header(ui, "PROFILES", Some("Named local snapshots - newest first"))` on the left and a `secondary_button(ui, "Save profile...", Some(Icon::Plus), can_save)` on the right (use the same `can_save_profile` gate and tooltip `"Apply or discard pending changes first."` when pending). Below it:
  - empty: one `row_frame()` with `"No profiles yet"` (13.5 strong) and wrapped copy `"Save the last state read from the mouse as a named profile. It appears in the sidebar for quick loading."`;
  - entries: `row_frame_with(if entry.readable { BORDER } else { error border })`, right-to-left `Load` (`Restore` icon, disabled when unreadable or busy) and `Delete` (`Icon::Trash`, secondary, disabled while busy), then text block: name 14 strong, summary 13 (error colour if unreadable), meta `"{Saved time} - {size}"` using `format_stamp_key_display(entry.stamp_key)` or `"Unknown time"` and `format_size`; unreadable rows show `Unreadable` chip instead of Load. `Load` calls `request_load_profile`, `Delete` calls `request_delete_profile`.
  - Keep the existing backups list unchanged below.
- **`Modal::SaveProfile`** in `modals()` (default 480 width): title `"Save profile"`; intro copy `"Save the last state read from the mouse as a named profile. Loading a profile opens the Review dialog before anything is written."`; label `"Profile name"`; `egui::TextEdit::singleline(&mut self.profile_name_input).hint_text("e.g. Gaming").desired_width(f32::INFINITY)` inside a dark frame/scope matching other inputs; Enter in the field (lost focus with Enter pressed) or `primary_button("Save profile", Some(Icon::Save), !busy)` calls `confirm_save_profile`; `secondary_button("Cancel", None, !busy)` closes; error callout when `modal_error` is set. Add a close icon button in the header like the review modal.
- **`Modal::ConfirmDeleteProfile`**: title `"Delete profile?"`; show quoted profile name; body `"This removes the saved profile file only. The mouse state is not changed."`; error callout if any; buttons `secondary_button("Delete profile", Some(Icon::Trash), !busy)` and `"Cancel"`. On confirm call `profile_store::delete_profile(&path)`; Ok -> reload profiles, clear `selected_profile` if it equals the deleted name, close modal, success toast `"Profile deleted"` / `"Removed {name}. The mouse was not changed."`; Err -> keep modal open, set `modal_error`.
- **Modals plumbing**: extend `modals()` match and width rule; when a modal action changes/clears `self.modal`, return early as existing code does.
- **`begin_restore` copy** stays compatible: because profile loads pass `Profile "Name"` as `file_name`, the existing review intro and confirm modal read naturally.

- [x] **Step 5: Seed demo fixtures and scenarios**

- In `main.rs::seed_demo_backups`, also create `profile_store::profiles_dir()` and write two profile files at fixed stamps using `profile_store::profile_text`:
  - `profile-20261224-190000Z.txt` named `"Work"` with `older` (1,000 Hz, Dpi1 800, teal Dpi3);
  - `profile-20261225-091500Z.txt` named `"Gaming"` with `baseline`.
- `Scenario::Backups`: after setting page, set `selected_profile` to the first readable profile name if any.
- `Scenario::ProfileSave`: page Backups, select first readable profile, prefill `profile_name_input = "Weekend"`, open `Modal::SaveProfile`.
- `Scenario::ConfirmDeleteProfile`: page Backups, first readable profile -> open `Modal::ConfirmDeleteProfile`.

- [x] **Step 6: Run tests**

Run: `cargo test -p m725-gui`
Expected: all pass, no warnings.

---

### Task 3: DPI step slider

**Files:**
- Modify: `crates/m725-gui/src/widgets.rs`, `crates/m725-gui/src/app.rs`
- Tests: unit tests in `widgets.rs` and `app.rs`

**Interfaces:**
- Produces:
  - in `widgets.rs`: `pub fn step_slider(ui: &mut Ui, value: &mut u32, min: u32, max: u32, step: u32, enabled: bool, label: &str) -> Response`
  - private `fn snap_slider_value(x: f32, left: f32, right: f32, min: u32, max: u32, step: u32) -> u32`
  - in `app.rs`: `fn dpi_slider_spec(dpi: Option<u32>, experimental: bool) -> Option<(u32, u32, bool)>`

- [x] **Step 1: Write failing tests**

In `widgets.rs`:

```rust
#[test]
fn slider_snaps_to_step_and_clamps() {
    assert_eq!(snap_slider_value(-5.0, 0.0, 100.0, 400, 500, 50), 400);
    assert_eq!(snap_slider_value(150.0, 0.0, 100.0, 400, 500, 50), 500);
    assert_eq!(snap_slider_value(10.0, 0.0, 100.0, 400, 500, 50), 400);
    assert_eq!(snap_slider_value(40.0, 0.0, 100.0, 400, 500, 50), 450);
    assert_eq!(snap_slider_value(50.0, 0.0, 100.0, 400, 500, 50), 450);
    assert_eq!(snap_slider_value(100.0, 0.0, 100.0, 400, 500, 50), 500);
}
```

In `app.rs`:

```rust
#[test]
fn dpi_slider_spec_follows_confirmed_or_experimental_range() {
    assert_eq!(dpi_slider_spec(None, false), None);
    assert_eq!(dpi_slider_spec(Some(800), false), Some((400, 4050, true)));
    assert_eq!(dpi_slider_spec(Some(800), true), Some((50, 12800, true)));
    assert_eq!(dpi_slider_spec(Some(12800), false), Some((400, 12800, false)));
    assert_eq!(dpi_slider_spec(Some(350), false), Some((350, 4050, false)));
}
```

- [x] **Step 2: Run tests and watch them fail**

Run: `cargo test -p m725-gui --lib`
Expected: missing `snap_slider_value`, `step_slider`, `dpi_slider_spec`.

- [x] **Step 3: Implement `step_slider`**

- `snap_slider_value`: clamp `x` between `left` and `right`; `steps = (max - min) / step`; `idx = (((x - left) / (right - left)).clamp(0.0, 1.0) * steps as f32).round() as u32`; return `(min + idx * step).min(max)`.
- `step_slider`: allocate `vec2(ui.available_width(), 22.0)` with `Sense::click_and_drag()` when enabled else hover. Geometry: 7 px inset each side, track 4 px high, handle radius 7. `value` clamped into `min..=max`; pointer positions go through `snap_slider_value`; update value and `mark_changed` when different.
- Paint: full rail `BG`; elapsed rail left-to-handle `ACCENT` (disabled: rail `SURFACE_ACTIVE`, elapsed `BORDER_STRONG`); handle circle fill `ACCENT_HOVER` when hovered/dragged else `ACCENT` with 2 px `SURFACE` stroke (disabled: fill `SURFACE_ACTIVE`, stroke `BORDER_STRONG`); focused state adds a 1.5 px `ACCENT_HOVER` ring; no numeric text.
- Keyboard while focused and enabled: Left/Down subtract `step`, Right/Up add `step` (clamped), Home -> `min`, End -> `max`; click requests focus.
- Cursor: `CursorIcon::ResizeHorizontal`; `response.widget_info(|| WidgetInfo::slider(enabled, value as f64, label))` with the final value.

- [x] **Step 4: Integrate into the DPI page**

- Implement `dpi_slider_spec` exactly as tested (experimental -> full formula range enabled; confirmed value -> confirmed range enabled; off-range value with experimental off -> span from `min(min, current)` to `max(max, current)` disabled; `None` -> none).
- In `page_presets`, inside each stage card after the top line and before the LED line, add an 8 px space and a row indented 44 px. Read `preset.dpi`; when `dpi_slider_spec(preset.dpi, experimental)` returns `Some((min, max, enabled))`, call `widgets::step_slider(ui, &mut value, min, max, DPI_STEP, enabled, &format!("{title} DPI"))`. On change call `note_result(draft.set_preset_dpi(index, value), inline_error)`; on a disabled slider hover text `"Outside the confirmed range - enable Experimental controls to change it with the slider."`.
- The slider lives inside the existing `ui.add_enabled_ui(!busy, ...)` block so it disables with the worker busy.

- [x] **Step 5: Run tests**

Run: `cargo test -p m725-gui`
Expected: all pass, no warnings.

---

### Task 4: Honest "not available in this build" notes

**Files:**
- Modify: `crates/m725-gui/src/app.rs`

**Interfaces:**
- Consumes: `widgets::callout`, `CalloutKind::Info`.

- [x] **Step 1: Update Performance page copy**

Replace the existing `"Only two rates are implemented"` info callout in `page_performance` with an info callout titled `"Not available in this build"` whose body reads:

`"The original app also offers 250 Hz and 125 Hz polling, Debounce (6/8/12 ms), Bluetooth Level 1/2 sleep and 2.4G Level 1/2 sleep. Their byte encoding in the settings block has not been confirmed by a live change capture, so this app neither reads nor writes them."`

Keep the two select rows (500 Hz, 1,000 Hz) unchanged.

- [x] **Step 2: Add the Buttons page note**

At the end of `page_buttons` (after the existing helper sentence and its 12 px wrap note), add an info callout titled `"Not available in this build"` with body:

`"The original app also offers fire key, standard keyboard keys, multimedia keys, system functions, macros and Office keys. Their wire codes were never observed in a capture, so they are not offered here; unknown factory codes stay preserved and read-only."`

- [x] **Step 3: Build and test**

Run: `cargo test -p m725-gui`
Expected: existing tests pass, no warnings.

---

### Task 5: Demo visual verification, docs, release build

**Files:**
- Modify: `docs/phase6-gui.md`, `PRODUCT.md`
- Read screenshots from `C:\Users\mayzen\AppData\Local\Temp\opencode\m725-shots\`

- [x] **Step 1: Run the workspace tests**

Run: `cargo test --workspace`
Expected: all tests pass (old 152 + new profile/slider tests), no warnings.

- [x] **Step 2: Select and inspect the new profile-store test count**

Run: `cargo test -p m725-gui -- --list`
Expected: confirms the new tests are registered; record the new total in the docs.

- [x] **Step 3: Build release**

Run: `cargo build --workspace --release`
Expected: success, no warnings.

- [x] **Step 4: Capture demo screenshots at 1120x780 and 960x640**

With `M725_GUI_DEMO=1`, a temp `M725_GUI_DATA_DIR`, `M725_GUI_SEED_DEMO_BACKUPS=1`, use `M725_GUI_SCENARIO` + `M725_GUI_SCREENSHOT` (and `M725_GUI_SIZE=960x640` for the min set):
- `presets-dirty` (side-by-side after adding slider), `presets` (slider at rest), `experimental` (full-range slider), `performance` (note), `buttons` (note), `backups` (profiles section + backups list), `profile-save` (save modal), `confirm-delete-profile` (delete modal), `review-restore` (unchanged restore flow), `toast` and `error` spot checks.
- Run both the debug and release binary for at least `backups` and `profile-save`.
- Open each captured PNG with the image reader and inspect: slider handle/track at 400, 4,000, 12,800 and experimental views; sidebar selector not crowding the nav; long profile modal field fits; row buttons do not overlap text; 960x640 layouts have no clipped controls; existing pages unchanged.

- [x] **Step 5: Fix anything found (with a new failing test first if logic changed) and re-run the affected checks**

- [x] **Step 6: Update docs**

- Append a "Parity pass" subsection to `docs/phase6-gui.md`: sliders, local profiles (storage location, file format, name rules, save/load/delete flows), the two notes, new scenarios `profile-save` / `confirm-delete-profile`, updated test counts, verification results, and remaining unsupported features.
- Update `PRODUCT.md` capabilities/evidence to mention local named profiles, DPI sliders, and that unconfirmed original-app features (250/125 Hz, debounce, sleep levels, extra button categories, macros) are explicitly not read or written; note the follow-up capture plan.
- Write `docs/phase7-capture-plan.md` with the passive capture steps for the follow-up: original app changes 250/125 Hz one at a time, debounce options, each sleep level, then one key from each button category, stopping between changes with a note of frame/opcode deltas to confirm before implementation. (Plan only, no execution in this pass.)

- [x] **Step 7: Final checks**

Run: `cargo test --workspace` and `cargo build --workspace --release` again after docs/fixes.
Expected: all green, no warnings; confirm no new dependency was added to `Cargo.toml` / lockfile changes beyond none.
