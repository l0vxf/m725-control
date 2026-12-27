# Plan - Macro Management passive capture phase (evidence only, no code)

Date: 2026-12-27. Feature #2 Macro Management stays **blocked on design
approval**. No Rust source, Cargo file or original-app file is changed in
this phase; only passive capture evidence and documentation. Plan:
`docs/macro-capture-plan.md`. Design draft:
`docs/superpowers/specs/2026-12-27-gui-macro-management-design.md`.

## Steps

1. Back up the original app profile folder byte-identically
   (`captures/backup_profile_before_macro`), start the elevated USBPcap
   capture host, keep our `m725-gui`/`m725-cli` closed. Original app performs
   every write.
2. Capture M1-M9 one UI action per capture (plus M6b/M6c because the original
   chooser has five release options, not four). Stop on any unexpected
   opcode, disconnect or prompt. Extract `.config.txt` pairs with the new
   zero-dependency `tools/capture/extract_config.py` (validated against
   `28_btn_macro`).
3. Decode the `0x15` payload from all captures and confirm against the
   original exe's payload builder (`FUN_0049a7d0`, events from
   `FUN_00451970`) via Ghidra.
4. Close the original app (user), restore the profile folder byte-identically,
   exit the capture host, verify no Redragon/USBPcap process remains.
5. Update docs: `PROTOCOL.md` (5.2 macro rows, 5.5 full layout, gaps,
   Appendix A.11), `docs/macro-capture-plan.md` (status + results),
   `captures/INDEX.md` (all capture rows), this plan + ledger.
6. Write the separate Macro Management design and ask for explicit user
   approval. Do not add any `0x15` builder/writer before approval.

## Safety

- Passive only; original app writes, ours stays closed and sends nothing.
- Profile folder restored from backup; original install/exe untouched.
- No `0x15` code, no unapproved commands sent to the mouse.
