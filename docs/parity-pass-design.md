# Parity pass design - DPI sliders, local profiles, honest limits

Status: **proposed, awaiting approval** (2026-12-25).
Chosen scope: safe parity now, then a separate capture session for the
unconfirmed settings; skip the Windows "Quick mouse setup" tools.

## Context

The original Redragon app shows features our GUI does not:

- DPI rows with a slider, numeric box, enable checkbox and active marker.
- Named local profiles with a selector and add/open/delete.
- USB report rates 250/125 Hz, debounce, Bluetooth/2.4G sleep levels.
- Button categories: fire key, keyboard keys, multimedia, system functions,
  macro functions, Office keys, plus Macro Management.
- "Quick mouse setup" / "Set the window mouse property" (Windows pointer
  settings, not mouse protocol).

Only the first two can be built from confirmed protocol fields or local file
work. The rest require wire evidence we do not have yet.

## In scope

1. **DPI sliders** per stage, wired to the same confirmed DPI field.
2. **Named local profiles**: save, select, load through the existing review
   flow, and delete.
3. **Honest "not available in this build" notes** on Performance and Buttons.

## Out of scope (this pass)

- 250/125 Hz polling, debounce 6/8/12 ms, Bluetooth and 2.4G sleep levels.
  The settings tail bytes `77..81` look like `03 0A 03 0A 01` matching the
  profile JSON defaults, but field boundaries and encodings are still
  GUESSED; no UI-change capture exists.
- Fire key, keyboard, multimedia, system, macro, and Office key mapping, and
  Macro Management. Those codes/blocks were never observed on the wire, and
  macro opcodes `0x0A/0x0B/0x12/0x15/0x17/0x1B/0x1C` were never observed live.
- "Quick mouse setup" / "Set the window mouse property".
- Any protocol-crate change, new dependency, new write path, or live device
  access. A separate passive capture plan follows this pass.

## 1. DPI sliders

- Each stage card gets one slider line between the existing top line
  (toggle, name, chips, stepper/numeric field) and the LED line.
- Range: `400..=4050` step `50` when Experimental controls are off;
  `50..=12800` step `50` when on. Current value outside the confirmed range
  can only exist while Experimental is on, so the slider range follows the
  same rule as `Draft::set_preset_dpi`.
- Every change goes through `Draft::set_preset_dpi(index, value)`; validation
  and inline error reporting stay in the model. The stepper, typed number,
  slider, `was` hint and dirty border read the same target value, so they
  stay in sync.
- Disabled while the worker is busy. Keyboard arrows/home/end and drag work;
  AccessKit exposes it as a slider with a stage-specific label, and focus is
  drawn like the other controls.
- Visual: slim track in the recessed ground colour, ember fill and thumb, no
  duplicate numeric readout (the stepper already shows the value).

## 2. Named local profiles

### Storage

New `crates/m725-gui/src/profile_store.rs` (pure filesystem code, no egui):

- Directory: `<data_dir>/profiles`; with `M725_GUI_DATA_DIR` set, that
  directory's `profiles` subfolder. Separate from `backups/`, so the existing
  backup list is unchanged.
- File name: `profile-YYYYMMDD-HHMMSSZ.txt` (same UTC stamp and collision
  suffix pattern as backups, `create_new`, never overwrites). No user text is
  used in the path.
- Contents: the same v1 backup text, plus one extra comment line after the
  standard header:
  ```
  # m725-cli backup v1 - Redragon M725-LIT (wired)
  # profile: Gaming
  settings=...
  keymap=...
  descriptor=...
  ```
  `Backup::from_text` already ignores comments, so `m725-cli` can still read
  or restore a profile file. No other file format is introduced.
- Name rules: trim surrounding whitespace; 1-40 characters; no control
  characters (including newlines). Unicode and spaces are allowed. Duplicate
  names are rejected case-insensitively within the profile folder. An invalid
  or duplicate name keeps the save dialog open with the error.
- Unreadable `.txt` files in the profile folder are listed with a warning,
  cannot be loaded, and can be deleted after confirmation.

### Behaviour

- Saving stores the **last state read from the mouse or last applied write**
  (the same snapshot a backup saves), not pending draft edits. So a profile
  can only be saved when there are no pending edits; the button tooltip says
  "Apply or discard pending changes first."
- Loading a profile reuses the existing restore path: confirm if pending
  edits would be discarded, read the file, build a restore draft labelled
  `Profile "Name"`, then open the existing Review dialog. Nothing is written
  until reviewed and confirmed, and the pre-apply backup + key-map rewrite
  behaviour is unchanged.
- Deleting asks for confirmation, removes only that file, and says the mouse
  is not changed. If the deleted profile is selected, the selector clears.
- Sidebar selector shows the last saved or loaded profile name (or
  "Select a profile"). The name is cleared when a fresh read, successful
  apply, or discard replaces the working state, so it never claims the mouse
  still matches the saved profile.

### UI entry points

- **Sidebar**, below the brand: a compact `PROFILE` selector listing readable
  profiles newest-first, with a `+` button next to it to save the current
  mouse state as a profile. Disabled while busy / no snapshot.
- **Backups page**: a `PROFILES` section above the backups list with the same
  profiles (name, summary, saved time, size) and `Load` / `Delete` actions,
  plus a `Save profile...` button. Keep the existing backups list and actions
  below it.
- **Modals**: `SaveProfile` (single-line name field, inline validation error,
  Save/Cancel) and `ConfirmDeleteProfile` (profile name, Cancel/Delete).
  Enter confirms, Escape cancels, matching existing modals.

## 3. Honest limits in the app

- **Performance**: keep the 500 Hz / 1,000 Hz rows. Replace the current
  "Only two rates are implemented" callout with a calm info callout listing
  what is not available: 250 Hz and 125 Hz polling, Debounce 6/8/12 ms,
  Bluetooth Level 1/2 sleep, and 2.4G Level 1/2 sleep. State that the original
  app offers them but their byte encoding in the settings block has not been
  confirmed by a live change capture, so this build neither reads nor writes
  them.
- **Buttons**: add the same style of info callout after the assignments:
  fire key, standard keyboard keys, multimedia keys, system functions,
  macros and Office keys are not available because their wire codes were
  never observed in a capture. Unknown factory codes remain preserved and
  read-only.

## Files expected to change

- `crates/m725-gui/src/profile_store.rs` (new), `lib.rs` (export).
- `crates/m725-gui/src/app.rs` (slider, profile state/modals/sections,
  notes, scenarios), `icons.rs` (trash icon if needed), `main.rs` (demo
  profile seed fixtures).
- `crates/m725-gui/tests/profile_store.rs` (new); app scenario parse test.
- `docs/phase6-gui.md`, `PRODUCT.md`; verification notes after the build.

## Tests and verification

TDD: profile-store tests come first (they fail until the module is
implemented).

- `profile_store`: name validation (trim, empty, too long, control chars,
  valid Unicode); profile text round-trips through `Backup::from_text` and
  extracts the name; save writes v1-compatible text with the name comment;
  same-second saves get distinct files and never overwrite; duplicate names
  rejected case-insensitively; list is newest-first and flags unreadable
  files; delete removes only the target; profile folder follows
  `M725_GUI_DATA_DIR`.
- `app`: `Scenario::parse` accepts the new screenshot scenarios and still
  rejects unknown names.
- Demo-data visual checks at 1120x780 and 960x640 (no hardware access):
  `presets-dirty` (sliders), `performance` and `buttons` (notes),
  `backups` (profiles section), `profile-save` (dialog), `profiles` (sidebar
  selector + populated list), and `review-restore` still clean.
- `cargo test --workspace` and `cargo build --workspace --release` succeed
  with no warnings.

## Follow-up (not this pass)

After this pass, write a passive capture plan for the original app: select
250 Hz and 125 Hz, change Debounce and each sleep level, and assign one key
from each missing button category, one change at a time, so the settings
tail and key-map codes can be confirmed before any implementation.
