# Plan - Office Key mouse-button functions

Direction: the screenshots (`Open, New, Undo, Save, Copy, Cut, Paste, Find,
Select All, Zoom Out, Zoom In`) are mouse-button functions in the original
app's action list, not a context menu on the Save Profile dialog. The earlier
custom context-menu work was removed.

Source of the nine missing wire codes: original app Office lookup table at
`Redragon M725-LIT GAMING MOUSE.exe` file offset `0x2D0338` (11 entries,
`20 10 UU`): Open `12`, New `11`, Undo `1D`, Save `16`, Copy `06`, Cut `1B`,
Paste `19`, Find `09`, Select All `04`, Zoom Out `2D`, Zoom In `2E`.
Copy and Undo were already captured on the wire (`captures/29`, `38`); the
other nine are marked `Experimental` in protocol/CLI evidence metadata and are
offered directly in the GUI, which has no Experimental toggle.

## Tasks

- [x] Revert the custom Profile name right-click menu, find strip, zoom state,
      `profile-menu`/`profile-find` scenarios and their tests/captures/docs.
- [x] Extend `FixedAction::ALL` and `KNOWN_KEY_CODES` with the 11 Office
      actions in the original dropdown order, with CLI names (`open`, `new`,
      `undo`, `save`, `copy`, `cut`, `paste`, `find`, `select-all`,
      `zoom-out`, `zoom-in`), display labels, wire codes and support levels.
- [x] Update protocol, CLI and GUI tests (`FixedAction` count 22; Office
      encode/decode coverage; chooser offers 24 choices = 22 fixed + single
      Fire + single Keyboard; GUI Office Key group order). Initially offered
      2 Fire presets + 4 keyboard presets (28); reduced to single `Fire` and
      `Keyboard` entries in the follow-up below.
- [x] Follow-up: collapse the Fire and Keyboard chooser groups to one entry
      each (`Fire`, `Keyboard`). Picking `Fire` switches the row to Fire
      (keeping its timing if already Fire, otherwise `Fire 50 ms / 2 keys`);
      picking `Keyboard` switches the row to Keyboard (keeping its key and
      modifiers if already Keyboard, otherwise `Keyboard A`). Timing, key and
      modifiers are set in the inline editors under the row.
- [x] Verify GUI chooser visually in demo mode; capture Office Key group
      entries and an applied draft change (Zoom In, `0x20102E`).
- [x] Final gates (`cargo test --workspace`, `cargo check --workspace
      --all-targets`, `cargo build --workspace --release`) and docs/ledger.
