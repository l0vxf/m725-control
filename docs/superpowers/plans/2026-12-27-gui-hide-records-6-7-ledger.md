# Ledger - hide records 6 and 7 from the app UI (2026-12-27)

Plan: `docs/superpowers/plans/2026-12-27-gui-hide-records-6-7.md`

## Status: DONE

- **Buttons page**: `button_records` lists `0..6` plus non-empty extras from
  `8..KEYMAP_RECORDS`; records 6/7 never listed. `page_buttons` caption
  updated to "First 6 records plus non-empty extras" when extras exist
  ("Records 8-41 are empty on this mouse" unchanged otherwise).
- **Overview**: `BUTTON_RECORD_COUNT = 6` drives `assigned_primary` and the
  Button map card text ("N of 6 buttons assigned"). Baseline "All buttons
  assigned" stays at 6 mapped buttons.
- **Preserved data**: records 6/7 still carry `0xA03000` / `0xA03100` in the
  key-map block; new test asserts those codes after editing records 3/9/12
  and after `restore_button_defaults`. No protocol, CLI or wire code changed.
- **Tests**: `cargo test -p m725-gui --lib` 53 passed (+1:
  `buttons_page_lists_six_buttons_skips_6_and_7_and_keeps_preserved_codes`);
  Overview tests updated to `assigned_primary == 6`.
- **Captures** (demo mode, temp data dir, staged `dist/m725-gui.exe`):
  `gui-buttons-six-records-light.png`, `gui-buttons-six-records-dark.png`,
  `gui-buttons-six-records-narrow.png`, `gui-buttons-extras-light.png`.
- **Release restaged**: `dist/m725-gui.exe` 9,490,944 bytes
  (SHA256 `b1ad63e6375ac7d34934d4f8625c76908072ed52a1d95e5621d7d7a45742c484`).
- **Docs**: `PRODUCT.md` capability bullet + changelog bullet,
  `docs/phase6-gui.md` Buttons bullet + new section + verification,
  `captures/INDEX.md` new table.
- **Gates**: see final verification - `cargo test --workspace` 353 passed /
  0 failed; `cargo check --workspace --all-targets` clean; `cargo build
  --workspace --release` success; no leftover processes; temp capture folder
  removed.
