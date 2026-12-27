# Phase 6 - Native configuration GUI (`m725-gui`)

Status: **implementation, unit tests, demo-data visual checks and live GUI
verification complete (2026-12-26).**
Phase 6 base was 2026-12-25; the Phase 7 confirmed features are appended at
the end of this document (2026-12-26). Later on 2026-12-26 the GUI moved to
direct Apply/Restore, manual-only backups with Delete, and no Experimental
opt-in; see "Current GUI behaviour (2026-12-26 revision)" immediately below.
Later still on 2026-12-26 that revision gained factory default labels on the
DPI presets, page/app Restore defaults actions, a GUI DPI cap of 10,000 and
the removal of the "About" and macros callouts. It was then redesigned in
place with the Precision Instrument visual system, briefly made dark and
bold, and finally polished into a **premium dark-graphite and brushed-silver**
system at the user's request: Dark is the default appearance with a pinned
`#101113` ground, `#181A1D` panels, `#202327` cards, `#34383D` hairline
borders, `#E5E7EB` ink and `#BFC4CC` / `#D4D8DE` silver accent, brushed-silver
gradients on primary actions and active navigation, a cool satin Light theme,
24/14/12px type in two weights, 16px icons at one 1.6px stroke, the 4/8/12/16/
24/32 spacing grid and barely-visible grain; Light and System remain in the
sidebar switch. Light/dark demo captures and before/after composites
(`captures/silver/polish/`, 30 baseline captures, 34 final captures and 10 pairs)
were regenerated at 960x640 for both themes at 100% scaling with no clipping or
overlap, and the 17 light/dark composites in `captures/silver/` were refreshed
at 960x640. Follow-up polish at the user's request removed the blue
"Backups are manual" info callout, the warm stale button-map warning callout,
the coloured LED rails on the DPI stage cards and the blue/amber rails on
profile and manual-backup entries; info and warning notes now use the neutral
graphite/silver treatment. A final dashboard pass added a read-only **Overview**
landing page (six sidebar items: Overview, DPI presets, Performance, Buttons,
Backups and About; painted mouse hero with six numbered button
callouts, Active stage and Polling cards, Button map and Saved state link cards)
and reduced applied confirmation toasts to a compact one-row `Applied` status
with full worker notes in the hover tooltip.
That section supersedes any older wording about a review modal, automatic
pre-apply backups, or Experimental controls; the historical records further
down are kept as written for the live sessions they describe. The GUI has been exercised end to end
with the in-memory demo source built from the real baseline capture
(`captures/live-backup-2026-12-25.txt`), at both the default window size
(1120x780) and the minimum size (960x640). After separate explicit approval it
was also run against the physical wired mouse: a live read, edit, review,
apply and revert session was performed on 2026-12-26 (evidence under
`captures/live-phase7-gui/`; see "Live GUI session" below). All decisions and
limits below still hold.

Implementation source: `PROTOCOL.md` and the existing workspace crates. No
decompiled code was copied.

## Stack and dependency footprint

- Library: `eframe` / `egui` **0.38.1**, with `default-features = false` and
  only `glow`, `default_fonts`, `accesskit`, `clipboard`, `wayland`, `x11`.
  Direct `egui = "0.38.1"` dependency for the same version in the tree.
- `image = "0.25.10"` with only the `png` feature, used by the developer
  screenshot hook. Nothing else from `image` is compiled.
- One new workspace crate member, `m725-gui` (`crates/m725-gui`), with a
  library (testable logic) and a binary (`m725-gui`).
- No mandatory installer (the app is a single exe; an optional per-user
  `setup.exe` is built from `crates/m725-setup`), no service, no webview, no
  system font bundling beyond loading installed Segoe UI / Consolas (or Linux
  fallbacks) at runtime.

Built on 2026-12-25 (Windows). All dependencies were already cached or in
the lockfile except the direct `image` PNG encoder, which was cached.

## Module layout

| Module (`crates/m725-gui/src/`) | Role |
|---|---|
| `model.rs` | `Draft`: base snapshot + target settings/key map, validation (no Experimental gating), forced key-map rewrite on restore, factory-default constants and `restore_*_defaults` helpers, GUI DPI cap 10,000, `review()` change lines/warnings/byte diffs, plain display formatters, macro assignment/deletion/renumbering (`set_macro_assignment`, `macro_usage`, `apply_macro_deleted`), `plan_macro_upload` rules, library-aware labels and `macro_payload_changed`. Pure, no egui. |
| `macro_store.rs` | Local macro library (`%LOCALAPPDATA%\M725Control\macros\macros.json`, `M725_GUI_DATA_DIR` override): atomic save, load/corrupt handling, name rules (1-10 chars, duplicates refused), unique import names, `.mac` export (`exports/macros`) and import, step-count labels. Filesystem only; no device access. |
| `backup_store.rs` | v1 backup files (`backup-…` manual only), collision-safe `create_new` writes, parsing via `m725_cli::Backup`, listing newest-first with unreadable files flagged, single-file `delete_backup`, per-user data/backup dirs, entry metadata helpers (legacy `pre-apply-…` files list as plain backups). |
| `profile_store.rs` | Named local profiles: same v1 backup text plus a `# profile: <name>` comment, name validation (trimmed, 1-40 chars, no control characters), case-insensitive duplicate refusal, collision-safe `profile-*.txt` writes, listing newest-first with unreadable files flagged, read/delete helpers. Filesystem only; no device access. |
| `worker.rs` | Device thread boundary: `Command::{Refresh, Apply}`, `Event::{Busy, Refreshed, Applied}`, `SessionSource`/`DeviceSession` (with `upload_macros`), real `HidSource`, `process_command`, apply/read-back verification, macro upload before settings and key map when `ApplyRequest.macro_upload` is set, stale key-map acknowledgement, `snapshot_after_apply` fallback. |
| `demo.rs` | In-memory `DemoSource` (embedded real baseline capture, sticky stale key-map read-back) and `DemoSource::missing()` for the disconnected state. |
| `theme.rs` | Dark-first theme system: pinned graphite palette (default, `#101113` ground / `#181A1D` panels / `#202327` cards / `#34383D` borders / `#E5E7EB` ink / `#BFC4CC` accent / `#D4D8DE` highlight) + cool satin light palette, shared brushed-silver action ramp, WCAG contrast helpers, 4/8/12/16/24/32 spacing, 24/14/12 type and 8/10/12/16 radius tokens, static Segoe UI semibold/regular + true mono font setup, ~3% grain, egui visuals/scrollbar styling, theme preference persistence (default Dark), `accent_for`. |
| `icons.rs` | Hand-painted 16-grid vector glyphs (no emoji, no icon font), every UI icon at 16px with one fixed 1.6px stroke. |
| `widgets.rs` | Shared painted controls: 40px buttons (primary brushed-silver/secondary/ghost/icon), toggle, theme switch, chips/stamps, callouts, section headers, select rows, step slider (click/drag/keyboard, snapped to a step, AccessKit slider), card/entry frames, input/popup styling helpers, hairline. Disabled state follows `ui.add_enabled_ui`. |
| `app.rs` | The `eframe::App` shell: state machine, pages (including the Macros page with library list, step editor and in-window recorder modal), button Macro group and inline macro timing, confirm modals (write, delete profile, delete backup, discard pending edits, delete/export/import macro, unsaved macro editor), action bar with direct Apply, toasts, worker event handling, developer screenshot/scenario automation. |
| `main.rs` | Source selection (real HID vs demo), window options, worker spawn, developer demo-backup and demo-profile fixture. |

Tests (`crates/m725-gui/tests/` plus unit tests in `app.rs` / `widgets.rs` / `main.rs`):
model 22, backup store 7, profile store 8, worker 9, demo 2, theme 17, lib unit 24
(includes `widgets.rs` slider snapping and the `app.rs` profile, Performance,
Buttons, Overview, compact-toast and reset-scope helpers), bin unit 2 =
**91 tests** in `m725-gui`; **226** in the workspace after the current GUI
revision and graphite/silver polish (`cargo test --workspace`, 0 failed, no
warnings; `m725-cli` 37, `m725-device` 25, `m725-protocol` 73; the Phase 7
snapshot was 65 / 200).

## Current GUI behaviour (2026-12-26 revision)

This revision changed only the `m725-gui` crate; `m725-cli` keeps its
`--experimental` flags and `m725-protocol` keeps its evidence metadata.

- **Direct Apply**: the action bar button is labelled "Apply". Clicking it
  sends the pending draft changes straight to the worker with no review
  modal. The bar still shows the pending-change count and the "Restore" chip;
  Discard still returns to the last known device state. A failed apply now
  pushes an "Apply failed" error toast instead of leaving a dialog open.
- **Overview dashboard (read-only, default landing page)**: the sidebar has
  six items — Overview (home icon), DPI presets, Performance, Buttons, Backups
  and About (info icon) — and Overview is selected on launch. Its header carries only
  "Read from mouse" (no Restore defaults button or reset path).
  The 388 × 236px hero card shows six numbered callouts (Left, Middle, Right,
  Forward, Back, DPI) with the current draft action labels (macro references
  are resolved against the local macro library: `Macro <name> · <release>`,
  or `Macro #<n> <release> (not in library)` when missing), a `Mouse connected`
  pill and a painted top-down mouse with numbered silver badges and an
  active-stage LED strip. Left of the connection pill sits a read-only
  **battery chip** (updated 2026-12-27: 32px chip height, `SURFACE()` fill with
  a `BORDER_STRONG()` outline, a 22px `Icon::Battery` at 2.0px stroke with an
  inset fill bar proportional to the percent, strong 14px `98%`, and a charge
  accent on the fill/bolt — error at ≤15%, warning at ≤30%, success
  otherwise; appends ` · charging` or ` · fully charged` for those power
  states). The 22px glyph is the one status-glyph exception to the 16px UI
  icon token. If the `op1A` poll fails the chip shows `—` in muted
  text and the chip tooltip/accessible label explains why; the settings still
  load. The chip updates on startup, `Read from mouse` and after Apply (no
  timer), falls back to percent-only and then hides on narrow widths instead
  of colliding with `BUTTON MAP` — a compact charging chip swaps the battery
  glyph for a 22px bolt so the state stays visible. The hover tooltip appears
  only over the chip; the hero card's accessible label always carries
  `Battery 98%, charging` / `Battery 98%, not charging` /
  `Battery 100%, fully charged`. Two right-column cards (252px wide, 110px tall) show
  Active stage (DPI, LED dot, `DpiN · #hex`) and Polling (`N Hz`, debounce),
  linking to DPI presets and Performance. Two bottom 320 × 88px cards show
  Button map (assigned primary buttons) and Saved state (readable backup and
  profile counts), linking to Buttons and Backups. Cards support hover,
  pressed, focus-ring and Enter/Space activation and expose button accessible
  names. Overview never carries a pending badge and stages nothing itself.
- **Single-word applied confirmation**: a completed Apply shows a single-row
  bottom-right toast containing only a 16px success/warning icon, strong
  `Applied` and the 40px close button — no stamp, accent rails, report
  paragraph or extra line. The accent is success unless the worker warnings
  include a note other than the benign write-template read-back note. Every
  worker note (the success summary and each full warning) is available in the
  hover tooltip on the toast. Other toasts (profile/backup saved or deleted,
  defaults staged, errors) keep their existing layout.
- **No Experimental toggle**: the sidebar switch and all Experimental/live
  tests chips, suffixes, disabled choices and warning text are gone. The DPI
  slider always spans 50..=10,000; the per-stage LED colour picker is always
  shown; sleep menus list every original option with plain "N min" labels;
  every offered button action is enabled with its plain display label
  (`Right click`, `Back`, `Play/Pause`, ...). The chooser lists Fire and
  Keyboard once each (`Fire`, `Keyboard`); the row's own selected text still
  shows the full action (`Fire 25 ms / 4 keys`, `Keyboard Ctrl + Shift + Z`,
  `Keyboard Win + A`, ...), and choosing either single entry switches the row
  to that kind — keeping its existing timing/key when it already is one,
  otherwise starting from `Fire 50 ms / 2 keys` or `Keyboard A`. The Office
  Key group lists all 11 original functions in the original app's order
  (`Open`, `New`, `Undo`, `Save`, `Copy`, `Cut`, `Paste`, `Find`,
  `Select All`, `Zoom Out`, `Zoom In`). Inline Fire and keyboard editors
  appear whenever the row's current action is Fire/Keyboard and the worker is
  not busy.
  Unknown factory/macro codes stay preserved read-only and values outside the
  lists stay rejected.
- **Manual backups only**: apply and restore never create a backup. "Save
  backup now" writes `backup-YYYYMMDD-HHMMSSZ.txt` (with `-1`, `-2` ...
  collision suffixes). The Backups page callout reads "Backups are manual";
  the empty state reads "BACKUPS · EMPTY". Rows show a MANUAL stamp for
  `backup-*` files and a plain FILE stamp for everything else, including
  legacy `pre-apply-*` files from older builds, which remain listed as
  ordinary backups.
- **Restore / Load write immediately**: Backups rows have "Restore" and
  "Delete" buttons; Profile rows have "Load" and "Delete". Restore/Load build
  the draft and send the write immediately. When pending edits exist, the
  existing `ConfirmRestore` modal opens instead, now titled "Write this
  backup/profile to the mouse?" with a "Write to mouse" button and copy
  stating that the write happens immediately and replaces the pending edits.
  Deleting a backup opens `ConfirmDeleteBackup` ("Delete backup?") which
  removes only that file (the mouse is not changed) and toasts "Backup
  deleted"; deleting a profile keeps its existing confirmation.
- **Scenarios**: `review` and `review-restore` were removed; the former
  `experimental` scenario is now `presets-extended` (the old name still
  parses as an alias), which sets Dpi1 to the 10,000 DPI maximum and Dpi3's
  LED to `[255, 60, 0]`; `confirm-delete-backup` is new. `overview` selects
  the read-only Overview page; `toast` shows the warning-accent single-word
  applied toast (stale button-map note in the tooltip) and `toast-success` the
  success-accent one.
  Valid scenarios: `overview`, `presets`, `presets-dirty`, `presets-extended`,
  `buttons`, `buttons-extended`, `performance`, `performance-dirty`,
  `backups`, `toast`, `toast-success`, `confirm-read`, `confirm-restore`,
  `profile-save`, `confirm-delete-profile`, `confirm-delete-backup`, `error`.
- **Persistence**: `BackupKind` and `save_backup`'s kind argument were
  removed; `delete_backup(path)` was added. `Draft` dropped its experimental
  field and methods (`set_experimental`, `pending_experimental`,
  `experimental_on`, `experimental_changes`).
- **Factory defaults shown and restored**: every Active-stage card shows its
  factory DPI under the readout (`Default 400`, `Default 800`, `Default 1,600`,
  `Default 2,400`, `Default 4,000`) and every stage card shows
  `Default N DPI` beside the stage name. The factory baseline is
  `DEFAULT_PRESET_DPIS`/`DEFAULT_PRESET_RGBS` (400/800/1,600/2,400/4,000 DPI;
  red, blue, green, cyan, purple; all enabled; Dpi3 active),
  `DEFAULT_POLLING` 500 Hz, `DEFAULT_DEBOUNCE` 8 ms, `DEFAULT_SLEEP_MINUTES`
  3/10/3/10 and `DEFAULT_KEYMAP_CODES` (the original eight records, records
  8-41 empty). `Draft::restore_preset_defaults`,
  `restore_performance_defaults`, `restore_button_defaults` and
  `restore_all_defaults` only change the target blocks, so defaults are
  pending edits until Apply; Discard still returns to the last read state.
  The second DPI u16 and all other bytes stay as read.
- **10,000 DPI cap (GUI only)**: `Draft::set_preset_dpi` rejects multiples of
  50 above 10,000 (`GUI_DPI_MAX`); the plus button, DragValue, stage slider
  and caption (`50 DPI steps · 50–10,000 range`) all stop at 10,000. A value
  read above 10,000 is shown truthfully and its minus button moves it to
  10,000. `m725-protocol` and `m725-cli` still encode/decode up to 12,800.
- **Restore defaults buttons**: each editing page's `Restore defaults` button
  (ghost, 40px, `Icon::Restore`) sits in the page footer at the bottom of the
  scroll content, above the colophon: a hairline, then the button left-aligned
  with the muted caption `Stages page defaults · nothing is written until
  Apply` on the right, then the product/version colophon. The title row keeps
  only `Read from mouse`. DPI presets, Performance and Buttons reset only their
  own page; Backups has no fields of its own and stages the whole mouse's
  defaults with a "Defaults staged" toast. Overview (read-only) and About
  (static) have no page reset button or reset path. A `Restore app defaults`
  button sits directly above the Light/Dark/System switch in the sidebar
  footer: it stages all mouse defaults, returns the theme to **Dark** (the app
  default) immediately, toasts "App defaults staged", and never touches saved
  profiles or backup files. Both reset buttons are disabled while busy or when
  no mouse snapshot is loaded.
- **Visual system — graphite & brushed silver (Precision Instrument, polished)**:
  Dark is the default appearance (`ThemeMode::default()` and missing/unknown
  settings fall back to Dark; Light and System remain selectable and
  `M725_GUI_THEME` overrides for captures). The palette is pinned in
  `theme.rs`: Dark `bg #101113`, `bg_top #131518`, `bg_bottom #0D0E10`,
  `panel`/sidebar `#181A1D`, `card #202327`, `surface #1B1D21`, hover
  `#282B30`, active `#141619`, selected `#22272D`, code/track `#141619`,
  `border #34383D`, `border_strong #7A818C`, `text #E5E7EB`,
  `text_secondary #92979F`, `text_muted #8C929B`, `text_disabled #6B727C`,
  `accent #BFC4CC`, `accent_hover`/`accent_ink #D4D8DE`, `accent_soft #242930`,
  `accent_border #7E8590`, `on_accent #141518`, white 8% top highlight, status
  colours `success #8FD0AC`, `warning #DCB36C`, `error #E79A93`,
  `steel #91BED3`. Light is a cool satin theme: `bg #EDEFF2`, `panel #F2F3F6`,
  `card #FFFFFF`, `surface #ECEEF1`, hover `#E3E6EA`, selected `#DDE2E8`,
  `border #CDD1D8`, `text #181A1D`, `text_secondary #4D535C`,
  `text_muted #555C66`, `accent #5C6470`, `accent_hover #4A525D`,
  `accent_ink #3F4650`, `accent_soft #DDE2E8`, white 92% highlight. Both
  themes share the brushed-silver action ramp (`#D4D8DE → #BFC4CC`, ink
  `#141518`, hover `#DEE1E6 → #CDD2D9`, active `#C6CBD2 → #A9AFB8`) used for
  primary buttons, the active theme-switch segment, toggles, slider thumbs and
  the active sidebar item. Grain is barely visible, not zero: white at alpha 8
  (~3%) in Dark and black at alpha 7 (~2%) in Light.
  Typography uses three sizes (24 page/modal titles and stage values, 14 body,
  12 captions/eyebrows) and two weights: semibold (`seguisb.ttf`) for display
  and strong labels, regular (`segoeui.ttf`) for body, plus true monospace
  (Cascadia Mono, falling back to Consolas/DejaVu Sans Mono) for DPI values,
  hex codes, eyebrows, indices, paths and status microcopy. Every UI icon is
  painted in a fixed 16px box with one 1.6px stroke. Controls (buttons, inputs,
  dropdowns, colour wells, theme switch) share the 40px height; corners are
  8/10/12/16 (chip, button, card, modal); spacing uses only 4/8/12/16/24/32;
  cards and entries use equal 16px (or 12/16px) padding and thin 1px borders.
  The sidebar is 256px wide, the centered content column caps at 820px with
  24px outer gutters. Shadows stay low-alpha and soft focus rings replace the
  old 2-4px rails/rules. The demo indicator is a slim mono
  `DEMO · NO HARDWARE` stamp under the brand with the full sentence in its
  tooltip.
- **Callouts removed**: the `About DPI and LED colours`, `About sleep timer
  options`, `Macros and other original functions are not offered`,
  `Backups are manual` info and stale button-map warning callouts are gone.
  The short Buttons note and error callouts remain. Info and warning toasts
  use the neutral silver treatment; only success and error keep a status
  colour.

## Behaviour

### Launch and connection state

- Startup immediately sends one read-only `Refresh` (read settings, key map,
  descriptor). Nothing is written on launch.
- While reading, the content area shows a spinner and the sidebar status dot
  reads "Talking to the mouse…".
- If the mouse is not found (or the read fails before any snapshot exists),
  the content area shows a single "Mouse not connected" panel with the real
  error text, three checks (wired USB only, original Redragon app closed,
  wake the mouse) and "Try again". The rest of the app stays empty, the
  action bar is disabled. A sidebar note makes clear when demo data is in use.
- If a later refresh fails while old state is loaded, the old data stays on
  screen under an error callout; nothing is discarded. A refresh only
  replaces pending edits after an explicit "Read from mouse?" confirmation
  showing how many pending changes will be discarded.

### Pages and experimental gating

The sidebar lists DPI presets, Performance, Buttons, Backups and About.
Badges show pending edits per page: stage fields and the active stage belong
to DPI presets, polling, debounce and sleep timers belong to Performance, and
key-map edits belong to Buttons. Overview and About never carry a badge.

- **About**: a static page (`About` / `Version and credits.`) with no device
  actions and no snapshot requirement: it renders while loading, disconnected
  or after a failed read, and skips the connection-error callout and page
  colophon. The body is a two-card row that fills the centered column: a wider
  app identity card on the left (56px approved logo tile with a soft silver halo,
  `M725 Control`, `Redragon M725-LIT`, a `v0.1.0` chip, the description
  paragraph, hairline and the note `Independent, unofficial tool. Not
  affiliated with or endorsed by Redragon.`) and a developer spotlight card on
  the right (34% width clamped to 232-300px, same measured height, 16px hero
  radius). The spotlight centres an 88px brushed-silver medallion holding
  mayzen's circular portrait (the full supplied photo, scaled down with no crop
  or zoom, painted at 76px inside the 6px silver rim from the embedded
  `crates/m725-gui/assets/mayzen-portrait.png`; the `M` monogram remains only
  as a load-failure fallback), a slowly breathing radial halo and an 80° orbit
  arc, then `DEVELOPER` with the silver tick, `mayzen` at 24px and `Developer
  of M725 Control`. Hovering the cards brightens borders/halos over the shared 150ms
  ease-out settle; the developer halo also drifts a few pixels toward the
  pointer. Only About runs an ambient loop (6s halo breath, 14°/s orbit) and
  schedules 40ms repaints; `M725_GUI_REDUCED_MOTION=1` freezes it and makes
  transitions immediate. The version in About, the sidebar bottom line and
  every page colophon comes from the same `APP_VERSION` constant derived at
  compile time from `Cargo.toml` (replacing the earlier hardcoded `v0.1`).

- **DPI presets**
  - "Active stage" row of five stage buttons (Dpi1..Dpi5).
  - Five stage rows: enable toggle, name, Active / Modified chips, DPI
    stepper (− / value / +, 50 DPI steps), a "was …" hint when changed,
    and the LED colour line.
  - Each stage row also has a DPI step slider under the stepper: 400-4,050
    in 50 DPI steps normally, 50-12,800 with Experimental controls on. It
    snaps to steps and supports mouse drag/click, Left/Right/Up/Down/Home/End
    and AccessKit slider exposure. A stored value outside 400-4,050 with
    Experimental controls off shows its true position on a spanned, disabled
    slider with a lock note (never silently clamped); an invalid DPI encoding
    shows no slider.
  - Confirmed DPI range 400-4,050 is always editable. With Experimental
    controls off, the LED colour is a read-only swatch + hex and is labelled
    as locked. With Experimental controls on, DPI can be set 50–12,800 and
    the LED colour is a live colour picker that shows the changed hex.
  - Manual entry in the DPI field accepts only values the model validates
    (multiples of 50 in the currently allowed range); invalid input leaves
    the target unchanged and shows an inline error line.
- **Performance** (current after Phase 7; details and verification in the
  Phase 7 section at the end)
  - Polling rate select rows for 125 Hz, 250 Hz, 500 Hz (factory default)
    and 1,000 Hz; the previous setting is marked and an unknown stored code
    selects no row.
  - Debounce select rows for 6 ms, 8 ms (factory default) and 12 ms.
  - Sleep timers: four rows (Bluetooth Level 1, Bluetooth Level 2, 2.4G
    Level 1, 2.4G Level 2) with a ComboBox each, showing the current value,
    a `Modified` chip and `was N min` hint when changed. Values captured on
    the wire are confirmed; the remaining options from the original app's
    lists are marked experimental and disabled until Experimental controls
    are on. An unlisted stored value is shown as preserved and never
    offered as a choice. An "About sleep timer options" info callout
    explains this.
- **Buttons** (current after Phase 7; details and verification in the Phase 7
  section at the end)
  - A persistent warning explains the known firmware quirk: writes take
    effect and persist, but read-back keeps returning the previous block.
    That read-back is never treated as verification of a write; verify by
    pressing the button.
  - Records 0–5 (the six physical buttons: Left, Middle, Right, Forward,
    Back, DPI cycle) are listed, plus any non-empty record from 8–41
    (records 8–41 are empty on this mouse and stated as such). Records 6 and
    7 (unknown factory codes `0xA03000`/`0xA03100`) are not listed, edited or
    counted; they remain untouched in the 42-record key-map block.
  - Writable rows open a grouped action chooser: Mouse & DPI, Fire keys,
    Keyboard, Multimedia, System Function and Office Key. Every offered
    choice is enabled with its plain display label (no Experimental toggle).
    Fire keys offers a single `Fire` entry and Keyboard a single `Keyboard`
    entry; choosing either switches the row to that kind (keeping its current
    timing/key when it already is one, otherwise starting from `Fire 50 ms /
    2 keys` or `Keyboard A`) and the inline editor below the row sets the
    details. The Office Key group lists all 11 functions from the original
    app's dropdown, in its order: Open, New, Undo, Save, Copy, Cut, Paste,
    Find, Select All, Zoom Out, Zoom In. Unknown non-zero factory codes and
    macro references are shown read-only with a "Preserved" chip and a
    "Unknown factory code" label; they have no chooser and are never
    overwritten by read-modify-write.
  - A row whose current action is Fire shows inline Interval (ms) and Key
    count fields (1–255); a row whose current action is Keyboard shows inline
    Ctrl/Shift/Alt/Win checkboxes and a key chooser with the 79 curated keys
    in four groups.
  - Moving Left click off record 0 shows an inline warning to give Left
    click to another button first.
  - The short Buttons note reads: "Pick controls from Mouse & DPI, Fire,
    Keyboard, Multimedia, System Function, and Office. Assigned Fire timings,
    keyboard keys and modifier combinations can be edited right on the button
    row. Unknown factory codes and macros stay preserved as read."
- **Experimental controls** (sidebar, off on every launch)
  - Unlocks custom per-stage LED RGB, DPI 50–12,800, the three live-tested
    mouse codes (Right click, Back, Middle click), the original app's
    uncaptured sleep options, custom Fire interval/key count, and the
    curated standard keyboard keys, modifier combinations and Win.
    Turning it off is refused while pending edits depend on it, with a toast
    explaining why. The sidebar description switches between "Locks …" and
    "Unlocked: …" wording.
  - The choice carries across snapshots, drafts and restore loads within a
    session; it resets to off on restart.
- **Backups**
  - Explains automatic pre-apply backups and v1 CLI-compatible format, shows
    the backup folder path, and offers "Save backup now" (saves the last
    read device state, not pending edits).
  - Lists files newest-first with kind (Automatic / Manual / Backup), UTC
    time, file size and a summary. Unreadable files are flagged with the
    parser error and cannot be restored.
  - "Restore" loads the backup into a restore draft (asking first when there
    are pending edits) and opens the review dialog. Nothing is written
    until the review is confirmed.
  - A **PROFILES** section above the backups list shows named local profiles
    newest-first with name, summary, saved time and size; unreadable files
    are flagged "Unreadable" and cannot be loaded. Readable rows offer
    "Load" (same review dialog, labelled `Profile "Name"`, asking first when
    there are pending edits) and "Delete" (opens a confirmation that states
    only the local file is removed and the mouse is not changed). "Save
    profile..." and the sidebar `+` open a name dialog; both are disabled
    while the worker is busy, no snapshot is loaded, or edits are pending.
    Profile files are v1 backup text with a `# profile: <name>` comment and
    stay CLI-readable.
  - The sidebar has a **PROFILE** selector above the pages listing readable
    profiles by name. It shows the last saved/loaded profile name and clears
    on refresh, apply or Discard. With no readable profiles it reads "No
    profiles yet" and points at `+`.

### Review, apply and pre-apply backup

- "Review & apply" is enabled only with pending edits and no busy worker.
  "Discard" returns the draft to the last known device state.
- The review modal shows: number of changes; which blocks will be written;
  an Experimental chip if applicable; human-readable change lines (polling,
  debounce, each sleep timer, DPI, LED, and named button actions such as
  `Fire 25 ms / 4 keys [experimental]`, `Play/Pause`, `Sleep`, `Copy`,
  `Keyboard Ctrl + Shift + Z [experimental]`); mapped warnings (stale
  button-map read-back, Left click warning, and "Experimental values
  included", which names experimental sleep options, custom Fire
  interval/count, standard keyboard keys or modifier combinations/Win,
  live-tested Right/Middle/Back mouse mappings, custom LED colours and DPI
  outside 400–4,050); the exact per-byte diff for each block that will be
  written (offset, old → new, new bytes in accent; long diffs are capped
  with a remaining count); and a collapsed "Wire packets (N)" section with
  the real 64-byte packets from `settings_write_packets` /
  `keymap_write_packets`.
- While busy the modal cannot be dismissed, shows a spinner, and the confirm
  control reads "Applying…".
- Confirming **first saves an automatic pre-apply backup** of the last read
  device state (`pre-apply-YYYYMMDD-HHMMSSZ.txt`). If that save fails,
  nothing is sent and the error is shown in the modal. Only then is the
  `Apply` command sent to the worker.
- The worker writes only blocks that changed (settings only when they
  differ; the key-map block also when only a rewrite is needed), verifies
  settings read-back, acknowledges the stale key-map read-back instead of
  claiming exact verification, and returns a report. The GUI then shows
  either a success toast ("Changes applied") or a warning toast ("Applied —
  read the notes") that lists what was written, the backup file name and any
  warnings in full. The draft resets from the post-apply state; when the
  key-map was written, the in-session view keeps what was written instead of
  the stale read-back.
- If the apply fails, the modal stays open with the error callout, the
  draft is preserved so the user can retry or cancel, and the pre-apply
  backup that was already saved remains in the list.
- Restore review adds the restore source file name and a "Button map:
  rewrite the backup block" line, labels the confirm button "Back up &
  restore", and always includes the key-map block.

### Look and feel

- Native desktop utility, redesigned 2026-12-26 and polished into the
  dark-graphite / brushed-silver system (see "Visual system — graphite &
  brushed silver" above): `#101113` graphite ground by default (cool satin
  Light remains selectable), thin 1px `#34383D` bordered cards with soft
  shadows and barely-visible grain, one monochrome silver accent (`#BFC4CC`,
  highlight `#D4D8DE`) plus the brushed-silver action ramp for primary
  actions, active navigation, selection and data emphasis; LED-colour dots on
  DPI stages and status colours only for status. 24px semibold page titles,
  14px body, 12px mono captions, true mono data, 40px controls, low-alpha
  focus rings instead of heavy rails. No cards-in-cards, no emoji, no
  decorative motion.
- **App logo**: the approved M725 Control mark
  (`design/logo/m725-control-mark.svg`) is a deep graphite rounded tile with a
  brushed-silver outline that reads as both a top-down mouse and an `M`, plus a
  steel-blue scroll-wheel accent. The tile area is rendered transparent as
  `crates/m725-gui/assets/m725-mark.png` (256x256), embedded in
  `icons::paint_mark` (cached texture, shared mark shadow, primitive fallback)
  for the 48px sidebar title, the 56px About identity card and the 56px
  disconnected connection-note badge; the same PNG supplies the native window
  icon through `icons::mark_icon_data()` and `ViewportBuilder::with_icon`,
  and `assets/m725.ico` (16/24/32/48/64/128/256 px entries built from the mark)
  is resource-compiled as `assets/m725-icon.res`; `build.rs` links that `.res`
  into the Windows MSVC executable via `cargo:rustc-link-arg-bins` so Explorer,
  the taskbar and shortcuts show the mark instead of the generic exe icon.
  The build script is std-only (no new crate or `Cargo.toml` change) and is a
  no-op on non-MSVC targets.
- Custom painted buttons, toggles, stage buttons, nav items and chips expose
  AccessKit roles/labels and keyboard activation (Enter/Space); icon-only
  buttons carry descriptive accessible names, the sleep and profile selectors
  are named, and the custom slider exposes its min/max/step to AccessKit (fixed
  after the 2026-12-26 UI Automation check; see "Live GUI session"). Focus is
  drawn with an accent ring. Disabled controls dim and do not respond.
- Text colours meet the contrast checks in `tests/theme.rs` (primary and
  secondary text well above WCAG AA; muted text ≥ 4.5:1 on page and row
  surfaces; accent labels, status text on soft fills, and button labels on
  the accent ≥ 4.5:1).
- Layout reflows at the 960x640 minimum size: the
  centered content column is capped at 820 px with equal 24px edges, the
  action bar uses matching side gutters, and long page bodies scroll; stage
  cards show all values (`10,000` included) as a single 24px mono readout with
  the unit named in the eyebrow so it fits the narrowest card.

## Developer hooks (inert unless set)

| Variable | Effect |
|---|---|
| `M725_GUI_DEMO=1` | Use `DemoSource` built from the embedded real baseline capture; no hardware is touched. |
| `M725_GUI_DEMO=missing` | Use the failing demo source to show the disconnected state. |
| `M725_GUI_DATA_DIR=DIR` | Put the backup list under `DIR/backups` and the profile list under `DIR/profiles` instead of `%LOCALAPPDATA%\M725Control\...`. |
| `M725_GUI_SEED_DEMO_BACKUPS=1` | Seed an older manual backup, a pre-apply backup and one unreadable text file into the backup folder, plus two named profiles ("Work" older, "Gaming" baseline) into the profile folder at startup. |
| `M725_GUI_SCENARIO=NAME` | Set up a state after the read: `presets`, `presets-dirty`, `presets-extended` (legacy alias `experimental`; sets Dpi1 to 10,000 and Dpi3 LED to `[255, 60, 0]`), `buttons`, `buttons-extended`, `performance`, `performance-dirty`, `backups`, `about`, `toast`, `confirm-read`, `confirm-restore`, `profile-save`, `rename-profile`, `copy-profile`, `confirm-reset-profile`, `export-profile`, `import-profile`, `confirm-delete-profile`, `confirm-delete-backup`, `error`, `overview-macro` (Overview with records 3/4 assigned to the seeded demo macros `macro_1` Release Stop and `macro_2` 3 times), `macros`, `macros-empty`, `macros-editor`, `macros-buttons`, `macros-recorder`. (`review` and `review-restore` no longer exist.) The profile-tool scenarios need `M725_GUI_SEED_DEMO_BACKUPS=1`. Demo macro scenarios seed a demo library into `M725_GUI_DATA_DIR` only when no `macros.json` exists; an existing empty library file keeps the empty state. |
| `M725_GUI_SCREENSHOT=FILE.png` | With a scenario, wait a few frames, save one PNG of the window and exit. |
| `M725_GUI_SIZE=WxH` | Override the initial inner size (default 1120x780). |
| `M725_GUI_THEME=light\|dark\|system` | Developer override for the appearance of this run (captures use `light` and `dark`); otherwise the remembered choice loads, defaulting to Dark. |
| `M725_GUI_REDUCED_MOTION=1` | Opt out of motion (also accepts `true`/`yes`/`on`): transitions land immediately and the About ambient halo/orbit is frozen at its resting frame. |

Screenshots are taken through `egui::Context::request_screenshot` and written
with the PNG-only `image` dependency.

## Running

Real mouse (USB cable or 2.4 GHz receiver; auto-selects wired when present;
keep the original Redragon app closed and do not run it at the same time):

```
cargo run -p m725-gui
```

Demo data (no hardware access at all):

```
$env:M725_GUI_DEMO = '1'; cargo run -p m725-gui
```

Visual check example:

```
$env:M725_GUI_DEMO = '1'
$env:M725_GUI_DATA_DIR = "$env:TEMP\m725-demo"
$env:M725_GUI_SEED_DEMO_BACKUPS = '1'
$env:M725_GUI_SCENARIO = 'backups'
$env:M725_GUI_SCREENSHOT = "$env:TEMP\m725-review.png"
cargo run -p m725-gui
```

### Single-file Windows release (2026-12-27)

```
pwsh tools/package-release.ps1
```

builds `target\release\m725-gui.exe` and stages it as the only file,
`dist\m725-gui.exe` (about 9 MB; `dist/` is gitignored build output). It is a
single self-contained app:

- **No redistributable DLLs**: `.cargo/config.toml` sets
  `-C target-feature=+crt-static` for `x86_64-pc-windows-msvc`, so the MSVC C
  runtime is linked in and the import table lists only Windows system DLLs
  (kernel32, user32, gdi32, hid, opengl32, ...). No `VCRUNTIME140.dll`, no
  UCRT `api-ms-win-crt-*` entries, no VC++ Redistributable needed.
- **Windowed subsystem**: release builds use
  `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` in
  `crates/m725-gui/src/main.rs`, so double-clicking the exe opens only the app
  window (no console window). Debug builds keep the console for development.
- **Embedded resources**: `assets/m725.rc` (icon ID 1 + VERSIONINFO ID 1:
  ProductName `M725 Control`, FileDescription `M725 Control`, CompanyName
  `mayzen`, version 0.1.0.0) is compiled to `assets/m725-icon.res` and linked
  by `build.rs` on Windows MSVC. Explorer and shortcuts show the mark, and the
  file properties read `M725 Control`.
- **No side files**: the mark, portrait, fonts, demo baseline and all other
  data are baked in with `include_bytes!`/`include_str!`; user data (backups,
  profiles, macros) is created on demand under `%LOCALAPPDATA%\M725Control`.
  The single exe can be copied anywhere and run as-is.
- `m725-cli.exe` stays a separate console tool; it picks up the same static
  CRT setting from `.cargo/config.toml`.
- The resource source is rebuilt manually when changed: from
  `crates/m725-gui/assets`, run
  `rc /nologo /fo m725-icon.res m725.rc` with a Windows SDK `rc.exe`.

### Installer: `dist\setup.exe` (2026-12-27)

```
pwsh tools/package-installer.ps1   # stage setup.exe (pass -BuildApp to rebuild the app first)
pwsh tools/test-installer.ps1      # silent end-to-end install/uninstall test
```

builds the new `crates/m725-setup` binary (release, Windows GUI subsystem,
static CRT from `.cargo/config.toml`, resources from `setup.rc`/`setup.res`:
icon, VERSIONINFO `M725 Control Setup` / `mayzen` / 0.1.0.0, Common Controls 6
+ PerMonitorV2 manifest, dialog IDs 100/101) with the staged
`dist\m725-gui.exe` embedded, and copies it to `dist\setup.exe` (9.49 MB). No
external installer toolchain is needed; the crate uses `windows 0.62.2`, which
was already in the lockfile via `accesskit_windows` (no new external crate).

- **Install (interactive)**: a plain Win32 dialog shows the app mark, the
  per-user install path (`%LOCALAPPDATA%\Programs\M725 Control`), "Create a
  desktop shortcut" (checked by default) and "Launch M725 Control when setup
  finishes" (checked by default), with Install / Cancel. Install writes
  `m725-gui.exe`, copies itself as `uninstall.exe`, creates the shortcuts
  (`COM IShellLink`), writes the uninstall entry and switches the dialog to
  "M725 Control is installed" with Finish, which launches the app when the
  box is checked. No UAC prompt (`asInvoker`, `PrivilegesRequired=lowest`
  equivalent by construction).
- **Uninstall**: the installed `uninstall.exe` (run with `--uninstall` from
  the registry entry, directly, or via Settings > Apps) shows a confirmation
  dialog, removes the app, Start Menu and Desktop shortcuts and the HKCU
  uninstall entry, keeps the user's data in `%LOCALAPPDATA%\M725Control`
  (backups, profiles, macros), removes the install folder and self-deletes
  (renames itself out of the folder while running, then a hidden `cmd.exe`
  deletes the renamed file).
- **Shortcuts and registry**: Start Menu `...\Programs\M725 Control.lnk`,
  optional Desktop `M725 Control.lnk` (target and icon = installed
  `m725-gui.exe`, working folder = install folder, description `M725
  Control`), and `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\
  M725 Control` with DisplayName `M725 Control`, DisplayVersion `0.1.0`,
  Publisher `mayzen`, DisplayIcon, InstallLocation, UninstallString
  (`"<dir>\uninstall.exe" --uninstall`), QuietUninstallString (adds
  `--silent`), NoModify = 1, NoRepair = 1, EstimatedSize and InstallDate.
- **Silent mode**: `setup.exe --silent [--dir PATH] [--no-desktop]
  [--no-start-menu] [--launch] [--log PATH]`; `uninstall.exe --uninstall
  --silent [--log PATH]`. Silent installs do not launch the app unless
  `--launch` is passed. Test hooks (unset in normal use): `M725_SETUP_START_MENU`,
  `M725_SETUP_DESKTOP`, `M725_SETUP_UNINSTALL_SUBKEY` redirect shortcuts and
  the uninstall key so `tools/test-installer.ps1` never touches the real
  Start Menu, Desktop or Apps & features registry.
- **Evidence**: `tools/test-installer.ps1` passes 40 checks (files, hash
  equality with `dist\m725-gui.exe`, shortcut targets, every registry value,
  installed-app demo-mode screenshot run, silent uninstall cleanup including
  self-delete temp file, and a `--no-desktop --no-start-menu` variant).
  Interactive dialogs were driven end-to-end with `PostMessage` under the
  same temp-scoped hooks (Install -> Finish exit 0, Uninstall -> confirmation
  -> folder/shortcuts/registry removed); window captures are in
  `captures/installer/` (`setup-install.png`, `setup-installed.png`,
  `setup-uninstall.png`, `setup-uninstalled.png`).
- **Caveats**: the installer is unsigned (no code-signing certificate), so
  SmartScreen may warn on other PCs; per-machine (Program Files) install is
  not offered; regenerate `setup.res` with
  `rc /nologo /fo setup.res setup.rc` from `crates/m725-setup` after changing
  `setup.rc`/`setup.manifest`.

## Parity pass (2026-12-25)

A safe parity pass against the original app's screenshots added only items
backed by confirmed protocol fields. No protocol-crate, worker or wire-write
code changed, no dependency was added, and nothing here accessed hardware.
Design: `docs/parity-pass-design.md`; plan:
`docs/superpowers/plans/2026-12-25-safe-parity-pass.md`.
Historical note: the "Not available in this build" notes and the
500/1,000 Hz-only limit recorded in this section were superseded by the
Phase 7 confirmed features appended at the end of this document.

- **DPI sliders** (`widgets::step_slider`): every stage card has a slim
  slider under the stepper, sharing the existing `Draft::set_preset_dpi`
  validation path. Normal range 400-4,050 in 50 DPI steps; 50-12,800 with
  Experimental controls on. Click or drag anywhere on the track, or focus
  and use Left/Right/Up/Down (one step), Home, End. Values snap to the
  step; no off-grid value can be produced. A stored DPI outside 400-4,050
  while Experimental controls are off shows its true position on a spanned,
  disabled slider with a hover note and a lock line (never clamped or
  silently written). Invalid DPI encodings show no slider at all. Disabled
  while the worker is busy.
- **Named local profiles** (`profile_store.rs`): stored in
  `%LOCALAPPDATA%\M725Control\profiles` (or `M725_GUI_DATA_DIR/profiles`),
  one file per profile named `profile-YYYYMMDD-HHMMSSZ.txt` (a `-1`, `-2`
  ... suffix avoids overwriting another save in the same second through
  `create_new`). Content is the v1 backup text with `# profile: <name>`
  inserted as the second line, so `m725-cli` and `Backup::from_text` still
  read it. Names are trimmed, 1-40 characters, no control characters, and
  unique case-insensitively. Saving stores the last read/applied snapshot
  (not pending edits) and is disabled while the worker is busy, no snapshot
  is loaded, or edits are pending. Loading opens the same confirm/review
  flow labelled `Profile "Name"`, always includes the pre-apply backup, and
  never writes before review. Deleting asks for confirmation and removes
  only the local file. The sidebar selector shows the last saved/loaded
  profile and clears on refresh, apply or Discard; unreadable files are
  listed on the Backups page as "Unreadable" and cannot be loaded.
- **Honest notes**: Performance and Buttons each carry a "Not available in
  this build" info callout listing the original app's unconfirmed features
  (250/125 Hz, Debounce 6/8/12 ms, Bluetooth/2.4G sleep levels; fire,
  keyboard, multimedia, system, macro and Office keys) and why this build
  neither reads nor writes them. (Phase 6 state; Phase 7 later delivered the
  confirmed subset and Experimental extensions, see below.)
- **Demo fixtures**: `M725_GUI_SEED_DEMO_BACKUPS=1` now also writes two
  profile files ("Work" older, "Gaming" baseline) into the profile folder.
  New scenarios: `profile-save` (save dialog prefilled "Weekend") and
  `confirm-delete-profile` (delete confirmation for "Gaming"); `backups`
  preselects the newest readable profile. The `error` scenario waits for
  the disconnected state, so run it with `M725_GUI_DEMO=missing`; under a
  working source it waits for a state it will never reach.

### Parity pass verification

- `cargo test --workspace`: **164 passed, 0 failed**, no warnings
  (m725-gui 49: lib unit 10 including `widgets.rs` slider snapping and the
  `app.rs` profile/spec helpers, bin unit 1, model 10, backup store 6,
  profile store 8, worker 9, demo 2, theme 3; m725-cli 30, m725-device 25,
  m725-protocol 60).
- `cargo build --workspace --release`: **succeeded**, no warnings.
- Demo-mode screenshots reviewed (release binary unless noted; temp
  `M725_GUI_DATA_DIR`, seeded profiles/backups):
  - 1120x780: `presets`, `presets-dirty`, `experimental`, `performance`,
    `buttons`, `backups`, `profile-save`, `confirm-delete-profile`,
    `review-restore`, `toast`, `error` (run with `M725_GUI_DEMO=missing`).
  - 960x640 (minimum): `presets-dirty`, `experimental`, `performance`,
    `buttons`, `backups`, `profile-save`, `confirm-delete-profile`,
    `review-restore`.
  - Debug binary at 1120x780 for `backups` and `profile-save`: identical to
    release.
  - Extra states: empty profile/backup folders (`No profiles yet` in the
    selector and Backups page) and the disconnected state.
- Issues found and fixed during visual checks: the sidebar hint under an
  empty profile selector still read "Use + to save the current mouse state."
  while disconnected and the `+` button was disabled; it now reads
  "Connect the mouse to save a profile." Slider handles stay fully visible
  at 400 DPI, 350 DPI (experimental), 1,600 DPI and in the minimum window;
  profile rows and modal fields do not overlap at 960x640. The Buttons
  "Not available in this build" callout sits at the end of the scrollable
  page (only its top is in the 780/640 screenshot viewport); it uses the
  same callout widget already shown in full on the Performance page.
- Not verified in the Phase 6 pass: the live GUI session against the physical
  mouse, real screen-reader output, and Linux. (The live GUI session and a
  UI Automation tree check were later run on 2026-12-26; see "Live GUI
  session" below. A full screen-reader speech run and Linux are still
  unverified.)
- Remaining unsupported features and the plan for a passive capture session
  to confirm them: `docs/phase7-capture-plan.md` (since executed 2026-12-25/26
  and implemented in Phase 7; see below).

## Verification

- `cargo test --workspace`: **152 passed, 0 failed**, no warnings
  (m725-gui 37, plus the Phase 5 suites unchanged).
- `cargo build --workspace --release`: **succeeded**, no warnings (cold
  build 5m16s; `target/release/m725-gui.exe` is 8.16 MB). The release
  binary was also launched in demo mode with the `presets` and `review`
  scenarios and produced the same screenshots as the debug binary.
- Visual checks in demo mode (screenshots viewed, not just generated):
  - 1120x780: `presets`, `presets-dirty`, `experimental`, `review`,
    `buttons`, `performance`, `backups`, `review-restore`, `toast`,
    `confirm-read`, `confirm-restore`, `error`.
  - 960x640 (minimum): `presets-dirty`, `buttons`, `review`, `performance`,
    `backups`.
  - Issues found in those checks and fixed before sign-off: pending badges
    attributed to the wrong page (settings edits counted on Performance);
    backup rows stretching and long error text running under the
    "Unreadable" chip; missing gaps between stage names, chips, LED swatches
    and the "was" hint; bright default scrollbar handles; action-bar buttons
    touching the window edge at 960 px; a late restore-read failure being
    stored where no dialog could show it (now a toast when no modal is open).
- Not verified at Phase 6 sign-off (updated 2026-12-26):
  - A live GUI session against the physical mouse (read-only launch,
    review, apply, restore). Since completed on 2026-12-26 after explicit
    approval; see "Live GUI session" below.
  - Real screen-reader output: the Windows UI Automation tree was inspected
    on 2026-12-26 and its accessible-name/range gaps fixed, but no speech
    session (Narrator/NVDA) was listened to.
  - Linux build/run (font fallbacks and Wayland/X11 features are configured
    but untested here).

## Known limits

- Redragon M725-LIT only, over the USB cable or the 2.4 GHz receiver; receiver
  configuration uses only the captured mode-2 read chunks and the captured
  settings/key-map write recipes (`PROTOCOL.md` 5.6). Auto selection prefers
  the wired collection when both are present.
- Polling is limited to the four confirmed rates (125/250/500/1,000 Hz),
  debounce to 6/8/12 ms, and sleep timers to each field's original option
  list (uncaptured options are offered directly in the GUI and remain
  Experimental in the protocol/CLI); values outside those sets are refused
  or preserved as read.
- Key-map actions are limited to the 40 fixed actions (mouse, DPI, 18
  multimedia, system, 11 Office), Fire, the curated 106-key standard keyboard
  table plus modifier combinations/Win. Macros (including `0x15` upload and
  `0x70 00 00` assignment), HID usages outside the curated table, the 8
  modifier-only keyboard records and arbitrary raw codes are never offered;
  unknown factory codes stay read-only and preserved. (Superseded in part by
  "Button actions complete" below, which added DPI +/- and the remaining
  original-app multimedia/keyboard entries as Experimental.)
- The GUI is a single window; there is no tray icon, no background service,
  no auto-apply, no macro editor, and no firmware, bootloader or reset path.
- The demo source never becomes a real device source: choosing demo is an
  explicit environment variable, and demo mode is labelled in the sidebar
  and header.

## Phase 7 confirmed features (2026-12-26)

The approved design (`docs/superpowers/specs/2026-12-26-phase7-confirmed-features-design.md`,
Approach B) and plan (`docs/superpowers/plans/2026-12-26-phase7-confirmed-features.md`)
were implemented in Tasks 1–8 and verified in Task 9. Protocol, CLI and
safety-matrix detail lives in `docs/phase7-implementation.md`. No dependency
was added, no `Cargo.toml`/`Cargo.lock` changed, no new opcode or write path
was added (`m725-device` and the GUI worker are unchanged), and no hardware
was accessed in this pass.

### Performance page

- **POLLING RATE** has four selectable rows in order: 125 Hz, 250 Hz,
  500 Hz (Factory default) and 1,000 Hz, with titles rendered through the
  thousands separator (`1,000 Hz`). The previous-setting marker follows the
  base block; an unknown stored polling code selects no row.
- **DEBOUNCE** has three selectable rows: 6 ms, 8 ms (Factory default) and
  12 ms. Debounce and polling edits count toward the Performance badge.
- **SLEEP TIMERS** (caption "Idle minutes before sleep; preserved if an
  unlisted value was read") has four rows: Bluetooth Level 1, Bluetooth
  Level 2, 2.4G Level 1, 2.4G Level 2. Each row has the label on the left
  and a 190 px ComboBox on the right with the selected text: a listed value
  (`3 min`), `N min · experimental` for a listed but uncaptured option while
  Experimental controls are off, or `Unlisted value N min (preserved)` for a
  raw value outside the field's list. Changed rows get the accent border, a
  `Modified` chip and a muted `was N min` hint.
- Each sleep menu lists that field's original options. Confirmed options are
  always enabled; listed uncaptured options are disabled in the menu and
  suffixed `· experimental` until Experimental controls are on, with a
  hover note explaining how to unlock them. Disabled options remain legible
  muted text (checked in the menu screenshots). An unlisted stored value is
  never offered as a choice and stays untouched unless another option is
  explicitly picked.
- The old "Not available in this build" callout is replaced by an info
  callout, "About sleep timer options", stating that wire-captured values
  are confirmed and selectable any time, uncaptured original options are
  experimental, and unlisted values are preserved but never offered.
- **Sidebar Experimental copy**: off — "Locks custom LED colours, extended
  DPI, live-tested mouse buttons, uncaptured sleep options, custom Fire
  settings, and extra keyboard keys."; on — "Unlocked: custom LED colours,
  50–12,800 DPI, live-tested mouse buttons, uncaptured sleep options, custom
  Fire settings, and standard keyboard keys/Win (extrapolated)."

### Buttons page

> Historical Phase 7 record: the Experimental-toggle, suffix and info-callout
> wording below was later superseded by the "Current GUI behaviour
> (2026-12-26 revision)" section and the 2026-12-27 Office Key addition at
> the end of this document. The Office Key chooser now offers all 11
> functions in the original app's order.

- The persistent stale read-back warning and the left-click warning are
  unchanged. The old "Not available in this build" callout is removed and
  replaced with an info callout titled "Macros and other original functions
  are not offered": macros stay unavailable (no macro upload support, macro
  references read-only); other multimedia, System Function and Office
  entries beyond the captured choices and HID usages outside the curated
  table are not offered; unknown factory codes and macro codes stay
  preserved exactly as read and are never written.
- The action chooser is a 190 px ComboBox with truncation and a full-label
  hover, opening a scrollable grouped menu (minimum width 250 px):
  `Mouse & DPI` (Left click, Middle click · live-tested, Right click ·
  live-tested, Back · live-tested, Forward, DPI Cycle), `Fire keys`
  (Fire 50 ms / 2 keys, Fire 10 ms / 3 keys), `Keyboard` (Keyboard A,
  Keyboard Ctrl + B, Keyboard Shift + B, Keyboard Alt + B), `Multimedia`
  (Play/Pause, Volume +), `System Function` (Sleep, Wake Up, Power) and
  `Office Key` (Copy, Undo). Each choice keeps its evidence suffix
  (`· live-tested`, `· experimental`) whenever it is not confirmed; with
  Experimental controls off, non-confirmed choices are disabled with the
  same hover note as the sleep menu. Any experimental keyboard action, e.g.
  `Keyboard Ctrl + Shift + Z · experimental`, widens the selected text up to
  the row width and is fully readable at 960 px; the preview was checked
  with both the default and extended demo states.
- With Experimental controls on, a row whose current action is Fire shows
  an indented inline Fire editor: "Fire timing", "Interval (ms)" and
  "Key count" DragValues, range 1–255, updating the draft through
  `Draft::set_fire` and reporting errors inline. A row whose current action
  is Keyboard shows an indented inline keyboard editor: a wrapping
  "Modifiers" line with Ctrl, Shift, Alt and `Win · experimental`
  checkboxes, then a "Key" line with a 150 px ComboBox listing all 79
  curated keys grouped as `Letters A–Z` (26), `Digits 0–9` (10), `Editing &
  symbols` (17) and `Function & navigation` (26). Both editors fit at
  960 px without clipping or overlap (verified in the screenshots below).
- Unknown factory codes and macro references keep the `Preserved` chip, the
  hex meta line and the right-aligned "Unknown factory code" label; they
  have no chooser and no editor.
- Footer note, off: "Pick captured controls from Mouse & DPI, Fire,
  Keyboard, Multimedia, System Function, and Office. Live-tested mouse
  buttons and extrapolated choices unlock with Experimental controls." On:
  "Experimental controls are on: live-tested mouse buttons, other original
  sleep options, custom Fire timing, standard USB HID keyboard keys,
  modifier combinations, and Win are available and labelled. Macros, other
  multimedia/system/Office entries, and HID keys outside the curated table
  are not offered; unknown factory codes stay preserved."
- Review labels now include the new settings and actions with evidence
  suffixes (`[live-tested]`, `[experimental]`), and the experimental warning
  names experimental sleep options, custom Fire interval/count, standard
  keyboard keys or modifier combinations/Win, live-tested Right/Middle/Back
  mappings, custom LED colours and DPI outside 400–4,050. Button-map
  read-back after an apply is still stale on this firmware; neither the
  GUI nor the worker treats it as verification of the write.

### Demo scenarios

- `performance` now opens the new Performance page (four polling rows,
  debounce, sleep timers).
- `performance-dirty` (new) enables Experimental controls and sets polling
  250 Hz, debounce 12 ms, Bluetooth Level 1 10 min (confirmed), Bluetooth
  Level 2 30 min (confirmed) and 2.4G Level 1 15 min (listed but uncaptured,
  experimental), producing 5 pending Performance changes with badges and
  "was" hints.
- `buttons` shows the default records (including preserved records 6 and 7)
  with the grouped chooser closed.
- `buttons-extended` (new) enables Experimental controls and sets record 3
  to Fire 25 ms / 4 keys, record 4 to Keyboard Ctrl + Shift + Z, record 5
  to Play/Pause, record 8 to Sleep, record 9 to Copy and record 10 to
  Volume +, leaving records 6 and 7 preserved; 6 pending Buttons changes
  and both inline editors are visible.
- `review` (expanded) keeps its previous polling, DPI, LED and mouse edits
  and adds 2.4G Level 1 sleep 15 min [experimental], Back → Fire 25 ms /
  4 keys [experimental], an uncaptured Fire move, Left click moved off
  record 0 (with Left click restored on record 12), and captured Play/Pause,
  Sleep, Copy and Volume + labels. `Scenario::parse` tests cover the new
  names and still reject unknown ones.

### Verification (2026-12-26, Task 9; updated after the final review fix wave)

- `cargo test --workspace`: **200 passed, 0 failed**, no warnings (199 at the
  end of Task 9; the final review fix wave added one model test) (m725-protocol
  73: settings 21, keymap 14, ops 10, frame 18, captured 8, descriptor 2;
  m725-device 25; m725-cli 37; m725-gui 65: lib 17, main 1, model 19,
  backup_store 6, profile_store 8, worker 9, theme 3, demo 2; doc-tests 0).
- `cargo build --workspace --release`: **succeeded**, no warnings.
  Crate `Cargo.toml` files hash-identical to the pre-Phase-7 baseline;
  root `Cargo.toml` and `Cargo.lock` untouched; no new dependencies.
- Hardware-free demo screenshots (release binary `target/release/m725-gui.exe`,
  `M725_GUI_DEMO=1`, fresh temp `M725_GUI_DATA_DIR`,
  `M725_GUI_SEED_DEMO_BACKUPS=1`; `error` run with `M725_GUI_DEMO=missing`),
  saved under `C:\Users\mayzen\AppData\Local\Temp\opencode\m725-shots\phase7\`:
  - Required states at both 1120x780 and 960x640: `performance`,
    `performance-dirty`, `buttons`, `buttons-extended`, `review`.
  - Spot checks: `presets` (both sizes), `presets-dirty` (1120x780),
    `experimental` (1120x780), `backups` (both), `profile-save`,
    `confirm-delete-profile`, `confirm-restore`, `review-restore` (1120x780),
    `toast` (both), `error` (1120x780), `confirm-read` (both).
  - Supplementary scrolled/tall captures (window clamped to 1080 px height,
    mouse-wheel scrolling in demo mode) and opened-menu captures (real
    clicks/drags in the running demo window) for the areas below the fold:
    sleep rows and callout, disabled vs enabled sleep options, grouped action
    menu sections, keyboard key menu, inline Fire/keyboard editors at 960 px.
- Observations from inspecting every PNG: no clipped or overlapping labels,
  no truncated selected text, no unreadable disabled options, no visible
  contrast problems, and no horizontal overflow at 960 px. At 780/640 px the
  Performance sleep section and lower Buttons rows sit below the fold by
  design and scroll normally (vertical scrollbar present). No UI defect was
  found, so no code or test changed in Task 9.
- Not verified in this pass (Task 9 demo checks): any live GUI
  read/apply/restore against the physical mouse, real screen-reader speech
  output, and Linux. Since then, after separate explicit approval, live CLI
  and GUI hardware sessions were run on 2026-12-26 and the mouse restored
  with the baseline block written and read back byte-identical (see "Live GUI
  session" below and `docs/phase7-implementation.md`). Physical button-press
  confirmation was obtained on the Forward side button for Volume + (Windows
  volume 40% -> 44%), keyboard A (typed `a`), Ctrl+B (Ctrl+B key-down) and
  Fire 50 ms / 2 keys (two left clicks 55 ms apart); other remapped actions,
  keyboard combos and Fire parameters were not physically pressed/observed.
  Stale key-map read-back is still never treated as verification of a write;
  the live check is pressing the assigned button.
- Remaining limits are those under "Known limits" above: macros, HID usages
  outside the curated keyboard table, arbitrary raw codes, wireless mode,
  firmware/bootloader/reset paths and unknown codes stay unavailable and
  preserved read-only. (Other multimedia/Office entries and DPI +/- were
  later added as Experimental; see "Button actions complete" below.)

### Live GUI session and UI Automation check (2026-12-26, explicit approval)

Run after separate explicit user approval, original Redragon app closed, with
the release `m725-gui.exe` against the wired mouse (no demo variables, fresh
temporary `M725_GUI_DATA_DIR`). Evidence is in `captures/live-phase7-gui/`.

- **Read-only launch** showed the live mouse: Dpi1 400, Dpi2 750, Dpi3 1,600
  (active stage), Dpi4 2,400, Dpi5 4,050; polling 500 Hz; debounce 8 ms;
  sleep 3/10/3/10 min; Buttons records 0-7 with records 6/7 unknown factory
  codes and 8-41 empty.
- **Edit, review and apply**: on Performance, selecting 250 Hz produced a
  "1 pending change" badge; the review dialog listed "Polling rate: 500 Hz ->
  250 Hz" and "Settings block offset 11 0x02 -> 0x01" with 4 wire packets;
  confirming "Back up & apply" showed the toast "Changes applied. Settings
  were written and read back from the mouse." (pre-apply backup saved by the
  GUI).
- **Revert**: selecting 500 Hz and applying again restored the baseline. The
  pre-apply backup saved before that revert
  (`pre-apply-20261226-013344Z.txt`) has byte 11 = 0x01 (250 Hz), showing the
  GUI apply reached the mouse; a fresh CLI backup after the revert
  (`captures/live-phase7-gui-restored-2026-12-26.txt`) reads back
  byte-identical to the baseline. Screenshots `01-read-real-mouse.png` to
  `05-reverted-500hz-toast.png` were inspected: no clipping, overlap or
  contrast defect.
- **UI Automation tree**: inspected on the DPI presets, Performance and
  Buttons pages (`uia-dpi.txt`, `uia-performance.txt`, `uia-buttons.txt`).
  Live values, selected states and controls were exposed. Three gaps found
  and fixed in `crates/m725-gui/src/widgets.rs` and `app.rs`:
  - icon-only buttons all had the generic name "icon button";
  - the sleep timer and profile ComboBoxes had no accessible name;
  - the custom DPI sliders reported range `[0..0]`.
  After the fix, re-inspection showed named icon buttons ("Save current mouse
  state as a profile", "Increase DpiN DPI", "Decrease DpiN DPI", "Close",
  "Dismiss"), named selects ("Bluetooth Level 1/2", "2.4G Level 1/2", "Saved
  profile") and slider bounds such as `range=1600[400..4050]`; no "icon
  button" names remained. `cargo test --workspace` (200 passed, 0 failed)
  and `cargo build --workspace --release` (no warnings) were re-run clean.
- **Still not verified**: a real screen-reader speech session
  (Narrator/NVDA; skipped by the user), Linux (no WSL or Linux target
  installed here), and physical button-press behaviour of remapped actions
  beyond the Forward -> Volume +, keyboard A, Ctrl+B and Fire 50 ms / 2 keys
  checks recorded in `docs/phase7-implementation.md`.

## 2.4 GHz receiver support (2026-12-26)

Design `docs/receiver-config-design.md`; plan
`docs/superpowers/plans/2026-12-26-receiver-config.md`. Wire evidence:
`PROTOCOL.md` 5.6 and `captures/INDEX.md` (`receiver_write_2g`,
`receiver_keymap_2g`).

- **Auto link selection:** every real connect (`HidSource`, CLI config
  commands with `--link auto`) prefers the wired config collection
  (`PID 0x226E`) when present and otherwise opens the 2.4 GHz receiver
  (`PID 0x226F`). `m725-cli` config commands accept `--link auto|wired|receiver`
  (explicit `wired`/`receiver` never falls back to the other link); `battery`
  keeps its existing `--link`/`--wake-timeout` behavior.
- **Receiver wake retry:** Refresh/Apply over the receiver retry the initial
  read/wake on a sleeping-mouse reply (`opAA` byte 8 != `0xFF`) or timeout,
  pausing 500 ms and bounded by a 30 s default deadline, with a visible
  `Waiting for the wireless mouse to wake (...)` busy message. Wired fails
  immediately and never sends `opAA`. Live-verified 2026-12-26 (follow-up):
  CLI `read --link receiver` retried while the mouse was asleep and completed
  after it woke; the GUI showed the waiting state, the bounded 30 s timeout
  error (`Mouse not connected` + `Try again`) when not woken in time, and
  loaded the receiver snapshot when woken before the deadline.
- **Mode-2 protocol:** receiver reads use the captured 24-byte read chunks and
  receiver writes use the captured recipes (`op06` 24/24/24/14 settings;
  `op09` 24×5+6 key map with two `op03 24@0 + 10@24` descriptor preludes and
  `opAA` handshake groups). Per-mode shape allowlists reject wired chunks on a
  receiver session and `opAA`/receiver chunks on wired before any I/O. Receiver
  transfer timeout is 5000 ms (GUESSED from static analysis; no transfer timed
  out during the live checks); wired stays 1000 ms.
- **GUI wording:** the Overview connected pill shows
  `Connected · USB cable` or `Connected · 2.4 GHz receiver`; the sidebar
  footer shows `USB cable`/`2.4 GHz receiver`; disconnected copy mentions both
  connections. The sidebar subtitle is the neutral `Redragon M725-LIT` (it was
  the static `Redragon M725-LIT · Wired` until the live receiver check showed
  it was wrong over the receiver; changed to `Redragon M725-LIT`). Each command
  reconnects and refreshes the reported link, so plugging/unplugging the cable
  is picked up on the next Read or Apply.
- **Apply/read-back over receiver:** the existing diff/read-back flow is
  unchanged. Live-verified 2026-12-26: settings writes read back exact; a
  key-map `op09` write is acknowledged, takes effect physically, and `op07`
  read-back stays stale — the same quirk as wired — so the existing
  stale-read-back warning/classification applies unchanged.
- **Tests:** protocol per-mode builders/allowlists, device receiver sequences,
  aborts, timeouts and wake retry, CLI `--link` parsing and receiver 9/17-packet
  dry-run plans, GUI worker link reporting/wake events/receiver stale read-back
  and connection-label tests. Final `cargo test --workspace`: 268 passed, 0
  failed (26 suites); `cargo check --workspace --all-targets`: clean.
- **Live verification (2026-12-26, explicit approval per write):** receiver
  only, original app closed for replacement writes; evidence logs/screenshots
  in `captures/live-receiver-verification/`, detailed in `PROTOCOL.md` 5.6 and
  `docs/superpowers/plans/2026-12-26-receiver-config-ledger.md`.
  - Read-only: `list`, `read --link receiver` and auto `read` succeeded with
    receiver shapes; `read --link wired` returned the clear not-found error.
    Mouse state differed from the 2026-12-25 backup only at settings byte 81
    (`0x00` = 6 ms debounce vs `0x01`).
  - CLI settings write `polling set --rate 1000 --link receiver --apply` (9
    zero-padded packets, byte 11 `0x02 -> 0x03`): read-back exact; original app
    showed receiver icon and `USB report rate 1000 HZ`
    (`polling-1000-original-app.png`). Approved restore to 500 Hz read back
    exact (`polling-500-restore-apply.log`). The final zero-padded `op06 14@72`
    chunk (`04 76 00 06 0e 48 00 00`, checksum `0x0076`) was accepted by the
    receiver.
  - CLI key-map write record 3 Forward -> Left click (17 zero-padded packets):
    all packets echoed, `op07` read-back stayed stale, physical side-button
    press performed a left click; approved restore to Forward was acknowledged,
    read-back showed Forward and the side button no longer left-clicked.
  - GUI over receiver: `Connected · 2.4 GHz receiver` / sidebar
    `2.4 GHz receiver`; staged polling 1000 Hz, approved Apply for the same 9
    packets, `Applied` toast + `No pending changes` (`gui-receiver.png`), fresh
    CLI read confirmed 1000 Hz (`gui-applied-read.log`), original app showed
    receiver icon + `USB report rate 1000 HZ`
    (`gui-receiver-original-app-1000.png`); approved GUI restore to 500 Hz
    showed `Applied` + exact read-back (`gui-receiver-restored.png`,
    `gui-restored-read.log`).
  - Both links attached (charging cable + receiver): auto `read` succeeded,
    `battery` auto reported `link: wired (PID 0x226E)` (93%, charging), GUI
    showed `Connected · USB cable` / sidebar `USB cable` (`gui-wired-auto.png`).
    After unplugging the cable: `battery` auto reported `link: 2.4 GHz receiver
    (PID 0x226F)` (96%, not charging) and GUI Refresh showed
    `Connected · 2.4 GHz receiver` / sidebar `2.4 GHz receiver`
    (`gui-receiver-after-refresh.png`).
  - Hot-plug refresh in an already-open GUI (follow-up): with the GUI open over
    the receiver, plugging the charging cable and clicking `Read from mouse`
    switched the pill/sidebar to `Connected · USB cable` / `USB cable`
    (`gui-hotplug-wired.png`); unplugging and clicking `Read from mouse`
    switched back to `Connected · 2.4 GHz receiver` / `2.4 GHz receiver`
    (`gui-hotplug-receiver.png`, `hotplug-battery.log`).
  - Wake retry (follow-up): with the mouse asleep, CLI `read --link receiver`
    printed 5 wake-wait lines and completed once the mouse woke
    (`wake-cli.log`); GUI showed the waiting state (`gui-receiver-wake-busy.png`),
    its bounded 30 s timeout error when not woken in time
    (`gui-receiver-wake-timeout.png`), and the loaded receiver snapshot when
    woken before the deadline (`gui-receiver-wake-loaded.png`).
  - Overview battery chip (follow-up, read-only): demo capture showed the chip
    with the demo reading `97%` at default size and at 960x640 without
    colliding with `BUTTON MAP` or the pill (`gui-battery-chip-demo.png`,
    `gui-battery-chip-demo-narrow.png`). Live over the receiver, the chip
    showed `93%` (battery icon + `93%`, matching `m725-cli battery`:
    `link: 2.4 GHz receiver (PID 0x226F)`, 93%, not charging
    (`gui-battery-battery-cli.log`) in `gui-battery-chip-receiver.png`; no
    writes were performed. Both captures were refreshed after the polish
    follow-up (inset fill bar, chip-only hover tooltip, compact charging bolt).
  - About page (2026-12-27): after the first minimal version, the approved
    alive iteration replaced the single card with a two-card row: demo capture
    `gui-about.png` shows the sixth sidebar item `About` active, the header
    without device actions, the left identity card (56px mark with halo,
    `M725 Control`, `Redragon M725-LIT`, `v0.1.0` chip, description,
    independence note) and the right developer spotlight card (88px silver
    medallion holding mayzen's circular portrait from the full supplied frame
    scaled down with no crop or zoom, orbit arc, `DEVELOPER`, `mayzen` at 24px,
    `Developer of M725 Control`). `gui-about-disconnected.png`
    (`M725_GUI_DEMO=missing`) shows the same page while disconnected (`No
    mouse found`, `No mouse connected`) with no connection-error panel;
    `gui-about-narrow.png` (`M725_GUI_SIZE=960x640`) verifies the 408 + 232
    column split at the minimum window size. Light theme and the
    `M725_GUI_REDUCED_MOTION=1` static frame were checked in temporary
    captures (not committed). The breathing halo, orbit arc and hover drift
    were reviewed from code and the resting captures; no interactive hover
    capture was recorded.
  - Page footer reset button (2026-12-27): `gui-page-footer-backups.png`
    (demo Backups with an empty temp data folder) shows the title row carrying
    only `Read from mouse` and the page footer at the bottom with hairline,
    `Restore defaults` ghost button and the right-aligned caption `Stages page
    defaults · nothing is written until Apply`; the existing colophon follows
    below the fold in the scroll area. Shared `page_footer` path used by DPI
    presets, Performance and Buttons; Overview and About remain without a
    page reset.
  - Logo integration (2026-12-27): `gui-about.png`, `gui-about-disconnected.png`
    and `gui-about-narrow.png` were recaptured after the approved logo replaced
    the primitive mouse tile: the 48px sidebar title block shows the graphite
    tile with silver mouse/M outline and steel-blue wheel, and the About
    identity card shows the same mark at 56px. New
    `gui-disconnected-note.png` (`M725_GUI_DEMO=missing`,
    `M725_GUI_SCENARIO=error`) shows the 56px logo badge in the disconnected
    connection note alongside the sidebar mark. A temporary light-theme capture
    (not committed) showed the logo tile cleanly against the light sidebar and
    identity card.
  - Not verified live: receiver 5000 ms per-transfer timeout (still GUESSED;
    the wake retry and 30 s host wake deadline were exercised, but no
    individual transfer timed out).

## Office Key mouse-button functions (2026-12-27)

Plan/ledger: `docs/superpowers/plans/2026-12-27-gui-office-button-functions.md`
and `...-ledger.md`. The 11 entries from the original app's button-function
dropdown are Office Key actions, not a text context menu. `FixedAction::ALL`
now contains 22 fixed actions; the Office Key group is, in the original
dropdown order: `Open`, `New`, `Undo`, `Save`, `Copy`, `Cut`, `Paste`, `Find`,
`Select All`, `Zoom Out`, `Zoom In`. CLI names are `open`, `new`, `undo`,
`save`, `copy`, `cut`, `paste`, `find`, `select-all`, `zoom-out`, `zoom-in`.

- Wire codes (`20 10 UU`): Open `0x201012`, New `0x201011`, Undo `0x20101D`,
  Save `0x201016`, Copy `0x201006`, Cut `0x20101B`, Paste `0x201019`, Find
  `0x201009`, Select All `0x201004`, Zoom Out `0x20102D`, Zoom In `0x20102E`.
  Copy and Undo were captured on the wire (`29`, `38`) and stay Confirmed.
  The other nine were read from the original executable's own Office table at
  file offset `0x2D0338` (11 entries, matching Copy/Undo) and stay
  `Support::Experimental` in the protocol/CLI (which keeps `--experimental`
  gating); the GUI has no Experimental toggle and offers them directly with
  plain labels. They have not been sent to the mouse or physically verified.
- The GUI Buttons action chooser offers 24 choices (22 fixed actions + the
  single `Fire` entry + the single `Keyboard` entry); every fixed action
  appears exactly once. Fire and Keyboard were reduced from 2 Fire presets
  and 4 keyboard presets to one entry each (2026-12-27 follow-up): tapping
  `Fire` or `Keyboard` switches the row to that kind (preserving existing
  timing/key, otherwise `Fire 50 ms / 2 keys` / `Keyboard A`) and the inline
  editor below the row adjusts the details. Demo-mode live check: opening
  record 0's chooser showed the single Fire and Keyboard entries, choosing
  `Keyboard` showed the inline modifiers/key editor, choosing `Fire` showed
  the inline Fire timing editor (see `gui-buttons-chooser-fire-keyboard.png`,
  `gui-buttons-fire-keyboard-selected.png`, `gui-buttons-keyboard-inline.png`,
  `gui-buttons-fire-inline.png`); scrolling
  to the Office Key group (`gui-buttons-office-open.png`,
  `gui-buttons-office-edit.png`, `gui-buttons-office-end.png`) and choosing
  `Zoom In` produced `0x20102E`, a `Modified` row and one pending change
  (`gui-buttons-office-zoom-in.png`, demo only, nothing applied).
  `gui-profile-save.png` refreshes the normal Save Profile dialog capture.
- The earlier custom Profile name right-click menu / find strip / zoom
  experiment was removed completely (fields, helpers, scenarios
  `profile-menu` and `profile-find`, tests, captures and docs deleted).
- Final gates: `cargo test --workspace` 286 passed, 0 failed (26 suites);
  `cargo check --workspace --all-targets` clean; `cargo build --workspace
  --release` succeeded.
## Button actions complete, profile tools and Quick mouse setup (2026-12-27)

Plan/ledger: `docs/superpowers/plans/2026-12-27-gui-button-actions-profile-tools-quick-mouse.md`
and `...-ledger.md`. This round implements the remaining approved original-app
features; Macro Management stays blocked on passive captures and the hidden
program-linker controls stay unsupported.

### Button actions (complete)

- `FixedAction` now has 40 variants: 5 mouse buttons, DPI + (`0x130100`),
  DPI - (`0x130200`), DPI Cycle (`0x130300`), 18 multimedia actions in the
  original app's dropdown order (Open Player `0x308301`, Play/Pause `0x30CD00`,
  Stop `0x30B700`, Pre Track `0x30B600`, Next Track `0x30B500`, Volume -
  `0x30EA00`, Volume + `0x30E900`, Mute `0x30E200`, WWW Home `0x302302`,
  WWW Refresh `0x302702`, WWW Stop `0x302602`, WWW Back `0x302402`,
  WWW Forward `0x302502`, WWW Favorites `0x302A02`, WWW Search `0x302102`,
  My Computer `0x309401`, Calculator `0x309201`, Email `0x308A01`), Sleep,
  Wake Up, Power, and the 11 Office keys. DPI +/- come from the original app's
  multimedia/default tables (`0x2D062C`); the 16 new multimedia entries come
  from the same 18-entry table. Only the wire-captured actions
  (`LeftClick`, `Forward`, `DpiCycle`, `PlayPause`, `VolumePlus`, `Sleep`,
  `WakeUp`, `Power`, `Undo`, `Copy`) are `Support::Confirmed`;
  `MiddleClick`, `RightClick` and `Back` are `Support::LiveTested`; everything
  else is `Support::Experimental` in the protocol/CLI (`--experimental` is
  required for the CLI to write them) and shown directly in the GUI with
  plain labels.
- `KEYBOARD_KEYS` now has 106 keys: every non-modifier record of the
  original app's keyboard table at `0x2D0380` (114 records, 8 modifier-only
  records remain unsupported/read-only): letters, digits, editing and
  punctuation, F1-F24, navigation, number pad (`num-slash`, `num-asterisk`,
  `num-minus`, `num-plus`, `num-enter`, `num-1`..`num-9`, `num-0`,
  `num-decimal`, `keypad-comma`) and international/extra keys
  (`non-us-hash`, `non-us-backslash`, `application` ("App"),
  `international-1`..`international-5`, `lang-1`, `lang-2`). Only A and B were
  wire-captured; all other keys are Experimental in the protocol/CLI and
  offered directly in the GUI. Labels use standard USB HID names (the
  original spring file had placeholder labels).
- GUI chooser (`action_groups()`): `Mouse & DPI` (Left click, Middle click,
  Right click, Back, Forward, DPI +, DPI -, DPI Cycle), `Multimedia` (all 18),
  `System` (Sleep, Wake Up, Power), `Office Key` (11), plus the single `Fire`
  and `Keyboard` entries. `keyboard_key_groups()` now has six groups:
  letters, digits, editing/punctuation, function/navigation, `Number pad`
  and `International & extra`. 42 chooser choices total (40 fixed + Fire +
  Keyboard). Unit tests in `crates/m725-gui/tests/model.rs`,
  `crates/m725-protocol/tests/keymap.rs` and
  `crates/m725-cli/tests/cli_logic.rs` cover counts, group ordering, code
  round trips and the `--experimental` gate.
- DPI + / DPI - and the non-captured multimedia/keyboard entries have not
  been sent to the mouse through the original app nor pressed physically;
  they decode/encode from the original app's own tables and stay
  Experimental for the CLI/protocol.

### Profile tools

- `profile_store.rs`: `validate_profile_name` now also refuses the original
  app's forbidden characters `<>:"/\|?#%&*=`; `rename_profile` rewrites the
  `# profile:` line in place (file, timestamp, contents kept; duplicates
  refused case-insensitively; case-only rename allowed); `copy_profile`
  saves the source backup under a new name with a fresh timestamp;
  `reset_profile_to_defaults` rewrites a saved profile to factory defaults
  (`model::factory_default_backup`: five DPI presets 400/800/1,600/2,400/4,000
  with original colours and all enabled, Dpi3 active, polling 500 Hz, debounce
  8 ms, sleep 3/10/3/10 min, first eight button records from
  `DEFAULT_KEYMAP_CODES`, records 8-41 empty; unknown settings bytes and the
  descriptor block preserved; name/path kept; mouse untouched);
  `export_profile_json`/`write_export_file` write a flat JSON envelope
  (`format: "m725-control-profile"`, `version: 1`, `name`, `exported`,
  `summary`, `backup_v1`) with a hand-written zero-dependency JSON writer and
  minimal flat-object parser, never overwriting (`create_new`) and creating
  missing parent folders; `parse_exported_profile`/`import_profile_file`
  accept that envelope or plain v1 backup/profile text, refuse duplicate
  names, and accept an optional "Save as" override (required when a bare v1
  backup has no name). `export_file_stem`/`default_export_path` give
  `<profiles_dir>/../exports/<sanitized-name>.json`.
- GUI (Backups page): each readable profile row shows `Rename`, `Copy`,
  `Reset`, `Export` ghost buttons under its metadata; the profiles header
  has `Import...` beside `Save profile...`. New modals: `RenameProfile`
  (`PROFILE · RENAME`), `CopyProfile` (`PROFILE · COPY`, prefilled
  `<name> copy`), `ConfirmResetProfile` (`Reset to default settings?`),
  `ExportProfile` (editable path, default export path), `ImportProfile`
  (profile file path + optional Save as). Busy disables the buttons; errors
  stay inside the modal callout; success shows a toast and reloads the list;
  no tool writes to the mouse. Import/export use this app's JSON envelope and
  are not byte-compatible with the original app's `profileUUID` JSON.
- Scenarios: `rename-profile`, `copy-profile`, `confirm-reset-profile`,
  `export-profile`, `import-profile` (need `M725_GUI_SEED_DEMO_BACKUPS=1`).
  Demo evidence: `captures/live-receiver-verification/gui-backups-profile-tools.png`,
  `gui-backups-profile-tools-narrow.png`, `gui-backups-profile-tools-dark.png`,
  `gui-rename-profile.png`, `gui-copy-profile.png`,
  `gui-confirm-reset-profile.png`, `gui-export-profile.png`,
  `gui-export-profile-dark.png`, `gui-import-profile.png` (demo only).
- Original app evidence: decompiled `0x46ed50` add, `0x46edb0` delete,
  `0x46ede0` copy, `0x46f9c0` reset, `0x46ee40` import, `0x46f080` export,
  `0x46f5b0` rename, export writer `0x40c940`; `DeviceProfile.xml` and
  `lan_en.xml` labels/messages (`Reset to default settings?`, forbidden-char
  message, etc.). The original app's profile-linker controls are inside a
  hidden block and remain unsupported.

### Quick mouse setup

- `crates/m725-gui/src/mouse_setup.rs`: `open_mouse_properties()` spawns
  `rundll32.exe shell32.dll,Control_RunDLL main.cpl @0` on Windows (the exact
  command the original app's `windowdeviceset_1` click handler runs through
  `ShellExecuteW(..., SW_SHOW)`), and returns a plain explanation on other
  platforms. Unit tests pin the program and arguments
  (`crates/m725-gui/tests/mouse_setup.rs`) and the module test.
- Performance page: new first section `QUICK MOUSE SETUP` ("Windows pointer,
  wheel and double-click settings") with a card titled `Windows Mouse
  Properties`, a short explanation that it changes Windows settings on this
  PC and not the mouse, and a secondary `Open mouse settings` button; hover
  tooltip shows the command. Success/failure is reported as a toast. On
  non-Windows the button is disabled with a note. The original XML's hidden
  inline sliders (`pointer_speed_slider` etc.) are vestigial and not
  reproduced. Nothing here talks to the mouse; no wire capture is needed.
- Demo evidence: `captures/live-receiver-verification/gui-performance-quick-mouse.png`,
  `gui-performance-quick-mouse-narrow.png`,
  `gui-performance-quick-mouse-dark.png`.

## Macro Management (2026-12-27)

Design: `docs/superpowers/specs/2026-12-27-gui-macro-management-design.md`
(approved as drafted); plan/ledger:
`docs/superpowers/plans/2026-12-27-macro-management.md` (+ `-ledger.md`);
wire evidence: `PROTOCOL.md` 5.5, `captures/m01`-`m09`, `m06b`/`m06c`,
`28_btn_macro`, `docs/macro-capture-plan.md`.

### Data and protocol

- `crates/m725-protocol/src/macros.rs`: `MacroEvent` (type 0x0A keyboard /
  0x01 mouse, `down` bit, HID usage/button, delay ms), `Macro`,
  `MacroRelease` (Regular, Release Stop, Press Down, Release Immediately,
  Repeat(1..=255)), `MacroRef`, `encode_macro_ref`/`decode_macro_ref`
  (`70 II MM` / `71 II NN`), `build_macro_payload` (whole list, zeroed
  scratch bytes, 512-byte `MACRO_PAYLOAD_MAX` cap, refuses empty list and
  invalid events), support levels (`macro_event_support`: keyboard a/b/c and
  mouse 1/2 Confirmed, everything else Experimental), labels, the 106-key
  `KEYBOARD_KEYS` table and `MACRO_MODIFIER_KEYS` (Ctrl/Shift/Alt/Win usages
  0xE0..=0xE3).
- `crates/m725-protocol/src/macro_file.rs`: local library v1 JSON
  (`Format: "m725-control-macros"`) read/format/write helpers and `.mac`
  single-macro read/format helpers.
- `crates/m725-device/src/session.rs`: `Link::upload_macros` (receiver
  24-byte `op15` chunks, wired single packet <= 56 bytes, aborts without
  `op02` on failure; `SessionError::Macro`), plus `op15` shapes in
  `write_macro_chunks_for`.
- `crates/m725-cli`: `macro upload --file ...` and `keymap set --code
  macro:<index>:<mode>[:<rate>] --macros ...` (dry-run packets; `--apply`
  uploads the list before the key map; `--experimental` required for events
  outside the confirmed set).
- `crates/m725-gui/src/model.rs`: `Draft::set_macro_assignment`,
  `macro_usage`, `apply_macro_deleted` (resets referencing records to their
  factory defaults and renumbers later references), `macro_upload_pending`,
  `plan_macro_upload` (refuses unresolved references, unsupported shapes and
  over-cap or empty-list builds before anything is sent; attaches
  `macro_upload` when refs exist or a pending upload exists),
  `review_with_library`, library-aware labels and `macro_payload_changed`
  (compares payload bytes; renames are local only).
- Worker: `ApplyRequest.macro_upload`, `ApplyReport.macro_uploaded`; order is
  macro upload -> settings -> key map; demo worker records
  `last_macro_payload` / `"upload_macros"`.

### GUI

- Sidebar is now seven items: Overview, DPI presets, Performance, Buttons,
  **Macros** (`Icon::Macro`), Backups, About. Title `Macros`, subtitle
  "Record, edit and assign mouse macros.".
- Macros page (`page_macros`): two cards. Left `Stored macros` (count in
  macros, `New macro`, `Import...`, row list with names and step counts,
  `Export...`, `Delete`; empty text "No macros yet. Create one, then record
  keys or add steps."; empty state disables Export/Delete). Right `Macro
  editor` (Name field capped at 10 chars with inline empty/duplicate
  validation, caption `stored locally · not sent to the mouse`, `Save macro` /
  `Revert`, `STEPS` count, `Add step` / `Record` / `Clear steps`, steps table
  with `Keystroke`, `Action` (Down/Up), `Delay (ms)`, a 190 px scrolling list,
  selected-step frame with `Delete row`, inline `Key` chooser (mouse buttons,
  Ctrl/Shift/Alt/Win modifiers, curated keyboard groups), Down/Up toggle,
  `Delay` DragValue 0..=65535, `Move to top` / `Move up` / `Move down` /
  `Move to bottom`, and the assigned-buttons callout ending in "Upload the
  macro list to the mouse to apply edits." while a macro upload is pending).
  In the narrow window the editor actions move below the card title and the
  step strip stacks on two rows; table text rows are compact while
  interactive controls keep the 40 px token height.
- Recorder modal (`Record macro`): in-window capture only, no OS hook.
  Elapsed time, captured count, scrolling list of captured steps, `Cancel`
  and `Stop recording`; key presses/releases and left/right/middle pointer
  clicks inside the capture area are recorded; unsupported keys are skipped
  with the visible hint "This key is not in the supported table and was
  skipped"; capture stops at the 512-byte cap with "Macro list size limit
  reached". Modifiers are never synthesized - they are added as explicit
  steps in the editor. Escape is recordable while recording and does not
  close the modal; closing clears the recorder.
- Delete confirm modal warns how many buttons reference the macro and that
  they reset to their defaults on Apply. Export/Import use the per-user
  exports folder with collision-safe names. Corrupt library files show the
  error callout with `Reload library` and disable editing.
- Buttons page: `Macro` chooser group after Office Key listing stored macros
  by name (empty group body "No stored macros - create one on the Macros
  page."); choosing one assigns index + Regular (`70 II 00`). Rows with a
  decoded macro ref show `Macro <name> · <release>` (or `Macro #<n>
  <release> (not in library)`), and the inline `Macro timing` frame with the
  `Release` chooser (five original combo labels) and, only for the repeat
  mode, `Rate` 1..=255. Unsupported `70`/`71` shapes keep `0xNNNNNN
  (unknown)` and the read-only Preserved path.
- Action bar: a pending macro upload appears as a `Macro list upload` chip
  and adds one to the pending count when `macro_upload_pending`; Apply
  validates via `plan_macro_upload` first and sends nothing on error; the
  success toast/detail includes `Macro list uploaded (N bytes)` and updates
  `applied_library`. Discard also restores the library (memory + file) to
  `applied_library` and drops unsaved editor edits; unassigned library edits
  are not pending and are left alone.
- `Page::Macros` has no page defaults (`has_page_defaults` false; footer is
  colophon only).

### Demo verification (2026-12-27)

Screenshots in `captures/live-receiver-verification/` captured with
`M725_GUI_DEMO=1` and a temp `M725_GUI_DATA_DIR` (never hardware):
`gui-macros.png`, `gui-macros-narrow.png` (960x640), `gui-macros-dark.png`,
`gui-macros-editor.png` (unsaved delay edit, step 2 selected),
`gui-macros-recorder.png`, `gui-macros-empty.png`, `gui-macros-corrupt.png`,
`gui-buttons-macro-group.png` (rows 0-1 assigned Release Stop / 3 times with
inline timing). Inspected for clipping/overlap: the light and dark Macros
page fit the default viewport with the selected-step editor open; the narrow
window scrolls vertically like the other pages and keeps the editor actions
right-aligned under the title; step-table columns align and never overflow
the card.

## Overview polish: macro names, battery chip and app icon (2026-12-27)

Requested follow-up after the macro work:

- Overview button callouts now resolve macro references through the local
  macro library (`overview_data(draft, library, backups, profiles)` uses
  `code_display_with_library`), so Forward/Back show e.g.
  `Macro macro_1 · Release Stop` instead of `0x700001 (unknown)`; missing
  library entries read `Macro #<n> <release> (not in library)`. New scenario
  `overview-macro` assigns records 3 and 4 to the seeded demo macros.
- Battery chip enlarged and brightened (see the Overview bullet above):
  32px chip, 22px battery/bolt glyph at 2.0px stroke, strong 14px label,
  `BORDER_STRONG()` outline and a level-coloured fill bar/bolt
  (`battery_charge_color`: error ≤15%, warning ≤30%, success otherwise).
- App icon: `crates/m725-gui/assets/m725.ico` (multi-size entries from the
  approved mark PNG) + `assets/m725-icon.res` linked by the new std-only
  `crates/m725-gui/build.rs` on Windows MSVC, so the `.exe` carries the icon
  resource (Explorer/taskbar/shortcut icon); the existing runtime window icon
  via `ViewportBuilder::with_icon` is unchanged. No new crates/dependencies.
- Demo captures (temp `M725_GUI_DATA_DIR`, no hardware):
  `gui-overview-macro.png` (light), `gui-overview-macro-dark.png`,
  `gui-overview-macro-narrow.png` (960x640, compact `97%` chip),
  `gui-overview-battery-light.png`, `gui-overview-battery-dark.png`.
- Tests added: `overview_data_resolves_macro_names_and_missing_library_entries`,
  `battery_charge_color_moves_from_success_to_warning_and_error`,
  `enlarged_battery_fill_stays_clear_of_its_thicker_outline`; the battery
  fallback thresholds were updated for the larger chip.

## Records 6 and 7 hidden from the app UI (2026-12-27)

Requested follow-up: "remove record 6 and 7".

- **Buttons page**: `button_records(&keymap, &previous)` lists records 0–5
  plus any non-empty record from 8–41; records 6 and 7 are never listed.
  The section caption reads "Records 8-41 are empty on this mouse" or
  "First 6 records plus non-empty extras".
- **Overview**: the assigned count now covers records 0–5 only
  (`BUTTON_RECORD_COUNT = 6`), so the card shows "All buttons assigned" when
  the six physical buttons are mapped, otherwise "N of 6 buttons assigned".
- **Data and wire behaviour unchanged**: records 6 and 7 still live in the
  42-record key-map block with their unknown factory codes
  (`0xA03000`/`0xA03100`), are written back exactly as read, and Restore
  defaults restores those same factory values. The app never sends a new or
  zeroed code to records 6/7; the CLI/protocol keep addressing all 42 records.
- **Tests**: new `buttons_page_lists_six_buttons_skips_6_and_7_and_keeps_preserved_codes`
  (visible row order, extras 9/12 appended, 6/7 codes preserved after edit
  and after Restore defaults); the Overview tests now expect
  `assigned_primary == 6` and edit visible records only.
- **Demo captures** (no hardware, temp `M725_GUI_DATA_DIR`):
  `gui-buttons-six-records-light.png` (1120x1080 tall capture showing rows
  00–05 through "DPI cycle button" with nothing after), `-dark.png`,
  `-narrow.png` (960x640) and `gui-buttons-extras-light.png`
  (`buttons-extended`: "First 6 records plus non-empty extras", records
  8–10 still editable).

### Verification

- `cargo test --workspace`: 349 passed, 0 failed; `cargo check --workspace
  --all-targets`: clean, no warnings; `cargo build --workspace --release`:
  success. No leftover `m725-gui` or `m725-cli` processes.
- After the Overview polish (2026-12-27): `cargo test --workspace` 352 passed,
  0 failed (`m725-gui` 52 lib unit tests); `cargo check --workspace
  --all-targets` clean; `cargo build --workspace --release` success; the
  release exe reports the ID 1 `RT_GROUP_ICON` resource and extracts a 32x32
  icon.
- After hiding records 6/7 (2026-12-27): `cargo test --workspace` 353 passed,
  0 failed (`m725-gui` 53 lib unit tests); `cargo check --workspace
  --all-targets` clean; `cargo build --workspace --release` success;
  `dist/m725-gui.exe` restaged (9,490,944 bytes, single-file app).
- Live upload verified 2026-12-27 (CLI, receiver, user present; logs in
  `captures/live-receiver-verification/macro-upload-*.log`): 52-byte
  M4-equivalent list in 3 `op15` chunks (all echoed), record 3 Forward ->
  `macro_1` Release Stop (6 `op09` packets acknowledged; read-back stale as
  known), Forward button typed a single `a` in Notepad, baseline restored
  (`read-back verification: exact match`; Forward no longer typed). Not run
  from the GUI; automated tests use scripted transports and demo mode. Known
  limits: wired uploads above 56 bytes, empty-list (`M=0`) uploads, macro
  slot read-back/clear.
