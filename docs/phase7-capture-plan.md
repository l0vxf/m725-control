# Follow-up passive capture plan (post-parity)

Status: **executed 2026-12-25/26 (passive capture only; findings analysed).**
The capture session ran with the original app performing the writes and this
project's apps closed; no production code changed. Results are summarised in
`docs/parity-capture-findings.md`, with per-capture rows in
`captures/INDEX.md` and protocol details in `PROTOCOL.md`. The live session is
closed, the original app's local profile was restored from its pre-session
backup (byte-identical), and the elevated capture host was exited. The macro
group (`0x15`) was stopped per the rule below and is recorded as seen, not
implemented. The design was approved and implemented on 2026-12-26 (see
`docs/phase7-implementation.md`).

Goal: capture what the original Redragon M725-LIT app sends on the wire for
the features the parity pass deliberately left out, so they can be either
confirmed and implemented later or left plainly unavailable. During the
session the **original app does the writing**; this project only records USB
traffic. No custom firmware, bootloader, factory-reset or unknown-opcode
write is ever made.

## What is already known (and what is not)

From `PROTOCOL.md` and Phase 3 captures:

| Feature | Current evidence |
|---|---|
| Polling 500 / 1,000 Hz | CONFIRMED: byte 11 of the 86-byte settings block, `02` = 500 Hz, `03` = 1,000 Hz (`04_polling`). All other codes (including 250 and 125 Hz) are UNKNOWN. |
| Debounce (6/8/12 ms) | UNKNOWN. JSON default `key_debounce_time=1` matches the last byte of the tail sequence `03 0A 03 0A 01` at bytes 77..81, but no UI change was captured. |
| Bluetooth / 2.4G sleep levels | UNKNOWN. JSON defaults `ble_sleep1=3, ble_sleep2=10, device_sleep1=3, device_sleep2=10` match the same tail sequence; field boundaries, encoding and whether the wired app reads/writes them are unverified. |
| Extra button categories (fire, keyboard, multimedia, system, macro, Office) | UNKNOWN. Only left click (`0x100100`), right click (`0x100200`), middle click (`0x100400`), back (`0x100800`), forward (`0x101000`) and DPI cycle (`0x130300`) are confirmed. Opcodes `0x0A, 0x0B, 0x12, 0x15, 0x17, 0x1B, 0x1C` were never seen live. |
| Bytes 61-62 and 70-71 of the settings block | CONFIRMED read/write difference (`00 00` on read, `03 03` on every captured write); meaning UNKNOWN. |
| Windows "Quick mouse setup" | Out of scope: it changes OS pointer settings, not mouse protocol. |

## Safety rules for the session

- The user is present for the whole session and performs the UI actions in
  the original app when asked. The original app stays closed outside the
  capture steps.
- Use the existing tools from Phase 3: elevated capture host
  `tools/capture/capture_host.ps1` (USBPcapCMD on `\\.\USBPcap1`) and the
  non-elevated `tools/capture/cap.ps1 start <name>` / `stop` client. Nothing
  new is installed. If the USBPcap control device is missing after a reboot,
  stop and re-plan with the user; do not improvise.
- Confirm the mouse is in the known baseline first: settings equal
  `captures/live-backup-2026-12-25.txt` (500 Hz, active preset 3, all
  presets enabled), or record the current state and restore to it at the
  end. The original Redragon profile is backed up beforehand
  (`%LOCALAPPDATA%\Redragon M725-LIT GAMING MOUSE\`) as in Phase 3.
- One UI change per capture. Start capture, user makes exactly one change,
  wait ~2 s, stop. Repeat the reverse change as its own capture when a
  restore write is useful.
- Stop immediately if the mouse disconnects, moves or clicks by itself,
  the app shows a firmware/update prompt, or a capture contains any 64-byte
  report with an opcode/handshake outside the known read/write family
  (`01, 02, 03, 05, 06, 07, 09, 1A`) that looks like firmware, reset or
  bootloader traffic. Close the original app, unplug and replug the mouse,
  and report what happened. Do not replay that capture automatically.
- This project's own `m725-gui` / `m725-cli` must not be running while the
  original app is open (one writer to the config channel at a time).
- Keep one variable per experiment; restore to baseline between feature
  groups and verify the restore write on the wire.

## Capture procedure and file layout

For each experiment below:

1. Start the capture with `tools\capture\cap.ps1 start <name>`.
2. User performs the single action named in the row, then replies "done".
3. Stop with `tools\capture\cap.ps1 stop`; save the pcap and its
   `.config.txt` extraction under `captures/` using the existing naming.
4. Parse the capture: list every distinct config opcode seen, the `op06`
   86-byte settings block before/after (all three chunks reassembled), or
   the `op07`/`op09` 126-byte key-map block before/after. Record frame
   numbers for the request and the reply.
5. Repeat for the second value and for the restore action. A byte/field is
   only promoted to CONFIRMED when the delta is consistent across at least
   two different values and the restore returns the block to its prior
   bytes.

Add each pcap row to `captures/INDEX.md` and the byte-level findings to
`PROTOCOL.md` (with a new vector in Appendix A when a full block is useful).
No production code changes until this analysis is done and reviewed.

## Experiments

### A. Polling rates

| Id | User action in original app | Expected/unknown | Watch for |
|---|---|---|---|
| `09_polling_250` | On the Performance page select 250 Hz (from 500 Hz) | Byte 11 code for 250 Hz (not `02`/`03`) | `op06` write delta; any extra opcode; whether reply status differs |
| `10_polling_125` | Select 125 Hz | Byte 11 code for 125 Hz | Same; also capture the reverse click back to 500 Hz as `11_polling_restore` if the app writes one |

Candidate codes are not assumed in advance. If a rate changes more than
byte 11, record the full block. If the app writes the same `op06` command,
no protocol-crate change is needed beyond extending the polling code table
and the GUI choices.

### B. Debounce and sleep tail fields

The whole 86-byte block is compared, with special attention to bytes
59..85. In particular `77..81 = 03 0A 03 0A 01` and the write-only
`03 03` at bytes 61-62 and 70-71 are currently unexplained.

| Id | User action | Watch for |
|---|---|---|
| `12_debounce_6` | Set Debounce to 6 ms | Changes inside bytes 59..85; any change to bytes 77..81 vs bytes 61-62/70-71 |
| `13_debounce_8` | Set Debounce to 8 ms | Same byte(s), new value |
| `14_debounce_12` | Set Debounce to 12 ms | Same byte(s), new value; whether a 4th value exists |
| `15_debounce_restore` | Return Debounce to the default shown at start | Restore write should match baseline byte-for-byte |
| `16_sleep_bt_level1` | Set Bluetooth sleep to Level 1 | Tail delta; note whether a separate write occurs immediately |
| `17_sleep_bt_level2` | Set Bluetooth sleep to Level 2 | Tail delta |
| `18_sleep_24g_level1` | Set 2.4G sleep to Level 1 | Tail delta |
| `19_sleep_24g_level2` | Set 2.4G sleep to Level 2 | Tail delta |
| `20_sleep_restore` | Return the sleep controls to their starting levels | Restore write compared with baseline |

If a control does not produce any write on the wire while wired, record
that fact (the value may be written only on a later Apply, or only in
wireless mode) and stop that group; do not try to force it through other
tools. Split any capture where more than one byte changes unexpectedly into
a re-run before interpreting fields.

### C. Extra button categories

Goal: observe the wire representation of one key from each category the
original Buttons page offers beyond the confirmed set. Use the same spare
record every time so the block diff stays readable - for example record 7
(the 8th record, currently zero/unused on the captured baseline) if the
original UI allows assigning it; otherwise use the side button (record 3)
and restore it after each category. Capture the key-map block before and
after every assignment, plus any extra opcodes the app sends.

| Id | Category (one example key) | Watch for |
|---|---|---|
| `21_btn_fire` | Fire key | New 3-byte key code in the record; extra opcodes before/after `op09` |
| `22_btn_keyboard` | A standard keyboard key (e.g. letter A) | Key code layout and whether a modifier byte/size changes |
| `23_btn_multimedia` | One multimedia key (e.g. Play/Pause) | Key code and any separate block or opcode |
| `24_btn_system` | One system function (e.g. Calculator or Lock PC) | Key code and any separate block or opcode |
| `25_btn_macro` | One simple macro assignment (single keystroke macro if the UI allows) | Whether opcodes `0x0A/0x0B/0x12/0x15/0x17/0x1B/0x1C` appear; block size and storage location |
| `26_btn_office` | One Office key (e.g. Excel or Homepage) | Key code and any extra block/opcode |
| `27_btn_restore` | Restore the chosen record to its original value | Confirm the baseline block returns; note whether the app writes any helper block too |

Macro Management may open a separate editor and write more than one block;
capture it as one experiment but analyse each opcode separately, and do not
infer macro semantics from a single sample. If any experiment sends an
unexpected opcode with unknown length/reply, stop the group and record the
opcode under "seen but not implemented" rather than trying to reproduce it.

## Deliverables after the session

- New pcap + `.config.txt` files in `captures/` with matching rows in
  `captures/INDEX.md`.
- `PROTOCOL.md` updated: polling code table, tail-field offsets and encoding
  (or an explicit "not written while wired" note), key-code encoding for
  each observed category, and any opcode reference updates - each labelled
  CONFIRMED only where the delta repeated and reversed cleanly.
- A short findings note (e.g. `docs/parity-capture-findings.md`) listing what
  was confirmed, what remained ambiguous, and what stays unsupported.
- Only then a separate implementation design + plan for any confirmed
  features. Anything not confirmed stays absent from the app and keeps its
  "Not available in this build" note.

## Approval checklist before starting

- [x] User approves a passive capture session with the original app open
      and this project's apps closed.
- [x] User confirms the mouse baseline / agrees to restore changed controls
      after each group.
- [x] Capture host is relaunched elevated (`tools\capture\capture_host.ps1`)
      and `\\.\USBPcap1` is listed as openable.
- [x] User knows the stop rules above and will pause if the mouse behaves
      oddly.
- [x] Separate go-ahead for any implementation work that follows from the
      findings (still required after the findings review; no production code
      changed by the capture session).

## Execution outcome (2026-12-26)

- Planned experiments were adjusted on the fly to keep one variable per
  capture: polling `10`-`12`, debounce `13`-`16`, sleep `17`-`21`, button
  categories `22`-`30`, and bonus follow-ups `31`-`39` (Fire parameters,
  Ctrl/Shift/Alt keyboard, Volume+, Sleep/Power system codes, Office Undo,
  final restore). All 31 new captures are indexed in `captures/INDEX.md`.
- Macro creation (`27`) showed no macro opcode; assigning the macro (`28`)
  sent `op15` once. Per the stop rule the macro group stopped there; `0x15`
  is documented as seen and not implemented. No further macro probing was
  done.
- All 40 captures were checksum/echo verified; settings and key-map restores
  returned byte-identical baseline blocks. Session cleanup restored the
  original app's local profile and exited the capture host.
- Findings: `docs/parity-capture-findings.md`. Next: propose implementation
  scope and get explicit approval before planning/coding.
