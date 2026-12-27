# Ledger - Macro Management passive capture phase

Plan: `docs/superpowers/plans/2026-12-27-macro-capture-evidence.md`
Checklist/results: `docs/macro-capture-plan.md`

## Captures

- Session: original app PID 18044, 2.4 GHz receiver address 7, USBPcap host
  elevated, our `m725-gui`/`m725-cli` closed, profile folder backed up to
  `captures/backup_profile_before_macro/` first.
- M1 `m01_macro_record_one_key`: recording + Storage sends no `0x15` and no
  macro opcode (only three baseline `op09` writes); local `.mac` JSON
  (`Events` with `Action`, `Button`, `Delay` decimal string, `Type`; `Guid`,
  `MacroName`, `Version` 64) + `macro.config` are the only output.
- M2 `m02_macro_assign_release_stop`: first `op15`, 30 B, count 1, offset 18,
  2 events (`a` down 453 / up 0); two full `op15`+`op09` rounds (record 3
  `70 00 00` then final `70 00 01` Release Stop).
- M3 `m03_macro_second_key`: second macro (`b`/`c`); six `op15` uploads while
  the editor list changed; `op15` always uploads the whole current list.
- M4 `m04_macro_assign_second`: first two-macro payload (52 B, count 2,
  offsets 20/32, 6 events); `op09` record 3 `70 00 01`, record 4 `70 01 01`;
  receiver chunks `op15` at 24 B (24+24+4).
- M5 `m05_macro_release_times`: Rate 3 -> record 3 `71 00 03`.
- M6 `m06_macro_release_immediate`: record 3 `70 00 03`.
- M6b `m06b_macro_press_down`: record 3 `70 00 02`.
- M6c `m06c_macro_regular`: record 3 `70 00 00`.
- M7 `m07_macro_rename`: rename is local only (no config traffic besides
  `opAA`/`op1A`; only `macro.config` changes).
- M8 `m08_macro_unstore_or_clear`: deleting assigned `macro_two` uploads the
  remaining list (30 B, count 1), rewrites the key map resetting record 4 to
  default `10 08 00` (record 3 kept `70 00 00`), removes `.mac` +
  `macro.config` entry.
- M9 `m09_macro_restore_forward`: restoring record 3 to Forward sends only
  `op03` read + `op09` write (`10 10 00 10 08 00 ...`), no `op15`.
- Every capture: only `0x01, 0x02, 0x03, 0x09, 0x15, 0x1A, 0xAA` opcodes;
  all OUT checksums valid; every `op09`/`op15` chunk reply echoes its
  request byte-for-byte; no unexpected opcode or disconnect.

## Decode (Ghidra + wire)

- `FUN_0049a7d0` (and `FUN_004ad430`) builds the whole-list payload:
  `u16 0x55AA`, `u16 total = 16 + 6*M + 4*E`, `u16 M`, 10 uninitialized
  header bytes, `M` u16 offsets (`offset[0] = 16 + 2*M`, step
  `4 + 4*events_i`), then per macro `u16 event_count`, 2 uninitialized pad
  bytes, events `{u16 delay LE, u8 Type | 0x80 if Action=="down", u8 Button}`
  from the `.mac` JSON. Matches every captured payload (30..52 B). Our
  builder will write zeros for the 12 original-uninitialized bytes.
- Evidence files: `captures/m01`..`m09` (+`m06b`, `m06c`) pcaps and
  `.config.txt`; Ghidra outputs under `%TEMP%\ghidra_macro_*.txt`; original UI
  definitions `MacroControl.xml`, `KeySetControl.xml`, `lan_en.xml`.

## Restore and cleanup

- User closed the original app; profile folder mirrored from backup: removed
  session-created `2026_12_27_17_22_58_250.mac` and `macro.config`, copied 19
  backup files back, 0 hash differences; active profile JSON already
  semantically identical after M9.
- `tools/capture/cap.ps1 exit` -> `status: EXITED`; no Redragon or USBPcap
  processes left.

## Docs and gates

- Updated `PROTOCOL.md` (opcode table `0x15` + macro code row, 5.2 macro
  records, 5.5 rewritten as confirmed layout/release table/local behaviour/
  unknowns, section 8/9 gaps and residual note, Appendix A.11 with wired +
  receiver chunks), `docs/macro-capture-plan.md` (status + results table),
  `captures/INDEX.md` (+11 capture rows with packet counts/durations).
- No Rust/Cargo changes: final gates from the previous feature round remain
  (298 passed, check clean, release build). `.impeccable` absent.
- Design draft written at
  `docs/superpowers/specs/2026-12-27-gui-macro-management-design.md`;
  **waiting for explicit user approval before any macro code or `0x15`
  builder/writer is added.**
