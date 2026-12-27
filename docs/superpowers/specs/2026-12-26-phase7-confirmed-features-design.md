# Phase 7 confirmed features design - polling, debounce, sleep and expanded button functions

Status: **approved and implemented (2026-12-26)**.
Chosen scope: **Approach B - confirmed features plus focused Experimental
extensions**; macros remain out of scope.

Implementation: completed 2026-12-26 per the implementation plan
`docs/superpowers/plans/2026-12-26-phase7-confirmed-features.md` (Tasks 1-9).
Record: `docs/phase7-implementation.md`; GUI behaviour and demo screenshot
results: `docs/phase6-gui.md` ("Phase 7 confirmed features"); capture
findings status: `docs/parity-capture-findings.md`. Final verification:
`cargo test --workspace` 200 passed, 0 failed (199 at the end of Task 9; the
final review fix wave added one model test); `cargo build --workspace
--release` succeeded with no warnings; no new dependencies and no Cargo.toml
changes. No live mouse commands or hardware writes were run in the
implementation pass; after separate explicit user approval, live CLI and GUI
hardware sessions were run on 2026-12-26 and the mouse was restored with the
baseline key-map block written and acknowledged (fresh backup read back
byte-identical; see `docs/phase7-implementation.md`, "Live hardware
verification"). Physical button-press confirmation was obtained on the
Forward side button for Volume + (Windows volume 40% -> 44%), keyboard A
(typed `a`), Ctrl+B (Ctrl+B key-down) and Fire 50 ms / 2 keys (two left
clicks 55 ms apart); other remapped actions, keyboard combos and Fire
parameters were not physically observed. The Windows UI Automation tree was
inspected and its accessible-name/range gaps fixed; a real screen-reader
speech session (skipped by the user) and Linux (no WSL or Linux target
installed) remain unverified. Stale key-map read-back is never treated as
verification of a write.
The approved design content below is unchanged apart from the bracketed
implementation-status notes in Context.

> **Later GUI revision (2026-12-26):** the GUI-only decisions below were
> superseded by an approved change: no Experimental toggle or evidence
> labels in the GUI, no review modal (Apply writes pending edits directly),
> Restore/Load write immediately (pending-edit confirmation kept), and
> backups are manual only with per-backup Delete after confirmation. The
> protocol and CLI parts of this design still stand (CLI keeps
> `--experimental`, protocol keeps evidence metadata). Current GUI behaviour:
> `docs/phase6-gui.md`, "Current GUI behaviour (2026-12-26 revision)".

## Context

The passive capture session (`09`-`39`) confirmed the wire encoding for the
features left out of the parity pass. Evidence is in
`docs/parity-capture-findings.md`, `PROTOCOL.md` (5.1, 5.2, 5.5, Appendix A) and
`captures/INDEX.md`. When this design was approved no production code had
changed for these findings. The wire encodings below were the approved
implementation contract.

At approval time the workspace had a safe pipeline built for Phase 5/6:

- `m725-protocol` held pure block types and encoders. It knew only 500/1000 Hz
  polling and six mouse/DPI key codes. (Implemented after approval: all four
  rates, debounce, sleep timers and the typed key-action codec - see
  `docs/phase7-implementation.md`.)
- `m725-cli` turns edits into block diffs and packets, with dry-run by default
  and `--experimental` gating for unverified writes.
- `m725-gui` edits a `Draft` (target blocks against the last read blocks),
  gates everything behind a review dialog with exact byte diffs and packets,
  writes a pre-apply backup, and treats key-map read-back honestly. Demo
  scenarios and screenshots are its hardware-free visual proof.
- `m725-device` / the GUI worker already write the 86-byte settings block and
  126-byte key-map block through the captured `op06` / `op09` shapes. The new
  features need no new opcode, chunk shape, dependency, or write path.

## Intent

Make the replacement app genuinely useful for the controls the original app
offered and the captures now confirm: all four USB polling rates, debounce,
all four sleep timers, Fire keys, standard keyboard keys, multimedia keys,
system functions, Office keys, and the captured sample values. Be equally
clear about what remains unverified and keep extrapolated writes behind the
existing Experimental opt-in.

## Goals

1. Expose every captured value and action through the GUI and CLI using the
   existing review/backup/apply pipeline.
2. Allow a focused, useful set of extensions behind Experimental controls:
   - the original app's full sleep timer option lists (direct minutes),
   - custom Fire interval/key-count values,
   - the standard USB HID keyboard key set, modifier combinations, and Win
     modifier.
3. Preserve every unknown or unsupported byte/code verbatim on read and never
   offer it for writing.
4. Label confirmed, existing live-tested experimental, and newly extrapolated
   experimental choices differently, and show exact packet/diff review as
   today.
5. Keep macros, unverified multimedia/system/Office entries, wireless mode,
   and unobserved opcodes unavailable.

## Non-goals

- Macro creation, upload (`0x15`), assignment (`0x70 00 00`), or slot
  management. `0x15` must not be added to any request builder.
- Multimedia entries other than Play/Pause and Volume +; System Function
  values other than Sleep, Wake Up and Power; Office actions other than Copy
  and Undo.
- Selecting arbitrary raw 24-bit codes or arbitrary HID usages outside the
  reviewed tables; no raw-code text entry in the GUI.
- Wireless/dongle mode, firmware/bootloader/reset, polling/debounce values
  outside the confirmed sets, or changing DPI/lighting existing behaviour.
- Adding dependencies or redesigning the app shell/look.

## Anti-goals (failure even if code compiles)

- Sending any unobserved opcode or shape, or treating `0x15`/macro codes as
  writable.
- Silently clamping, dropping, or rewriting unknown settings bytes or unknown
  key-map codes during read-modify-write.
- Labelling an extrapolated keyboard key, Win modifier, sleep option, or
  custom Fire parameter as "confirmed".
- Allowing a CLI hex code or GUI value to bypass the normal/Experimental
  boundary.
- Claiming stale key-map read-back verifies a write.

## Approaches considered

| Approach | What it offers | Trade-off |
|---|---|---|
| A. Confirmed only | Only literally captured values/codes; no extrapolation, even behind Experimental | Smallest risk, but sparse keyboard picker (only A and three B combinations) and two fixed Fire samples feels like a demo. |
| **B. Confirmed + focused Experimental extensions (chosen)** | All captured features normally; Experimental unlocks standard keyboard table/Win, remaining original sleep options, and custom Fire parameters | Useful keyboard/fire UI with every extrapolated write opt-in and labelled; does not claim parity for untested multimedia/system/Office entries. |
| C. Broader parity | B plus unverified multimedia/system/Office entries and wider tables behind Experimental | Larger unverified surface and UI/test work with weaker evidence than our captures. |

Architecture choice: extend the existing pure protocol types, draft/review
model, and CLI plan helpers. A generic raw-code editor or a parallel write path
would be smaller in code but weaker in safety and honesty, so it is rejected.

## Design by layer

### 1. Settings protocol (`m725-protocol::settings`)

**Polling.** Extend `PollingRate` to four codes: `Hz125` (`0x00`), `Hz250`
(`0x01`), `Hz500` (`0x02`), `Hz1000` (`0x03`), with matching `hz()` and
`from_code`. Other raw codes still decode to `None`, are preserved verbatim,
and can only be replaced by an explicit user choice.

**Debounce.** Add constants for the absolute offsets: sleep bytes **77, 78,
79, 80** (BT Level 1, BT Level 2, 2.4G Level 1, 2.4G Level 2) and debounce
byte **81**. Add `Debounce { Ms6, Ms8, Ms12 }` with codes `0x00`, `0x01`,
`0x02` and `ms()`. `SettingsBlock` gets `debounce_raw()`, `debounce() ->
Option<Debounce>` and `set_debounce(Debounce)`, touching only byte 81. Unknown
codes read back as `None`/unknown and are preserved.

**Sleep timers.** Add `SleepField { BtLevel1, BtLevel2, G24Level1, G24Level2 }`
mapping to bytes 77..80, and a fixed option table (minutes, confirmed flag):

| Field | Byte | Original option list | Captured / confirmed |
|---|---:|---|---|
| Bluetooth Level 1 | 77 | 1, 2, 3, 5, 10, 15 | 3, 5, 10, 15 |
| Bluetooth Level 2 | 78 | 1, 2, 3, 5, 10, 15, 30 | 10, 15, 30 |
| 2.4G Level 1 | 79 | 1, 2, 3, 5, 10, 15 | 3, 5 |
| 2.4G Level 2 | 80 | 1, 2, 3, 5, 10, 15, 30 | 10, 15 |

Direct minute encoding is confirmed on the values above; options listed as not
confirmed come from the original app's static option lists and require an
explicit Experimental setter. Accessors: `sleep_minutes(field) -> u8`,
`set_sleep_minutes(field, minutes)` (confirmed options only) and
`set_sleep_minutes_unverified(field, minutes)` (any option in that field's
original list, never arbitrary bytes). A raw read value that is not in the
option list stays untouched and is shown as unlisted; it is never clamped.
Errors distinguish "not an option for this field" from "option not captured".

**Write template.** Keep the existing `write_bytes()` template (`03 03` at
bytes 61-62 and 70-71) unchanged; it matches every captured original-app
write. Every other byte outside the edited field is copied from the read block
verbatim. No other tail-field meanings are invented.

### 2. Key-map protocol (`m725-protocol::keymap`)

Replace the "one flat static table of six codes" assumption with a typed
action model plus a central codec. `KeyMapBlock` itself keeps storing raw
3-byte records and `set_code` keeps byte-level preservation; new helpers encode,
decode and classify actions.

**Typed actions and wire layouts (all from `PROTOCOL.md` 5.2):**

| Action | Wire bytes | Code / layout | Evidence | Gate |
|---|---|---|---|---|
| Mouse: Left, Middle, Right, Back, Forward | `10 01/04/02/08/10 00` | existing fixed codes | Left/Forward confirmed; Right/Middle/Back live-tested | Confirmed; live-tested needs Experimental as today |
| DPI Cycle | `13 03 00` | `0x130300` | confirmed | Confirmed |
| Fire | `14 II NN` | interval ms u8, key count u8 | layout confirmed; `14 32 02` (50 ms/2), `14 0A 03` (10 ms/3) captured | Captured pairs normal; any other non-zero interval/count 1..=255 Experimental |
| Keyboard | `20 MM UU` | modifiers byte, USB HID usage | `00 04` (A), `01 05` (Ctrl+B), `02 05` (Shift+B), `04 05` (Alt+B) captured; bits Ctrl `01`, Shift `02`, Alt `04`; Win `08` inferred | Captured four normal; all other modifier/usage combinations Experimental |
| Multimedia | `30 LL HH` | u16 LE consumer usage in bytes 1-2 | Play/Pause `30 CD 00` (`0x00CD`), Volume + `30 E9 00` (`0x00E9`) captured | Confirmed; no other usages offered |
| System Function | `40 SS 00` | subcode byte | Sleep `40 01 00`, Wake Up `40 02 00`, Power `40 04 00` captured | Confirmed; no other subcodes offered |
| Office | `20 10 UU` | marker `0x10`, letter usage | Copy `20 10 06`, Undo `20 10 1D` captured | Confirmed; no other Office actions offered |
| Macro | `70 00 00` / other | macro reference seen once | not usable without `0x15` | Never offered; preserved read-only |

**Decoding and disambiguation.**

- `0x20` with modifier byte `0x10` is Office. `0x20` with modifier byte
  `0x00..=0x0F` is Keyboard. Other `0x20` codes are unsupported/read-only.
- Keyboard modifier bits are Ctrl `0x01`, Shift `0x02`, Alt `0x04`, Win
  `0x08` (Win experimental only). Any combination of those bits is encodable,
  but only the four captured combinations are normal; all others are
  Experimental.
- Keyboard usages come from a curated standard USB HID Keyboard usage table:
  - letters A-Z, digits 0-9;
  - Enter, Escape, Backspace, Tab, Space, Minus, Equal, Left/Right Bracket,
    Backslash, Semicolon, Quote, Grave, Comma, Period, Slash, Caps Lock;
  - F1-F12, Print Screen, Scroll Lock, Pause, Insert, Home, Page Up, Delete,
    End, Page Down, Right/Left/Down/Up arrows, Num Lock.
  Any usage outside this table is unsupported/read-only. Names are lowercase
  CLI identifiers (`a`..`z`, `0`..`9`, `enter`, `escape`, `backspace`, `tab`,
  `space`, `minus`, `equal`, `left-bracket`, `right-bracket`, `backslash`,
  `semicolon`, `quote`, `grave`, `comma`, `period`, `slash`, `caps-lock`,
  `f1`..`f12`, `print-screen`, `scroll-lock`, `pause`, `insert`, `home`,
  `page-up`, `delete`, `end`, `page-down`, `right`, `left`, `down`, `up`,
  `num-lock`); display labels use normal key names (`A`, `Enter`, `F1`,
  `Left Arrow`, etc.).
- Fire rejects interval 0 or key count 0; both are `u8` non-zero. Only the two
  captured pairs are normal; all other values need Experimental.
- Multimedia and System decode only the exact confirmed codes as writable
  actions; Office decodes only Copy and Undo as writable. Other codes with
  these prefixes remain preserved and read-only, not rounded into an action.

**Evidence labels.** Use three distinct user-facing levels while keeping
writes gated on "not confirmed":
- **confirmed** - captured and writable without opt-in;
- **live-tested** - existing Right/Middle/Back mouse mappings, as today
  (Experimental opt-in);
- **experimental** - newly extrapolated keyboard/Win/Fire/sleep choices
  (Experimental opt-in), described as "not individually captured" where shown.
The exact Rust enum/field names are left to the builder, but the three labels
must stay distinguishable in GUI and CLI output. A central decoder/support
check must be the single source of truth for GUI, CLI, and raw-hex resolution.

**Preservation rule.** Unknown codes, unsupported prefixes, macro references
and unconfirmed usages inside an otherwise-recognised shape are never modified
unless the user explicitly replaces that record with an allowed action. Other
records and bytes are passed through by `KeyMapBlock`.

### 3. Draft / review model (`m725-gui::model`)

Add draft accessors and setters mirroring the protocol, with all validation
and Experimental gating in the model (UI only renders results):

- `debounce`, `base_debounce`, `set_debounce`; `sleep_minutes(field)`,
  `base_sleep_minutes(field)`, `set_sleep_minutes(field, minutes)` checking
  confirmed vs experimental option lists. Reverting to the base removes the
  need for Experimental.
- `set_fire(record, interval_ms, count)` and `set_keyboard(record,
  modifiers, usage)` (or an equivalent typed-action setter) using the central
  decoder; reject unavailable codes, require Experimental for extrapolated
  ones. Existing fixed-action selection continues through `set_key` or a
  typed wrapper; the old public behaviour for existing codes stays intact.
- `pending_experimental` includes any pending unconfirmed sleep option, any
  pending custom Fire pair, and any pending non-captured keyboard action, in
  addition to existing RGB/extended DPI/live-tested codes. Turning
  Experimental off is still refused while such edits remain.
- `review()` adds human-readable lines for Debounce and each sleep field
  (with `[experimental]` suffix where applicable) and friendly descriptions
  for all new key actions (`Fire 50 ms / 2 keys`, `Fire 10 ms / 4 keys
  [experimental]`, `Keyboard A`, `Keyboard Ctrl + B`, `Keyboard Win + A
  [experimental]`, `Play/Pause`, `Volume +`, `Sleep`, `Wake Up`, `Power`,
  `Copy`, `Undo`). Unknown/preserved values show raw hex as before.
- Review warnings: keep the stale key-map read-back warning and left-click
  warning unchanged; broaden the experimental warning to mention uncaptured
  sleep options, custom Fire parameters, and standard-HID keyboard keys/Win.
  Diff byte listings and packets continue to come from the existing generic
  helpers.

No worker or device-layer changes are needed for these features. The worker
still writes the full settings block/`op09` key-map block via the same
captured shapes, saves the backup in the app layer, and reports read-back
honestly.

### 4. GUI (`m725-gui::app`, widgets, demo)

**Performance page** (scrollable as needed, 780 px content column, 960x640
minimum):

- **Polling rate**: replace the two rows with four selectable rows in order
  125 Hz, 250 Hz, 500 Hz, 1,000 Hz. 500 Hz keeps the "Factory default"
  descriptor and the previous-setting marker still follows the base block.
  Unknown raw codes leave no row selected; choosing a row overwrites the raw
  code as an explicit edit.
- **Debounce**: add a section with 6 ms, 8 ms, 12 ms selectable rows (8 ms
  marked factory default). All three are confirmed.
- **Sleep timers**: add a section with four compact rows (Bluetooth Level 1,
  Bluetooth Level 2, 2.4G Level 1, 2.4G Level 2). Each row has the label, a
  ComboBox showing the current value (`3 min`, or `Unknown (0xNN)`, or an
  unlisted raw value marked preserved), and a `was N min` hint when dirty.
  Options are the original list for that field; uncaptured options are disabled
  and suffixed `· experimental` unless Experimental controls are on. An
  unlisted stored value stays in the selected text and is preserved unless the
  user picks another option.
- Replace the old "Not available in this build" callout with a calm info note
  explaining that options marked experimental were not individually captured
  (and that other timer values are not offered). No "Not available" list is
  left on this page for captured features.
- Sidebar Experimental description is updated to mention uncaptured sleep
  options, custom Fire parameters, and standard keyboard keys/Win.

**Buttons page**:

- Each record row keeps its index badge, physical label, Modified chip,
  Preserved/read-only handling for unsupported codes, hex/meta line, `was`
  hint, and right-aligned action chooser. Group dropdown choices by category
  with muted separators/headings:
  - Mouse & DPI: existing six actions;
  - Fire key: the two captured presets, and with Experimental on a `Fire
    custom...` / inline parameter editor;
  - Keyboard: the four captured actions, and with Experimental on a keyboard
    editor;
  - Multimedia: Play/Pause, Volume +;
  - System Function: Sleep, Wake Up, Power;
  - Office Key: Copy, Undo.
- **Inline Fire editor** (shown below a record whose current action is Fire
  when Experimental is on): two numeric fields/drag values for Interval (ms,
  1..=255) and Key count (1..=255), updating the draft through the typed
  setter and validating inline. With Experimental off, captured Fire presets
  remain selectable; an uncaptured stored Fire action is shown selected with
  an experimental note and preserved unless replaced by an allowed choice.
- **Inline keyboard editor** (shown when the current action is Keyboard and
  Experimental is on): Ctrl/Shift/Alt/Win modifier checkboxes (Win marked
  experimental) and a key chooser using the curated table, grouped for
  readability (letters, digits, editing/navigation, function keys, symbols).
  With Experimental off only the four captured actions are selectable; an
  uncaptured stored keyboard action shows its decoded label plus experimental
  note, is preserved, and can only be replaced by an allowed choice.
- Unknown/unsupported/macro codes remain read-only "Preserved" rows; no
  dropdown is shown for them. Changing another record never alters them.
- The bottom callout is rewritten honestly: macros remain unavailable (no
  upload support); other Multimedia/System/Office entries and HID keys outside
  the curated table are not offered; Experimental controls unlock the
  documented subset and all extrapolated writes are labelled. Keep the
  existing persistent stale read-back warning and left-click warning.
- Existing review modal automatically shows the new labels/diffs/warnings;
  update its experimental warning text (see model).

**Demo hooks and scenarios** (for hardware-free visual verification):

- Update `performance` to show the new page.
- Add a dirty performance scenario (e.g. `performance-dirty`) with
  Experimental on, a confirmed polling/debounce/sleep change and an
  experimental sleep option, to show badges, "was" hints, enabled/disabled
  option states and the review dialog wording.
- Keep/update `buttons`; add an extended buttons scenario (e.g.
  `buttons-extended`) that shows representative Fire, Keyboard, Multimedia,
  System and Office assignments, including the inline Fire and keyboard
  editors and a preserved unsupported record. Do not apply these demo edits.
- Scenario parsing tests and existing demo scenarios must keep working.

### 5. CLI (`m725-cli`)

Mirror the same validation and gating through shared protocol/model helpers.
Existing dry-run-by-default, `--apply`, exact diff/packet print, pre-apply
read-back reporting, and exit errors stay consistent.

- `m725-cli polling set --rate RATE`: accept 125, 250, 500, 1000; reject
  others listing the supported rates.
- New `m725-cli debounce set --ms 6|8|12 [--apply]`: confirmed, no
  Experimental flag needed; plans only byte 81.
- New `m725-cli sleep set --field bt-l1|bt-l2|2g4-l1|2g4-l2 --minutes N
  [--experimental] [--apply]`: N must be in that field's original list;
  captured values work normally; uncaptured options require `--experimental`;
  non-list values always fail. Summary names the field, old -> new minutes and
  adds `[experimental]` when applicable.
- `keymap set --record N --code CODE [--experimental] [--apply]`: keep fixed
  names and add:
  - fixed names: existing six plus `play-pause`, `volume-plus`, `sleep`,
    `wake-up`, `power`, `copy`, `undo`;
  - `fire:INTERVAL:COUNT` (`fire:50:2` and `fire:10:3` confirmed; other
    non-zero u8 pairs need `--experimental`);
  - keyboard syntax `key:<name>` or `<mods>+key:<name>` where `<mods>` is one
    or more of `ctrl`, `shift`, `alt`, `win` joined by `+` (example
    `ctrl+shift+key:z`); `key:a`, `ctrl+key:b`, `shift+key:b`, `alt+key:b`
    are confirmed; every other standard-table combination and any `win+`
    needs `--experimental`;
  - existing hex forms accepted only when the code decodes to one of the
    allowed actions above (confirmed, or Experimental when `--experimental` is
    passed). Unsupported/unknown codes, macro codes and any code that would
    require a hidden bypass are refused with a clear message.
- Update CLI help text, decoded key-map/settings formatting to name the new
  fields/actions, and error messages (no stale "500/1000 only" wording).

### 6. Docs to update after implementation

- `PRODUCT.md`: capabilities and constraints; remove stale "not confirmed"
  claims for implemented features, keep macro/unsupported list.
- `docs/phase6-gui.md`: Performance/Buttons behaviour, new experimental
  options, scenarios, verification results, known limits.
- `docs/phase5-implementation.md` or a new `docs/phase7-implementation.md`:
  CLI commands, protocol additions, test/live verification record (follow
  existing phase-doc convention).
- `docs/parity-capture-findings.md` / capture plan: note that implementation
  followed the approved design; no need to rewrite capture evidence.
- `PROTOCOL.md` stays the protocol source; only fix any wording found wrong
  during implementation.

## Safety and gating matrix

| Feature / value | Normal | Experimental opt-in | Unavailable / preserved only |
|---|---|---|---|
| Polling 125/250/500/1000 Hz | all four | - | other codes |
| Debounce 6/8/12 ms | all three | - | other codes |
| Sleep captured options per field | yes | - | - |
| Sleep uncaptured original options (1/2/3/5/10/15/30 as listed per field) | - | yes | values outside option list, unlisted raw |
| Existing mouse codes (left/forward/DPI cycle) | yes | - | - |
| Right/middle/back mouse codes | - | yes (existing live-tested) | - |
| Fire captured pairs (50/2, 10/3) | yes | - | - |
| Fire custom interval/count 1..=255 | - | yes | zero values |
| Keyboard captured four actions | yes | - | - |
| Other curated standard HID keys / modifier combos / Win | - | yes | usages outside curated table |
| Play/Pause, Volume + | yes | - | other Multimedia entries |
| Sleep, Wake Up, Power | yes | - | other System Function values |
| Copy, Undo | yes | - | other Office actions |
| Macro upload/assignment | - | - | always unavailable; read-only preserved |
| Unknown key-map codes / unknown raw settings | - | - | preserved, never written |

Additional safety rules:

- Turning Experimental off is refused while any pending edit depends on it.
- Every write still goes through review with exact per-byte diffs and packets,
  saves a pre-apply backup first, and reports post-write read-back honestly.
- No new opcode or chunk shape is added; `is_captured_shape` stays the
  allowlist and `0x15` never gets a builder.

## Verification (TDD)

1. **Protocol tests first** (using `PROTOCOL.md` / capture vectors):
   - polling code round-trips and `None` for unknown byte codes; setting
     polling changes only byte 11;
   - debounce codes/setters change only byte 81; unknown codes preserved;
   - sleep field offsets, confirmed/unverified option tables, setters change
     only their byte, reject non-list/non-confirmed values appropriately, and
     preserve unlisted raw values;
   - settings write template/other bytes preserved, including the captured
     baseline block;
   - action codec matches every captured wire sample (`14 32 02`, `14 0A 03`,
     `20 00 04`, `20 01 05`, `20 02 05`, `20 04 05`, `30 CD 00`, `30 E9 00`,
     `40 01 00`, `40 02 00`, `40 04 00`, `20 10 06`, `20 10 1D`, mouse/DPI
     codes); keyboard/Office disambiguation; curated keyboard table and
     modifier combinations; Fire range validation; unsupported/macro codes
     preserved/refused; support classification and Experimental gating;
   - no builder for `op15` and key-map write chunks still match the captured
     `op09` shapes.
2. **CLI tests**: command parsing/help, plan dry-run summaries, exact byte
   diffs/packets, confirmed vs `--experimental` refusal/acceptance, typed code
   grammar (including modifiers/key names), raw hex only via allowed actions,
   unknown/invalid refusals, backup text unchanged, formatting labels.
3. **GUI model/app tests**: new draft setters/dirty state, review labels and
   warnings, pending counts attribute new settings to Performance, Experimental
   gating and disable refusal while pending, preserve unknown/unlisted values,
   scenario parsing for new scenarios.
4. **Demo visual checks**: run demo mode (no hardware) at 1120x780 and 960x640
   for `performance`, `performance-dirty`, `buttons`, `buttons-extended`,
   relevant review modal(s), plus existing smoke scenarios; inspect images for
   overflow/overlap/contrast/focus states and fix.
5. **Build/test commands**: `cargo test --workspace` and
   `cargo build --workspace --release` with no warnings.
6. **Live hardware**: no physical write is part of automated verification.
   After implementation, live GUI/CLI writes need a separate explicit user
   approval (original app closed, show bytes, backup first, one confirmed write
   per category where practical, read back/restore). Do not touch hardware
   silently. (Executed 2026-12-26 after explicit approval: CLI and GUI
   sessions plus physical Forward-side-button checks of Volume +, keyboard A,
   Ctrl+B and Fire 50 ms / 2 keys, with record 3 restored after each; see
   `docs/phase7-implementation.md`.)

## Expected files

- `crates/m725-protocol/src/settings.rs`, `keymap.rs`, `lib.rs` (+ tests
  `crates/m725-protocol/tests/settings.rs`, `keymap.rs`, `ops.rs`).
- `crates/m725-cli/src/lib.rs`, `main.rs` (+ `crates/m725-cli/tests/cli_logic.rs`
  and any new CLI tests).
- `crates/m725-gui/src/model.rs`, `app.rs`, `widgets.rs` if a small shared
  input/compact selector helper is needed, `demo.rs`/`main.rs` only for scenario
  fixtures if needed (+ GUI tests).
- Docs: `PRODUCT.md`, `docs/phase6-gui.md`, `docs/phase5-implementation.md`
  or new phase-7 implementation note, and `docs/parity-capture-findings.md`
  status if useful.
- No `m725-device`/worker protocol changes expected; `Cargo.toml` dependencies
  unchanged.

## Left to the builder

Exact Rust names/signatures beyond the behaviours above; egui widget/layout
details that fit the existing theme and minimum window (including how grouped
dropdown headings and inline editors are spaced and exposed to AccessKit);
which existing tests need helper extraction for the new scenarios; and exact
copy wording as long as it preserves the confirmed/live-tested/experimental
distinctions and the unavailable list.
