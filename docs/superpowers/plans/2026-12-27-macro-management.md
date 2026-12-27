# Plan - Macro Management implementation (feature #2)

Date: 2026-12-27. Design (approved as drafted):
`docs/superpowers/specs/2026-12-27-gui-macro-management-design.md`.
Evidence: `PROTOCOL.md` 5.5, `captures/m01`-`m09`, `captures/28_btn_macro`.
Ledger: `docs/superpowers/plans/2026-12-27-macro-management-ledger.md`.

No new crates/dependencies/Cargo changes. Automated tests never open a
device. No unobserved payload shape is sent (`M=0` upload and wired
multi-packet `op15` stay refused). Original app files/folders untouched.

Status (2026-12-27): **all 8 steps DONE**; 349 workspace tests pass
(`m725-protocol` 97, `m725-device` 48, `m725-cli` 47, `m725-gui` 157),
`cargo check --workspace --all-targets` clean, `cargo build --workspace
--release` success, no leftover `m725-gui`/`m725-cli` processes, no
`.impeccable`. Demo captures (`gui-macros*.png`, `gui-buttons-macro-group.png`)
are listed in `captures/INDEX.md`. Live-verified 2026-12-27 over the 2.4 GHz
receiver with the CLI (user present, exact packets approved first): 52 B
M4-equivalent list in 3 `op15` chunks all echoed, record 3 `macro_1` Release
Stop typed a single `a` on the Forward side button, baseline key map
restored (`read-back verification: exact match`; Forward no longer typed).
Logs: `captures/live-receiver-verification/macro-upload-*`.

## Steps

1. Protocol: `crates/m725-protocol/src/macros.rs` (event/macro types,
   builder with zeroed scratch bytes and 512 B cap, release-mode codec,
   support levels, labels), `macro_file.rs` (local library v1 JSON and
   `.mac` read/write), `ops.rs` `write_macro_chunks_for` + `op15` captured
   shapes, tests pinned to the captured vectors.
2. Device: `Link::upload_macros` (receiver 24 B chunks, wired single packet
   <= 56 B, abort without `op02`), `SessionError::Macro`, scripted-transport
   tests.
3. CLI: `macro upload --file ...` and `keymap set --code macro:...`
   (`--macros`, `--experimental` gating, dry-run packets, `--apply` upload
   order), tests.
4. GUI storage: `m725-gui/src/macro_store.rs` (atomic library save, load,
   corrupt-file handling, name rules, `.mac` import/export), tests.
5. GUI model/worker: `Draft` macro assignment/deletion/reset/renumber,
   `applied_library`, pending-upload rules, review labels, `ApplyRequest.
   macro_upload` + `SessionSource::upload_macros`, worker order macro ->
   settings -> keymap, tests.
6. GUI app: 7th `Page::Macros` + `Icon::Macro`, Macros page (library list,
   editor, recorder panel), Buttons `Macro` group + inline release/rate,
   pending/Apply/Discard integration, scenarios `macros`, `macros-empty`,
   `macros-editor`, `macros-buttons`, `macros-recorder`, tests.
7. Demo screenshots (`captures/live-receiver-verification/gui-macros*.png`,
   `gui-buttons-macro-group.png`) inspected for clipping/overlap; docs
   updates (`PROTOCOL.md`, `PRODUCT.md`, `docs/phase6-gui.md`,
   `docs/parity-capture-findings.md`, `captures/INDEX.md`, spec status).
8. Gates: `cargo test --workspace`, `cargo check --workspace --all-targets`,
   `cargo build --workspace --release`; no leftover `m725-gui`/`m725-cli`
   processes; `.impeccable` absent.
