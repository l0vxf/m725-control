# Macro Management design (2026-12-27) - APPROVED, IMPLEMENTED

Status: **approved as drafted by the user on 2026-12-27** ("Approve as
drafted"); **implemented 2026-12-27** per
`docs/superpowers/plans/2026-12-27-macro-management.md` (ledger:
`...-ledger.md`). Demo evidence: `captures/live-receiver-verification/gui-macros*.png`,
`gui-buttons-macro-group.png`; 349 workspace tests pass. Automated tests use
scripted transports. Live-verified 2026-12-27 over the 2.4 GHz receiver with
the CLI (user present): 52 B list in 3 `op15` chunks all echoed, record 3
`macro_1` Release Stop typed a single `a` on the Forward button, baseline
key map restored (read-back exact match); logs under
`captures/live-receiver-verification/macro-upload-*`.

Feature: #2 Macro Management (approved in principle 2026-12-27). Evidence:
`PROTOCOL.md` 5.5, `docs/macro-capture-plan.md` results, `captures/m01`-`m09`
(+`m06b`, `m06c`), `captures/28_btn_macro`, original exe `FUN_0049a7d0` /
`FUN_00451970`, original UI `MacroControl.xml` / `KeySetControl.xml` /
`lan_en.xml`.

## 1. Scope

In scope:

- Protocol: `0x15` whole-list payload builder, macro key-map code
  encode/decode (`70 II MM`, `71 II NN`, all five release modes), validation.
- Device: receiver (24-byte chunked) and wired (single packet) macro upload,
  plus upload-then-keymap write for assignment.
- Local macro library owned by M725 Control (create, record, edit steps,
  rename, delete, export `.mac`, import `.mac`), bound to no hardware.
- GUI: new seventh sidebar page **Macros** (library + step editor + recorder),
  and **Macro** entries with release-mode / rate controls in the Buttons
  chooser. Pending changes flow through the existing Apply / Discard bar.
- CLI (thin, dry-run first): upload a macro list file; assign macro codes via
  `keymap set --code macro:...`.
- Tests, demo scenarios/screenshots, docs.

Out of scope / not claimed:

- No global keyboard hook: recording captures keys typed inside the recorder
  panel only (see 5.3). Recorded modifiers are not synthesized automatically.
- No mouse-move ("Insert the mouse action") steps: disabled in the original
  M725 UI (`MacroControl.xml` `mouse_move_layout enabled="false"`).
- No macro read-back from the mouse (no read opcode was ever observed); the
  local library is the source of truth. Macro names/guids stay local.
- No reading/writing of the original app's profile folder
  (`%LOCALAPPDATA%\Redragon M725-LIT GAMING MOUSE`); our files live under our
  own data folder.
- No unobserved payload shapes: empty-list upload (`M=0`) and wired
  multi-packet `0x15` chunking stay unsupported until captured.
- Fixed-time/constant-delay recording mode and per-step mouse-move editing
  are not included.
- No new crates, dependencies or `Cargo.toml` edits; no `.impeccable`; UI
  tokens unchanged (4/8/12/16/24/32, type 24/14/12, 16 px icons at 1.6 px
  stroke, graphite/silver palette, 40 px controls); developer credit stays
  `mayzen`.

## 2. Protocol (`m725-protocol`, new `macros.rs`)

Pure data, no OS code:

```rust
pub struct MacroEvent { pub delay_ms: u16, pub code: u8, pub button: u8, pub down: bool }
// code = Type: 10 (0x0A) keyboard key, 1 (0x01) mouse button
// button = HID usage for keyboard, 1/2/3 for mouse left/right/middle
pub struct Macro { pub guid: String, pub name: String, pub events: Vec<MacroEvent> }
```

Wire-level `down` is bit 7 of the type byte (`code | 0x80`); name/guid are
never sent.

Builder `build_macro_payload(&[Macro]) -> Result<Vec<u8>, MacroError>` emits
the decoded 5.5 layout, little-endian, **zeroing every byte the original app
left uninitialized**:

- `u16 0x55AA`;
- `u16 total = 16 + 6*M + 4*E` (M macros, E total events);
- `u16 M`;
- 10 zero bytes (captured garbage, ignored by device; M4/M5/M6... differ
  only there);
- `M` u16 offsets: `offset[0] = 16 + 2*M`, `offset[i+1] = offset[i] + 4 + 4*events_i`;
- each macro block: `u16 event_count`, 2 zero pad bytes (captured garbage),
  then events `{ u16 delay_ms LE, u8 type | (down ? 0x80 : 0), u8 button }`.

Validation in the builder: `M >= 1` (empty-list upload unobserved -> error,
never sent); per-macro `events >= 1` for new saves; `M <= 255`; all lengths
fit `u16`; `delay_ms` is `u16`; `code` is 1 or 10; mouse buttons 1..=3;
keyboard buttons from the curated 106-key `KEYBOARD_KEYS` table or modifier
usages `0xE0..=0xE7` (Ctrl, Shift, Alt, LWin, RWin, RAlt, RCtrl — modifier
usages are uncaptured in macros, see evidence policy below);
**safety cap `total <= 512` bytes** (our own limit, not a measured device
limit: the original builder checks an unknown buffer-size field
`[app+0x153a]*0x80`; 512 is conservative and configurable in one constant).
Errors list the offending item and say nothing was sent.

Evidence levels: `0x15` layout + all five release modes are Confirmed.
Event kinds wire-captured: keyboard `a`/`b`/`c` (usages 4/5/6, type 10) and
mouse left/right (buttons 1/2, type 1). Every other keyboard key, mouse
middle (button 3), and modifier usages are `Support::Experimental`: enabled
in the GUI with plain labels (same policy as button actions), and accepted
by the CLI only with `--experimental` when the payload contains one.

Macro reference codes (new helpers, `KeyAction` untouched):

```rust
pub enum MacroRelease { Regular, ReleaseStop, PressDown, ReleaseImmediately, Repeat(u8) }
pub struct MacroRef { pub index: u8, pub release: MacroRelease }
pub fn decode_macro_ref(code: u32) -> Option<MacroRef>
pub fn encode_macro_ref(MacroRef) -> Result<u32, MacroError>
```

- `70 II 00` Regular, `70 II 01` Release Stop, `70 II 02` Press Down,
  `70 II 03` Release Immediately, `71 II NN` repeat NN times (NN 1..=255).
- `II` is the 0-based index in the uploaded list. Any other `70`/`71` shape
  is not decoded: kept as an unknown/unsupported code and preserved on read
  (never rewritten or silently reinterpreted).
- `decode_key_action` keeps returning `None` for macro codes; display code
  paths get an explicit macro-aware wrapper (section 5.4).

## 3. Device (`m725-device`)

`Link::upload_macros(&mut self, payload: &[u8]) -> Result<(), SessionError>`
with a pure chunk helper in `ops.rs`:

- Receiver (`LinkKind::Receiver`): chunks of 24 bytes (last chunk shorter),
  each `op15` request with offset 0, 24, 48...; sequence mirrors the captures
  (`m04`, `m08`): `opAA` -> `op03` 24@0 + 10@24 -> `opAA` -> `op01` ->
  `opAA` -> `op15` chunks -> `opAA` -> `op02`, same inter-step gap as
  `write_keymap`. On any failed chunk/step abort immediately, do not send
  `op02`. Every request is checksummed by the existing frame builder and its
  reply validated as the existing write path does.
- Wired (`LinkKind::Wired`): single `op15` packet at offset 0, payload
  `<= 56` bytes only (`28_btn_macro`: 34-byte read, `op01`, `op15`, `op02`).
  A larger payload returns an error before any packet is sent: wired
  chunking was never captured. User is told to connect the 2.4 GHz receiver
  or shorten the macro list.
- Assignment = `upload_macros(payload)` then the existing `write_keymap` in
  the same session. Both are confirmed sequences; note existing
  `write_keymap` sends the descriptor read twice where the macro captures
  show one — only confirmed packets are sent, no new shape is invented.
- Worker `ApplyRequest` gains `macro_upload: Option<Vec<u8>>`; `SessionSource`
  gains `upload_macros` (HidSource + test fakes). `apply_inner` order:
  macro upload -> settings write -> keymap write. A failed step aborts the
  rest and is reported as "Macro upload failed: ...". No read-back of macros
  exists; `ApplyReport` records whether a macro upload happened so the toast
  can say "Macro list uploaded (N bytes)".
- No change to `read_all`, `Backup` format, or the key-map read path.

## 4. Local macro library (`m725-gui`, new `macro_store.rs`)

- Location: `<data_dir>/macros/macros.json`, Windows
  `%LOCALAPPDATA%\M725Control\macros\macros.json`; `M725_GUI_DATA_DIR`
  overrides the base folder for demo runs exactly like backups/profiles.
- File format (versioned, zero-dependency JSON reader/writer, same style as
  `profile_store`):
  `{"Format":"m725-control-macros","Version":1,"Macros":[{"Guid":"...","MacroName":"macro_1","Events":[{"Action":"down","Button":4,"Delay":"453","Type":10}, ...]}]}`.
  List order is the macro index order sent on the wire. Event fields match
  the observed original `.mac` file names; `Delay` is a decimal string.
- `Guid` is a local timestamp id (`YYYY_MM_DD_HH_MM_SS_mmm`, like the original
  app), kept across renames, regenerated only if an import collides.
- Save is atomic (write temp file in the same folder, replace) and only
  touches our own folder. Missing file = empty library. Corrupt/unsupported
  file = library left byte-untouched, Macros page shows an error and refuses
  edits/Apply for macros until fixed (no data loss).
- Names: trimmed, 1..=10 characters (original edit `maxchar="10"`), unique
  case-insensitively, no control characters; default suggestion `macro_N`
  with the smallest free N. Names never go on the wire.
- Commit points: editor **Save macro** (new or edited name/steps), **Revert**
  (drop editor edits back to saved macro), **Delete** (confirm modal; see
  5.2), **Import** (add as new macro with unique name), **Export**.
- Per-macro export: writes the observed single-macro `.mac` JSON
  (`Events`, `Guid`, `MacroName`, `Version` 64) to a chosen/default path
  under `<data_dir>/exports/macros/<name>.mac`; never overwrites (create_new).
- Import: reads a `.mac` JSON file (ours or the original app's observed
  format), validates structure/types/buttons/limits, adds a new macro with a
  unique name (suffix `_2`, `_3`... if needed) and fresh Guid if colliding.
  Local only; no wire traffic.

## 5. GUI

### 5.1 Navigation and shell

- New page `Page::Macros`, sidebar order: Overview, Presets, Performance,
  Buttons, **Macros**, Backups, About. New `Icon::Macro` (16 px, 1.6 px
  stroke; simple list/play glyph) or an existing icon; nav label `Macros`,
  title `Macros`, subtitle "Record, edit and assign mouse macros.".
- `Page::ALL` length 6 -> 7; `pending_counts` array 7; `has_page_defaults`
  false for Macros (`[false,true,true,true,false,true,false]` for
  Overview, Presets, Performance, Buttons, Macros, Backups, About);
  `Scenario::Macros` (`"macros"`), plus `macros-empty` / `macros-buttons`
  demo scenarios.
- Macros page has no `Restore defaults` (factory reset never touches the
  library). `Read from mouse` stays global; it never alters the library.
- Demo mode stays hardware-free: seeded demo library only, Apply simulated as
  today.

### 5.2 Macros page layout

Two cards using existing `card_frame` / tokens:

- Left "Stored macros" card: list of names with step counts, `+ New macro`,
  `Import...`, `Export...`, `Delete` (Trash icon) for the selected macro;
  empty state text ("No macros yet. Create one, then record keys or add
  steps."). Selection with unsaved editor edits asks Save / Discard / Cancel.
- Right "Macro editor" card for the selected macro:
  - Name field (10 chars max, inline validation) and caption
    `stored locally · not sent to the mouse`.
  - Steps table: `Keystroke`, `Action` (Down/Up), `Delay (ms)` columns, one
    row per event; selected row editable: key/button selector, Down/Up
    toggle, delay DragValue 0..=65535. Row buttons: Move to top, Move up,
    Move down, Move to bottom, Delete row; toolbar `Clear steps` (empties
    the editor draft only; Revert restores).
  - `Add step` adds a Down row (default key `a`, delay 0); `Record` opens
    the recorder panel (5.3); `Save macro` / `Revert` commit/revert editor
    edits. Save is disabled when the macro is unchanged, invalid, or has no
    steps.
  - Footer callout when a saved macro is assigned: "Used by Forward
    (Release Stop). Upload the macro list to the mouse to apply edits."
- Delete: confirm modal. If the macro is referenced by any button in the
  current key-map draft: "Macro `name` is assigned to <n> button(s). They
  will be reset to their default actions when you click Apply." On confirm:
  remove from library, save, then for every record whose code is a macro ref
  to this index reset it to that record's factory default
  (`DEFAULT_KEYMAP_CODES[record]` for records 0..7, `0x000000` for records
  8..41), and decrement every remaining macro ref index above the deleted one
  (mirrors M8 where deleting the assigned `macro_two` reset record 4 to
  `10 08 00`). Renumbering/reset appears as pending key-map changes and goes
  to the mouse only via Apply. If the library becomes empty, no `0x15` is
  sent (M=0 unobserved; only the reset key map is written, like M9).
- Rename changes only local data (M7: no wire traffic; upload payload has no
  names). If a button references the renamed macro, nothing is pending for
  the rename itself.

### 5.3 Recorder (in-window, no global hook)

- `Record` opens a modal/panel; recording state shows elapsed time, captured
  step count, `Stop recording` and `Cancel` (cancel discards the capture
  draft). Clicking outside or closing the app does not leave a hook behind;
  there is no OS hook at all.
- While recording, the panel consumes key events delivered to our window and
  pointer clicks inside the capture area only:
  - key press/release -> keyboard event (Type 10) with the curated HID usage
    mapped from egui's key; unmapped keys are ignored with a visible hint
    ("This key is not in the supported table and was skipped");
  - primary/secondary/auxiliary click in the capture area -> mouse button
    event (Type 1) for buttons 1/2/3 (3 is Experimental);
  - delay = measured milliseconds since the previous captured event (first
    event: since recording started), rounded to nearest ms, clamped to
    0..=65535;
  - capture stops appending at the 512-byte payload cap and shows "Macro
    list size limit reached".
- Modifier keys (Ctrl/Shift/Alt/Win) and any held-modifier chords are added
  explicitly as Down/Up rows in the step editor (selectable keys `Ctrl`,
  `Shift`, `Alt`, `Win`, usages `0xE0..=0xE3`; marked unverified in docs and
  CLI-gated). The recorder does not synthesize modifier events.
- Recording only modifies the local editor draft; no mouse traffic happens
  while recording, and nothing is saved until Save macro/Apply.

### 5.4 Buttons chooser, labels and review

- `ActionChoice::Macro(index)` added; chooser gains a `Macro` group (after
  Keyboard) listing every stored macro by name; with an empty library the
  group body shows a muted "No stored macros - create one on the Macros
  page." and no selectable entry. Selecting an entry sets the record to
  `70 II 00` (Regular) via new `Draft::set_macro_assignment(record, index,
  release)`.
- When a record holds a decoded macro ref, the row shows inline controls:
  `Release` chooser with the five original combo labels — `Regular`,
  `Release Stop`, `Press Down`, `Release Immediately`, `Stop after the
  specified number of times` — and, only for the last, `Rate` number input
  1..=255. Changes call `set_macro_assignment` with the same index.
- Row display: `Macro <name> · Regular` / `Release Stop` / `Press Down` /
  `Release Immediately` / `N times`; if the index is missing from the local
  library: `Macro #<index> <release> (not in library)`; invalid `70`/`71`
  shapes: existing `0xNNNNNN (unknown)` style and preserved as read.
  Review/action-bar labels use the same resolver.
- Existing hint text on Buttons changes from "macros stay preserved as read"
  to explain that macros are assigned under the Macro group and managed on
  the Macros page; unknown factory codes and unsupported macro shapes are
  still preserved.

### 5.5 Pending changes, Apply and Discard

- `Draft` keeps `previous_keymap`/`keymap_target` semantics; macro codes are
  written by `set_macro_assignment` only (no `KeyAction` change). Review
  labels resolve macro names from the library.
- Local library Save/Delete is written to disk immediately but is **not** a
  mouse write. The mouse is only written by Apply (or discard-safe
  equivalents). Track `applied_library` = the library as of load or last
  successful upload. A pending macro upload exists when the current library
  payload differs from `applied_library` **and** the current key-map draft
  contains at least one valid macro reference.
- Apply rules (computed in `apply_pending`, validated before queuing so
  nothing is sent on error):
  1. If the key map will be written:
     - target contains any `70`/`71` code that is not a valid decoded ref to
       an existing library macro (index out of range or unsupported shape)
       -> refuse with inline error naming the record and macro index; user
       must reassign that button or import/create the macro first.
     - target contains >= 1 valid macro ref -> build the whole library
       payload and attach it as `macro_upload` (upload happens before the
       key-map write in the same session; even if the library did not
       change, mirroring M4-M6c where every assignment/mode change re-sent
       the list). If the library is empty or exceeds the payload cap ->
       refuse.
     - target has no macro refs -> no `macro_upload` (matches M9: removing
       the last macro assignment writes only the key map).
  2. Else (only a macro upload is pending): attach `macro_upload` for the
     current library; no key-map write.
  3. Settings writes remain independent; execution order is macro upload,
     settings, keymap.
- Apply bar: pending indicator counts draft changes plus one item
  `Macro list upload` when a macro upload is pending; Apply enabled when
  either exists.
- Discard: reverts draft edits as today; if a macro upload is pending, also
  restores the local library (memory + `macros.json`) to `applied_library`
  and discards unsaved editor edits. Unassigned library edits are never
  pending and are not touched by Discard.
- On successful Apply: `applied_library` becomes the current library; toast
  notes `Macro list uploaded (N bytes)` when applicable. On failure: nothing
  after the failed step is written, pending state remains, error shown.
- Backups: format unchanged. Restoring/loading a backup or factory defaults
  that puts macro codes into the draft follows the same Apply rules; with a
  missing/insufficient library Apply is refused with the message above
  until macros are created/imported or those buttons reassigned. Factory
  reset never deletes library macros; its key map has no macro refs so it
  sends no `0x15`.

## 6. CLI (`m725-cli`)

Same dry-run-first convention; no hardware in tests.

- `m725-cli macro upload --file <macros.json> [--link auto|wired|receiver]
  [--experimental] [--apply]`: reads a library file (same format as 4) or a
  single `.mac` file (treated as a one-macro library), builds the payload,
  prints payload hex/size/count/events and the `op15` chunk packets for the
  active link (receiver 24-byte chunks; wired single packet <= 56 B, larger
  refused), then with `--apply` uploads via `Link::upload_macros` and
  reports chunks echoed. `--experimental` required when any event is outside
  the confirmed set (keyboard a/b/c, mouse 1/2).
- `m725-cli keymap set --record N --code macro:<index>:<mode>[:<rate>]
  --macros <macros.json> [--experimental] [--apply]`: modes `regular`,
  `stop`, `down`, `immediate`, `times:<1..255>`. A macro target requires
  `--macros`; the index must exist in that file; dry run prints the payload +
  `op15` packets followed by `op09` packets; `--apply` uploads macros first,
  then writes the key map and checks read-back as today (existing stale-read
  caveat). Non-macro `keymap set` is unchanged.
- Help/error text lists the new forms; no other CLI command changes.

## 7. Tests, demo and docs

- `m725-protocol` unit tests: builder byte-exact vectors from M2 (30 B), M3
  (46 B), M4 (52 B), 28_btn_macro (38 B, mouse events) with zeroed scratch
  bytes; offsets formula for 1..3 macros; all five release modes
  encode/decode; invalid mode/shape not decoded; validation errors (empty
  list, empty macro, bad type/button/usage, >512 B, u16 bounds).
- `m725-device` tests with fake transport: exact receiver sequence
  (`opAA`, `op03` 24+10, `opAA`, `op01`, `opAA`, `op15` chunks at 24 B,
  `opAA`, `op02`), wired single packet <= 56 B, >56 B wired error sends
  nothing, failed chunk aborts without `op02`, upload-then-keymap order in
  worker apply, failure stops later writes.
- `m725-gui` tests: library JSON round trip, missing/corrupt handling,
  atomic save path under `M725_GUI_DATA_DIR`, name rules, delete reset +
  renumber on `Draft`, pending macro upload rules (with/without refs,
  unresolved refs refused), Apply request contents, review labels, chooser
  choices including empty library, recorder mapping/delay logic (pure helper
  tested without GUI input), scenario parsing, 7-page arrays.
- `m725-cli` tests: parse forms, file validation, `--experimental` gating,
  dry-run packets, apply packet order through a fake source if the CLI test
  harness supports it (else pure plan functions).
- Demo captures under `captures/live-receiver-verification/`: `gui-macros.png`
  (+ `-narrow` 960x640, `-dark`), `gui-macros-editor.png`,
  `gui-macros-recorder.png`, `gui-buttons-macro-group.png`; demo only, no
  hardware writes. Inspect each for clipping/overlap.
- Docs after implementation: `PROTOCOL.md` 5.5 "not implemented" -> implemented
  notes, `PRODUCT.md`, `docs/phase6-gui.md`, `docs/parity-capture-findings.md`,
  `captures/INDEX.md`, plan + ledger, this spec's status.
- Gates: `cargo test --workspace`, `cargo check --workspace --all-targets`,
  `cargo build --workspace --release`; no leftover `m725-gui`/`m725-cli`
  processes; `.impeccable` absent.
- Live hardware test of upload/assignment is optional and only with the user
  present; automated tests never open a device.

## 8. Known limitations to document

- Wired upload only up to 56 bytes (larger lists need the 2.4 GHz receiver).
- Payload cap 512 bytes is our safety limit; large-list device behaviour was
  not probed.
- No read-back/clear opcode; deleting the last library macro sends no `0x15`,
  so an unreferenced old list may remain in the device (documented residual,
  like the capture session).
- Device persistence across reconnect/power-cycle is untested.
- Modifier keys and non-captured keys/mouse buttons are Experimental in the
  CLI; recording is in-window only.

## 9. Decisions requested

1. Approve this design as written (in-window recorder with manual modifier
   steps, local library under `%LOCALAPPDATA%\M725Control\macros`, 512-byte
   safety cap, wired limit 56 B, Apply rules in 5.5, thin CLI in section 6).
2. Or request changes / defer parts (e.g. CLI, `.mac` export/import, or
   recorder) before implementation. No macro code is written until approved.
