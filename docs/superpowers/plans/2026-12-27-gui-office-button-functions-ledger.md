# Ledger - Office Key mouse-button functions

Plan: `docs/superpowers/plans/2026-12-27-gui-office-button-functions.md`

- Pivot: user clarified the 11 screenshot entries are mouse-button functions;
  removed the custom context-menu experiment and its abandoned spec/plan/ledger
  and captures before adding the Office Key actions.
- Wire codes verified from the original executable's own Office table at file
  offset `0x2D0338`; Copy `0x201006` and Undo `0x20101D` match the captured
  records 29 and 38.
- Implemented in `m725-protocol` (`FixedAction`, `KNOWN_KEY_CODES`), CLI
  resolution inherits the names/hex codes, and GUI `action_groups()` Office Key
  group lists all 11 in dropdown order. GUI draft selection of Zoom In in demo
  mode produced `0x20102E` and a pending change.
- Captures: `captures/live-receiver-verification/gui-buttons-office-open.png`,
  `gui-buttons-office-edit.png`, `gui-buttons-office-end.png`,
  `gui-buttons-office-zoom-in.png`, `gui-profile-save.png`.
- Final gates (2026-12-27): `cargo test --workspace` 286 passed, 0 failed
  (26 suites); `cargo check --workspace --all-targets` clean; `cargo build
  --workspace --release` succeeded (`target/release/m725-gui.exe` 8,748,544 B,
  `target/release/m725-cli.exe` 1,152,512 B). No m725/Redragon/USBPcap process
  left running; `.impeccable` absent.

## Follow-up (2026-12-27): single Fire and Keyboard chooser entries

- User request: "fix the fire key and make it one option also the keyboard
  option make it one."
- `crates/m725-gui/src/app.rs`: added `ActionChoice { Action(KeyAction), Fire,
  Keyboard }` as the chooser item type. `action_groups()` now returns the same
  six groups with `Fire keys` holding only `ActionChoice::Fire` and `Keyboard`
  holding only `ActionChoice::Keyboard` (24 choices total = 22 fixed + 2).
  `ActionChoice::label()` shows the plain word `Fire` / `Keyboard`;
  `is_selected()` marks the single entry selected for any Fire timing or any
  keyboard key/modifier combination; `resolve(decoded)` keeps the row's
  existing timing/key/modifiers when re-picking the same kind, otherwise
  writes the captured defaults `Fire 50 ms / 2 keys` (`0x143202`) or
  `Keyboard A` (`0x200004`). The chooser click handler skips re-writing when
  the clicked entry already covers the row.
- Tests updated: `button_action_menu_groups_and_labels_cover_all_categories`
  asserts the 24 choices, single-entry labels, coverage and preservation;
  `every_offered_action_and_extended_setting_applies_without_opt_in` resolves
  the 24 choices into concrete actions (22 fixed + `Fire 50 ms / 2 keys` +
  `Keyboard A`) and still passes all of them to a fresh draft.
- Live demo GUI verification (dark, Buttons page, record 0):
  `gui-buttons-chooser-fire-keyboard.png` shows the chooser with a single
  `Fire` under `Fire keys` and a single `Keyboard` under `Keyboard`;
  `gui-buttons-keyboard-inline.png` shows record 0 switched to `Keyboard A`
  (`0x200004`, Modified) with inline Modifiers checkboxes and Key chooser;
  `gui-buttons-fire-keyboard-selected.png` shows the chooser reopened with
  `Keyboard` highlighted as selected while hovering `Fire`;
  `gui-buttons-fire-inline.png` shows record 0 after choosing `Fire`:
  `Fire 50 ms / 2 keys` (`0x143202`, Modified) with the inline Fire timing
  editor (Interval 50 ms, Key count 2) and one pending change. Demo only;
  nothing was applied or sent to hardware.
- Docs updated: `docs/phase6-gui.md` (current behaviour, Buttons page,
  2026-12-27 section), `PRODUCT.md`, `captures/INDEX.md`.
- Follow-up gates: `cargo test --workspace` (286 passed, 0 failed; 26 suites),
  `cargo check --workspace --all-targets` clean, `cargo build --workspace
  --release` succeeded (`target/release/m725-gui.exe` rebuilt 2026-12-27
  15:58:46, 8,748,544 B; `m725-cli.exe` unchanged 15:39:32, 1,152,512 B). No
  m725/Redragon/USBPcap process left running; live-capture temp dir removed.
