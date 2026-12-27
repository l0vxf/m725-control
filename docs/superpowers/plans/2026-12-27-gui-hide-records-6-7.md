# Hide records 6 and 7 from the app UI (2026-12-27)

Requested follow-up: "remove record 6 and 7 btw".

Records 6 and 7 are the two unknown factory key-map codes in the baseline
(`0xA03000`, `0xA03100`). They have no known label or action in the app, and
they cannot be written, so they appeared on the Buttons page as two
"Preserved / Unknown factory code" rows after the six real buttons.

Decision: remove them from the app UI (Buttons list and Overview assigned
count) while keeping the 42-record key-map block intact. The app never sends
a different value for records 6/7; Apply writes them back as read and Restore
defaults restores the same factory values. The protocol/CLI still address all
42 records.

## Changes

- `crates/m725-gui/src/app.rs`
  - New `BUTTON_RECORD_COUNT = 6` and pure helper
    `button_records(keymap, previous)`: records 0-5 plus non-empty records
    from 8..41; records 6 and 7 always skipped.
  - `page_buttons` uses `button_records` and captions "Records 8-41 are empty
    on this mouse" / "First 6 records plus non-empty extras".
  - Overview `assigned_primary` counts records 0-5 and the Button map card
    says "All buttons assigned" at 6 or "N of 6 buttons assigned".
  - Tests: new `buttons_page_lists_six_buttons_skips_6_and_7_and_keeps_preserved_codes`;
    Overview tests expect 6 assigned and edit visible records only.
- Docs: `PRODUCT.md`, `docs/phase6-gui.md` (current Buttons bullet, new
  section, verification), `captures/INDEX.md` (new demo capture table).
- Single-file release restaged via `tools/package-release.ps1`.

## Verification

- Demo captures (no hardware, temp data dir, staged `dist/m725-gui.exe`):
  `gui-buttons-six-records-light.png` (1120x1080: rows 00-05 only),
  `gui-buttons-six-records-dark.png`, `gui-buttons-six-records-narrow.png`
  (960x640), `gui-buttons-extras-light.png` (records 8-10 still shown).
- Gates: `cargo test --workspace` 353 passed / 0 failed (`m725-gui` 53 lib
  tests); `cargo check --workspace --all-targets` clean; `cargo build
  --workspace --release` success; `dist/m725-gui.exe` restaged (9,490,944
  bytes).
