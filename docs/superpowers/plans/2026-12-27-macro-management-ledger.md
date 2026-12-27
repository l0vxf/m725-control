# Ledger - Macro Management implementation (feature #2)

Plan: `docs/superpowers/plans/2026-12-27-macro-management.md`
Design: `docs/superpowers/specs/2026-12-27-gui-macro-management-design.md`
(approved as drafted 2026-12-27, implemented 2026-12-27).

## Status

- Step 1 Protocol: DONE - `macros.rs` + `macro_file.rs` + `ops.rs`
  (`write_macro_chunks_for`, dynamic `op15` shapes) + export wiring; tests
  pinned to M2/M3/M4/`28_btn_macro` vectors, release modes, validation.
- Step 2 Device: DONE - `Link::upload_macros`, `SessionError::Macro`, tests
  (receiver 24-byte chunks, wired single packet <= 56 B, failed-chunk abort
  without `op02`); `m725-device` 48 tests pass.
- Step 3 CLI: DONE - `macro upload --file ...` and
  `keymap set --code macro:<index>:<mode>[:<rate>] --macros ...`
  (`resolve_macro_code`, `plan_keymap_set_macro`, dry-run `op15` + `op09`
  packets, `--apply` uploads macros before the key map, `--experimental`
  gating for non-captured events); `m725-cli` 47 tests pass.
- Step 4 GUI storage: DONE - `crates/m725-gui/src/macro_store.rs` (atomic
  library save under `M725_GUI_DATA_DIR`, load/corrupt handling, 10-char name
  rules, 255-macro limit, unique import names, `.mac` export under
  `exports/macros`, `.mac` import); `tests/macro_store.rs` 9 tests pass.
- Step 5 GUI model/worker: DONE - `Draft::set_macro_assignment`,
  `macro_usage`, `apply_macro_deleted`, `macro_upload_pending`,
  `plan_macro_upload`, `review_with_library`, library-aware labels,
  `macro_payload_changed`; `ApplyRequest.macro_upload` /
  `ApplyReport.macro_uploaded`, worker order macro -> settings -> key map,
  demo `upload_macros` / `last_macro_payload`; `tests/model.rs` (29) and
  `tests/worker.rs` (24) pass, `tests/demo.rs` 3 tests pass.
- Step 6 GUI app: DONE - 7th `Page::Macros` + `Icon::Macro`; `page_macros`
  (Stored macros list with New/Import/Export/Delete, Macro editor with Name
  validation, caption, Save macro/Revert, Add step/Record/Clear steps, steps
  table, selected-step editor, Move to top/up/down/bottom, Delete row,
  assigned-buttons callout, corrupt-library callout + Reload library);
  in-window recorder modal; delete/export/import/unsaved-editor modals;
  Buttons Macro group + inline `Macro timing` (Release chooser, Rate);
  pending `Macro list upload` chip/count, Apply validation + toast line,
  Discard restoring library; scenarios `macros`, `macros-empty`,
  `macros-editor`, `macros-buttons`, `macros-recorder`; new app unit tests
  for `pending_counts_with_library`, `action_groups_with_library`,
  library-aware labels, release combo labels, macro key choice groups,
  recorder mapping/delay/cap, `recorder_events_fit` and payload-error
  helper; `m725-gui` 157 tests pass (49 lib unit + 2 bin + integration).
- Step 7 Demo screenshots + docs: DONE - `captures/live-receiver-verification/`
  `gui-macros.png` (light 1120x780), `gui-macros-narrow.png` (960x640),
  `gui-macros-dark.png`, `gui-macros-editor.png`, `gui-macros-recorder.png`,
  `gui-macros-empty.png`, `gui-macros-corrupt.png`,
  `gui-buttons-macro-group.png`, all with `M725_GUI_DEMO=1` and a temp data
  dir (no hardware). Inspected; layout fixes made during review: aligned
  steps-table columns, compact non-interactive table rows (interactive
  controls keep 40 px), single-row step editor strip on wide windows and two
  stacked rows on narrow ones, Save/Revert right-aligned under the title in
  narrow mode, step-row Delete next to the STEP label so row actions stay on
  one line, and the demo scenarios adjusted so the editor/button screenshots
  show their controls without clipping. Docs updated: `PROTOCOL.md` 5.5 +
  opcode/5.2/7/8 notes, `PRODUCT.md`, `docs/phase6-gui.md`, 
  `docs/parity-capture-findings.md`, `captures/INDEX.md`, design spec status.
- Step 8 Gates: DONE - `cargo test --workspace`: 349 passed, 0 failed (29
  suites/binaries; protocol 97, device 48, cli 47, gui 157); `cargo check
  --workspace --all-targets`: clean; `cargo build --workspace --release`:
  success; no leftover `m725-gui`/`m725-cli` processes; `.impeccable` absent.
- Live hardware verification (post-gates, 2026-12-27, user present and
  approved the exact packets): CLI `keymap set --record 3 --code
  macro:0:stop --macros macro-upload-m4.json --link receiver --apply`
  over the 2.4 GHz receiver. The 52-byte M4-equivalent list went in 3 `op15`
  chunks (24+24+4 B), all echoed by the device; the 6 `op09` key-map packets
  were acknowledged (record 3 `10 10 00` -> `70 00 01`; `op07` read-back
  stayed stale as known). Pressing the Forward side button in Notepad typed
  a single `a`. `restore --apply` from the baseline backup rewrote the key
  map (`op09` record 3 back to `10 10 00`, read-back exact match) and the
  Forward button typed nothing afterwards. Residual: the unreferenced
  2-macro test list stays in the device macro slots (no clear opcode).
  Evidence: `captures/live-receiver-verification/macro-upload-apply.log`,
  `macro-upload-restore-apply.log`, `macro-upload-m4.json`,
  `macro-upload-baseline.backup.txt`; `PROTOCOL.md` 5.5, `captures/INDEX.md`,
  `docs/phase6-gui.md`, `PRODUCT.md` updated.

## Notes

- Unobserved shapes stay refused: empty macro list (`M=0` upload), wired
  payloads over 56 bytes, read-back/clear (no opcode).
- Demo screenshots use `%TEMP%\m725-macro-shots-*` as `M725_GUI_DATA_DIR`
  and never touch `%LOCALAPPDATA%` or the mouse.
