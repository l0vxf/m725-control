# Macro Management - passive capture checklist (executed 2026-12-27)

Status: **captures complete; implementation blocked on an approved design.**
No macro code exists in this build. `0x15` has no builder and nothing here
sends it. All captures M1-M9 plus two extra release-mode captures (M6b, M6c)
were taken passively on 2026-12-27 over the 2.4 GHz receiver, and the
original exe's `0x15` payload builder (`FUN_0049a7d0`) was decompiled to
confirm the layout. Results are below and in `PROTOCOL.md` 5.5.

## Why

One passive capture (`28_btn_macro`, see `PROTOCOL.md` 5.5) showed a single
`0x15` upload before the key-map assignment `70 00 00` (`macro_1`). One
38-byte sample is not enough to implement macro creation, assignment, release
modes, repeat count, storage/unstore or deletion. The original app UI text
(`Skin/lan_en.xml`) names the controls this checklist exercises:

- Tab `Macro Management`: `Boot Recording` / `Stop Recording`, `Storage` /
  `Unstore`, `Rename`, `Clear`, `Repeat this macro`, `Rate`.
- Button category `Macro Function` with release modes: `Release Stop`,
  `Stop after the specified number of times`, `Release Immediately`, and
  `Release while pressed`-class options (the prompt is `Please choose a way
  of releasing`).

## Current evidence (from `28_btn_macro`)

- Upload: one `op15` write of a 38-byte block
  (`55AA 0026 0001 005C 0043 003A 005C 0055 0012 0004 0072 0181 01A6
  0101 00CB 0281 0000 0201 ...`); opcode/length/reply behavior confirmed,
  field semantics inferred only.
- Assignment: key-map record 3 = `70 00 00` (`0x700000`) sent with the normal
  `op09` recipe after the upload; no other opcode appeared.
- Local files the original app wrote: `mouse\2026_12_25_23_22_17_204.mac`,
  `mouse\macro.config`, and an updated active `.Json` profile under
  `%LOCALAPPDATA%\Redragon M725-LIT GAMING MOUSE\mouse\`.
- Not captured: a second macro (second slot / index change), a keyboard-only
  macro, delays other than the template sample, mouse-button events in other
  combinations, more than one upload per session, overwrite/delete/unstore
  traffic, release modes and repeat counts, behaviour after reconnect.

## Safety rules (same as `docs/phase7-capture-plan.md`)

- Passive only: the **original Redragon app performs every write**; our
  `m725-gui` and `m725-cli` stay closed during captures. USBPcap records
  traffic; nothing is replayed.
- Back up the original app's profile folder
  (`%LOCALAPPDATA%\Redragon M725-LIT GAMING MOUSE\`) before starting and
  restore it byte-identical afterwards (the original app writes `.mac`,
  `macro.config` and the active `.Json` profile).
- Start from the known baseline (`captures/live-backup-2026-12-25.txt`:
  key-map record 3 = Forward `10 10 00`, records 8-41 empty; no macro
  assigned) and restore to it at the end through the original app.
- One user action per capture; wait ~2 s; stop; record pcap + `.config.txt`
  under `captures/`; add a row to `captures/INDEX.md`.
- Stop immediately on disconnect, self-click/movement, firmware/update prompt,
  or any 64-byte report outside the known read/write family
  (`01, 02, 03, 05, 06, 07, 09, 15, 1A`) — do not replay such a capture.
- Equal treatment of user data: no personal keystrokes recorded; use a
  harmless macro such as `a`, `b`, `Ctrl+C` typed into the original app's
  macro recorder.

## Captures to take (original app UI actions)

Recommended order; stop after any capture that looks unexpected and report.

| # | Name | User action in the original app | Question answered |
|---:|---|---|---|
| M1 | `m01_macro_record_one_key` | Open `Macro Management`; start `Boot Recording`; press and release `a`; `Stop Recording`; click `Storage` (do not assign yet) | Does recording/storage send any config opcode, or only local files? Exact `op15` for a one-key macro; slot index; upload timing |
| M2 | `m02_macro_assign_release_stop` | On Buttons, record 3 → `Macro Function` → choose the macro, release mode `Release Stop`; confirm/OK | Exact `op09` record code(s), whether `op15` is resent on assignment, release-mode bytes, whether one or more macros are uploaded |
| M3 | `m03_macro_second_key` | In `Macro Management`, record a second macro (e.g. `b`, then `Ctrl+C` with key-down/key-up rows) and `Storage` | How the payload grows; slot/order field; key-down/up event encoding; header/size field with more events |
| M4 | `m04_macro_assign_second` | Assign the second macro to record 4 (or record 3) | Slot/index change in the `0x15` block; how the `0x700000` code refers to macro 1 vs 2 |
| M5 | `m05_macro_release_times` | Assign the same macro with `Stop after the specified number of times` (set Rate = 3) | Release-mode / repeat-count bytes |
| M6 | `m06_macro_release_immediate` | Assign the same macro with `Release Immediately` | Third release-mode byte value |
| M7 | `m07_macro_rename` | `Rename` a stored macro and confirm (`Confirm the change macroname`) | Whether rename sends any wire traffic or is local only |
| M8 | `m08_macro_unstore_or_clear` | `Unstore` / `Clear` one macro (confirm `Confirm to delete Macro?`) | Delete/unstore wire traffic, if any; whether a zeroed block or key-map clear is sent |
| M9 | `m09_macro_restore_forward` | Restore record 3 to `Forward` in the original app, then close the app | Restore write; residual macro state after removing the assignment |

Optional only if M1-M9 leave gaps: assign the same macro twice in a row
(overwrite/duplicate), then reconnect/replug the mouse and press the mapped
button once per release mode to see whether the macro survives reconnect.

## What to extract from each capture

1. List every distinct config opcode (and chunk offsets/lengths) in order.
2. For `op15`: full 38+ byte payload hex per upload, chunking/replies/status,
   how many uploads precede one `op09`, and the changed words between M1, M3,
   M4, M5, M6, M8.
3. For `op09`: the full 126-byte key-map block, which record changed and its
   new 3-byte code, plus any other record changes.
4. Any `op0A/0x0B/0x12/0x17/0x1B/0x1C` or other opcode: record verbatim and
   stop the group.
5. Local files before/after (`*.mac`, `macro.config`, active `.Json`) — they
   may explain the slot map and release-mode fields, but the wire remains the
   source of truth.

## Exit criteria for a later implementation design

- `0x15` payload layout consistent across at least M1-M4 (slot/index, size,
  event words, delays) and restore verified.
- Release modes and repeat count mapped for all options the GUI would offer
  (M2, M5, M6).
- Deletion/unstore behaviour known (M8) or documented as local-only/no wire
  traffic seen.
- Then write a separate Macro Management design, get explicit user approval,
  and only then add any `0x15` builder/writer. Until then macros stay
  unavailable; `70 00 00` and macro codes remain read-only and preserved.

## Results (2026-12-27)

All captures are in `captures/` (pcap + extracted `.config.txt`, rows in
`captures/INDEX.md`). Extraction used the new zero-dependency helper
`tools/capture/extract_config.py` (validated: re-extracting `28_btn_macro`
reproduces the existing `.config.txt` byte-for-byte).

Environment: original app Build PID 18044, receiver address 7 (bus 1), USBPcap
host elevated (UAC), config frames filtered from the pcap. Our `m725-gui` /
`m725-cli` stayed closed. Only config opcodes seen in all captures:
`0x01, 0x02, 0x03, 0x09, 0x15, 0x1A, 0xAA` (all OUT checksums valid; every
`op09`/`op15` chunk echoed byte-for-byte).

| # | Capture | Original-app action | Result |
|---:|---|---|---|
| M1 | `m01_macro_record_one_key` | record `a`, Stop, Storage | **No `0x15` and no macro opcode** - only 3 baseline `op09` writes; local files only: `2026_12_27_17_22_58_250.mac` (360 B after later normalisation) + `macro.config` |
| M2 | `m02_macro_assign_release_stop` | record 3 -> Macro Function -> `macro_1` -> Release Stop -> Apply | `op15` 30 B, count 1, offset 18, 2 events (`a` down 453, `a` up 0), then `op09` record 3 `70 00 00`; a second complete round ~15.5 s later with record 3 `70 00 01` (the chooser's initial write then the final Apply) |
| M3 | `m03_macro_second_key` | record `b`, `c`, Storage | 6 `op15` uploads (46, 42, 38, 34, 30, 30 B), each count 1 / offset 18, while the editor list changed (6→2 events); 6 identical `op09` writes with record 3 `70 00 01`; local `macro_2` .mac (4 events: b down 125, b up 1031, c down 140, c up 0) + `macro.config` with 2 entries |
| M4 | `m04_macro_assign_second` | record 4 -> Macro Function -> `macro_2` -> Release Stop -> Apply | `op15` 52 B: count 2, offsets `[20, 32]`, macro 0 = `a` (2 events, delays 453/1453), macro 1 = `b`,`c` (4 events, delays 125/1031/140/0); `op09` record 3 `70 00 01`, record 4 `70 01 01` |
| M5 | `m05_macro_release_times` | record 3 -> `macro_1` -> Stop after specified times, Rate 3 | `op15` 52 B same two macros (only scratch bytes differ); `op09` record 3 **`71 00 03`** |
| M6 | `m06_macro_release_immediate` | record 3 -> `macro_1` -> Release Immediately | `op09` record 3 **`70 00 03`**; `op15` 52 B unchanged |
| M6b | `m06b_macro_press_down` | record 3 -> `macro_1` -> Press Down | `op09` record 3 **`70 00 02`**; `op15` 52 B unchanged |
| M6c | `m06c_macro_regular` | record 3 -> `macro_1` -> Regular | `op09` record 3 **`70 00 00`**; `op15` 52 B unchanged |
| M7 | `m07_macro_rename` | rename `macro_2` -> `macro_two` | **No wire traffic** beyond `opAA`/`op1A`; only `macro.config` changed locally |
| M8 | `m08_macro_unstore_or_clear` | delete `macro_two` (delete button, accepted assigned-button prompt) | `op15` 30 B count 1 (`macro_1` only), then `op09` with record 4 reset to its default `10 08 00` and record 3 kept `70 00 00`; `.mac` and `macro.config` entry removed |
| M9 | `m09_macro_restore_forward` | record 3 -> Forward, Apply | Only `op03` read + `op09` write (`10 10 00 10 08 00 ...`), **no `op15`** |

Extra notes / deviations:
- M6b and M6c were added because the original chooser has five release
  options (`Regular`, `Release Stop`, `Press Down`, `Release Immediately`,
  `Stop after the specified number of times`), not four; all five codes are
  now captured.
- M8: the original app showed a prompt because `macro_two` was assigned to
  record 4; the user accepted it and the capture completed normally.
- The optional reconnect/press-persistence test was not run.
- `FUN_0049a7d0` in the original exe builds the payload: header `AA 55`,
  u16 total size `16 + 6*M + 4*E`, u16 M, 10 uninitialized bytes, u16
  offsets `offset[0] = 16 + 2*M`, then per macro `u16 event_count`, 2
  uninitialized bytes, events from the `.mac` JSON (`Delay` via `atoi`,
  `Type`, `Button`, `Action == "down"` -> bit 7). Its output matches every
  captured payload.
- Restore: after the user closed the original app, the profile folder was
  restored from `captures/backup_profile_before_macro` (extra `.mac` and
  `macro.config` removed; 19 files, 0 hash differences), capture host exited
  (`status: EXITED`), no USBPcap/Redragon process left. The active profile
  JSON was already semantically identical after M9.

Exit criteria: payload layout consistent across M1-M9 (`0x15` builder
formula + all observed sizes/offsets/events), release modes and repeat count
mapped for all five options, delete/rename behaviour known. **Design drafted
in `docs/superpowers/specs/2026-12-27-gui-macro-management-design.md`; no
macro code is written until the user explicitly approves it.**
