# Phase 7 passive capture findings

Status: **implemented per approved design (2026-12-26); capture evidence
below is unchanged.** This note summarises what the post-parity passive
capture session (captures `09`-`39`, 2026-12-25/26) confirmed, what stayed
ambiguous, and what remains unsupported. The wire details live in
`PROTOCOL.md` (5.1, 5.2, 5.5, Appendix A); per-capture rows are in
`captures/INDEX.md`; the executed capture plan is
`docs/phase7-capture-plan.md`.

> Later updates (2026-12-27): the "not captured / unsupported" lists below
> describe the capture findings at the time. The current build also offers
> DPI + / DPI -, the 16 other multimedia entries, all 11 Office keys and a
> 106-key keyboard table (every non-modifier record of the original app's
> `0x2D0380` table) as `Support::Experimental` in the protocol/CLI and
> directly in the GUI (no Experimental toggle since the 2026-12-26 redesign).
> After the 2026-12-27 passive capture session (`m01`-`m09`, `m06b`/`m06c`)
> decoded the `0x15` macro upload, Macro Management is implemented too:
> protocol builder/library, device upload, CLI `macro upload` / `keymap set
> --code macro:...`, and the GUI Macros page + Macro button group (see
> `PROTOCOL.md` 5.5, `docs/superpowers/specs/2026-12-27-gui-macro-management-design.md`,
> `docs/phase6-gui.md` "Button actions complete, profile tools and Quick
> mouse setup" and "Macro Management (2026-12-27)"). Manual/preset-only macro
> use stays limited to what 5.5 lists as unobserved and refused.

Implementation followed the approved Approach B design
(`docs/superpowers/specs/2026-12-26-phase7-confirmed-features-design.md`)
and plan (`docs/superpowers/plans/2026-12-26-phase7-confirmed-features.md`);
the protocol/CLI/GUI record, safety matrix and verification results are in
`docs/phase7-implementation.md`. Everything confirmed on the wire is now
available normally; the original app's uncaptured sleep options, custom
Fire timing, the curated standard keyboard set, modifier combinations and
Win are offered only behind Experimental controls and labelled
experimental; macros and everything outside that scope stay unavailable.
**During implementation no live hardware writes were run.** After separate
explicit approval, live CLI and GUI hardware sessions were run on 2026-12-26
and the mouse was restored with the baseline key-map block written and
acknowledged; a fresh backup read back byte-identical to the pre-test baseline
(see `docs/phase7-implementation.md`, "Live hardware verification"). Button-map
read-back is still stale on this firmware and is never treated as
verification of a write. Physical button-press confirmation exists on the
Forward side button for Volume + (Windows volume 40% -> 44%), keyboard A
(typed `a`), Ctrl+B (Ctrl+B key-down) and Fire 50 ms / 2 keys (two left
clicks 55 ms apart); other remapped actions, keyboard combos and Fire
parameters were not physically observed. A full screen-reader speech session
(skipped by the user) and Linux (no WSL or Linux target installed) remain
unverified.

## Method and safety

- The original Redragon app performed every write; this project's apps were
  not running. Packets were recorded passively on `\\.\USBPcap1` and extracted
  to `captures/<id>.config.txt` (64-byte config reports only).
- No experimental or guessed command was sent by our code. The elevated
  capture host was exited after the session.
- Every OUT checksum and every IN header echo was re-verified across captures
  `09`-`39`: 0 mismatches. Every settings write changed only the intended
  byte(s) of the 86-byte block; every button write changed only record 3
  (bytes 9..11) of the 126-byte key-map block.
- The side button (record 3) started as Forward (`10 10 00`) and was returned
  to Forward at the end. The final key-map write in `39_btn_restore_final`
  equals the launch baseline byte-for-byte; the settings restore in
  `21_sleep_restore` equals the baseline settings block byte-for-byte.
- After the original app was closed, the original app's local profile folder
  was restored from `captures/backup_profile_before_phase7` and verified
  byte-identical (19 files, 482 874 B). Residual: the one `0x15` upload in
  `28_btn_macro` may persist in a mouse macro slot; no button references it
  after the restore and it was not probed.

## Confirmed on the wire

### Settings block (`op05` / `op06`, 86 bytes)

| Field | Offset | Encoding | Captured values |
|---|---:|---|---|
| Polling rate | 11 | code | `00` 125 Hz, `01` 250 Hz, `02` 500 Hz, `03` 1000 Hz (all four) |
| Bluetooth Level 1 sleep | 77 | direct minutes, u8 | 3, 5, 10, 15 |
| Bluetooth Level 2 sleep | 78 | direct minutes, u8 | 10, 15, 30 |
| 2.4G Level 1 sleep | 79 | direct minutes, u8 | 3, 5 |
| 2.4G Level 2 sleep | 80 | direct minutes, u8 | 10, 15 |
| Debounce | 81 | code | `00` 6 ms, `01` 8 ms, `02` 12 ms |

- Each UI change sent `op01`, `op06` 56@0, `op06` 30@56, `op02` and changed
  only the intended byte(s). No `op05` read preceded those writes.
- Read/write quirk explained further: the Phase 3 launch read returned
  `00 00` at bytes 61-62 and 70-71, while every app write sent `03 03` there.
  After live writes using the captured write template, the Phase 7 launch read
  (`09_baseline_launch`) returned `03 03` there too, matching the latest
  pre-session backup. The values persist once written, their meaning is still
  unknown, and the existing write template (`03 03` at those offsets) matches
  every observed app write. Other unknown tail bytes stay preserved verbatim.

### Key-map block (`op07` / `op09`, 126 bytes; 42 x 3-byte records)

Record 3 was the test slot. Restoring Forward returned the block
byte-identical to baseline. No `op07` read preceded the writes in `22`-`39`
(each edit used `op03` read 34 B @0 twice, `op01`, `op09` 56@0 + 56@56 +
14@112, `op02`).

| Category | Wire bytes | Layout | Confirmed samples |
|---|---|---|---|
| Fire | `14 II NN` | `0x14`, interval ms, key count | `14 32 02` (50 ms, 2), `14 0A 03` (10 ms, 3) |
| Standard keyboard | `20 MM UU` | modifier bitmask, USB HID Keyboard usage | `20 00 04` (plain A), `20 01 05` (Ctrl+B), `20 02 05` (Shift+B), `20 04 05` (Alt+B) |
| Multimedia | `30 UU LL` | u16 LE USB HID Consumer usage | `30 CD 00` (Play/Pause), `30 E9 00` (Volume+) |
| System Function | `40 SS 00` | subcode LE | Sleep `40 01 00`, Wake Up `40 02 00`, Power `40 04 00` |
| Office key | `20 10 UU` | modifier marker `0x10`, HID letter usage | Copy `20 10 06`, Undo `20 10 1D` |
| Macro Function | `70 00 00` | macro reference | CONFIRMED wire result in `28`; all five release modes captured in `m02`/`m04`-`m06c`; implemented 2026-12-27 together with the `0x15` list upload |

### Macro upload `0x15` (seen once in Phase 7; fully decoded 2026-12-27)

- `28_btn_macro` sent one unchunked 38-byte write with new opcode `0x15`
  (`04 5C 06 15 26 00 00 00` + `AA 55 26 00 ... 01 02`), reply echoed the
  request. It then wrote the key-map record as `70 00 00`.
- Only the opcode/length/reply behavior, 38-byte size, `0x55AA` magic-like
  start, size-like word `0x0026`, constant word `0x0001`, and the event-looking
  tail are observed. The eight words after `01 00` are unexplained, and the
  event encoding is inferred from a single four-event macro, not verified.
- Writes `27_macro_create` showed creating/storing a macro in the app's own
  Macro Management only rewrote the unchanged key map and saved local files;
  no macro opcode went over USB at creation time. The macro opcode appeared
  only when the macro was assigned to a button.
- Per the approved plan, the macro group stopped here. `0x15` is recorded as
  seen but not implemented and must not be sent by our tool without a separate
  design and explicit approval.
- **Update 2026-12-27:** the later passive session `m01`-`m09` (+ `m06b`/
  `m06c`) decoded the complete payload layout (whole stored list; 16-byte
  header + 2*M offsets + per-macro 4-byte header + 4-byte events; the eight
  "unexplained" bytes are 10 scratch bytes + 2 pad bytes the device ignores),
  the receiver 24-byte chunk recipe and all five release modes. See
  `PROTOCOL.md` 5.5 and `docs/macro-capture-plan.md`; the builder, device
  upload, CLI and GUI are implemented per the approved Macro Management
  design. Empty-list (`M=0`) uploads, wired payloads above 56 bytes, macro
  read-back and slot clearing remain unobserved and are refused/unsupported.

## Ambiguous / inferred only (offered only as Experimental, or unavailable)

- Sleep values 1 and 2 min on all four controls, 15 min on 2.4G Level 1, and
  other static UI list entries were not captured. Direct-minute encoding and
  6/8/12 ms debounce codes cover every observed value. The implementation
  offers these uncaptured original-app options only as Experimental choices
  (matching the original list per field); any value outside a field's list
  is preserved as read and never offered as a choice or written by
  read-modify-write.
- Standard keyboard Win modifier (`0x08`) and usages other than A (`0x04`) and
  B (`0x05`) follow the standard HID pattern by inference only; modifier
  combinations were not captured. The implementation offers the curated
  79-key standard keyboard table (US usages `0x04..=0x31` and `0x33..=0x53`,
  `0x32` excluded), every modifier combination and Win only as Experimental
  choices; the four captured actions (A, Ctrl+B, Shift+B, Alt+B) are
  confirmed. Usages outside that table are unsupported and preserved.
- Multimedia usages other than Play/Pause (`0x00CD`) and Volume+ (`0x00E9`)
  were not captured; whether every original UI option is a plain Consumer-page
  usage is unverified. Only the two captured codes are offered; all other
  multimedia entries stay unavailable.
- System Function codes other than Sleep/Wake Up/Power and Office actions
  other than Copy/Undo were not captured and are not offered. Only the five
  captured codes are offered.
- Fire parameter limits/range (only 50 ms / 2 keys and 10 ms / 3 keys) are
  unverified. The two captured pairs are confirmed; custom non-zero interval
  and key count (1..=255 each) are offered only behind Experimental controls.
  Zero values are rejected.
- Macro payload semantics, macro read-back, slot persistence/clearing and the
  `0x15` protocol are unverified; macro support is not implemented. `0x15`
  has no builder and macro references (`0x70 00 00`) stay read-only and
  preserved. (Update 2026-12-27: the payload and release modes were captured
  and are implemented - see `PROTOCOL.md` 5.5; read-back, slot clearing,
  wired >56 B and `M=0` remain unverified/refused, and macro codes with
  unsupported `70`/`71` shapes stay read-only and preserved.) The unexplained
  `03 03` settings bytes' meaning and tail bytes 59..76, 82..85 remain
  unknown; non-template tail bytes must be preserved verbatim.
- Previously known gaps still open: failure replies/timeouts, dongle mode 2,
  unused opcodes (`0x04, 0x0A, 0x0B, 0x12, 0x17, 0x1B, 0x1C`), `op03`
  descriptor field meanings, second DPI u16 semantics, non-multiple-of-50 DPI
  formula, `0x1A` reply meaning, and unobserved key codes (`0x130100`,
  `0x130200`, `0xA03000`, `0xA03100`, etc.) remain unsupported and preserved.

## Unsupported in this build (never written)

- Macro creation, macro upload (`0x15`), macro assignment (`0x70 00 00`) and
  macro slot management. (Update 2026-12-27: creation/upload/assignment are
  implemented per `PROTOCOL.md` 5.5; empty-list upload, wired uploads over
  56 bytes, global-hook recording, and macro read-back/clearing remain
  unsupported.)
- Multimedia entries other than Play/Pause and Volume +, System Function
  values other than Sleep, Wake Up and Power, and Office actions other than
  Copy and Undo.
- Standard USB HID usages outside the curated 79-key table (including
  `0x32`), arbitrary raw 24-bit key codes, and modifier bits above `0x0F`.
  The GUI has no raw-code text entry; the CLI accepts hex only when it
  decodes to an allowed action.
- Polling codes other than 125/250/500/1,000 Hz, debounce values other than
  6/8/12 ms, and sleep values outside each field's original option list;
  unknown stored codes are preserved as read and replaced only by an
  explicit choice.
- DPI+/DPI- (`0x130100`/`0x130200` and similar) and other unobserved key
  categories.
- Wireless/dongle mode, firmware/bootloader/reset/factory-reset paths and
  unobserved opcodes.

## Implementation outcome

The approved design and plan were implemented on 2026-12-26 and verified
with workspace tests (200 passed, 0 failed after the final review fix wave;
199 at the end of Task 9), a warning-free release build and hardware-free demo
screenshots at 1120x780 and 960x640. After separate explicit approval, live
CLI and GUI hardware sessions were run on 2026-12-26: settings wrote and read
back exact, key-map writes were acknowledged with the expected stale
read-back, the GUI read/edited/reviewed/applied/reverted polling, and the
mouse was restored with the baseline key-map block written and acknowledged
(a fresh backup read back byte-identical to the pre-test baseline). Stale
key-map read-back is never counted as verification of a write. Physical
button-press confirmation exists on the Forward side button for Volume +
(Windows volume 40% -> 44%), keyboard A (typed `a`), Ctrl+B (Ctrl+B
key-down) and Fire 50 ms / 2 keys (two left clicks 55 ms apart); other
remapped actions, keyboard combos and Fire parameters were not physically
observed. The Windows UI Automation tree was inspected and icon-button/select
names and slider bounds were fixed; a real screen-reader speech session
(skipped by the user) and Linux (no WSL or Linux target installed) were not
exercised. See `docs/phase7-implementation.md` for the protocol additions,
CLI grammar, safety matrix, TDD record, live verification and screenshot
results, `docs/phase6-gui.md` ("Phase 7 confirmed features" and "Live GUI
session") for the GUI details, and `captures/live-phase7-gui/` for the
GUI/UIA evidence plus `captures/live-phase7-physical-*.log` for the press
checks.
