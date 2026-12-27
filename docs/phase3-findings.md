# Phase 3 findings - live protocol observations (wired mode)

All statements below are CONFIRMED on the wire on 2026-12-25 unless marked
otherwise. Source captures are in `captures/` (see `captures/INDEX.md`).

## 1. Transport

- Config channel is the HID interface MI_01 Col02 of wired
  `USB\VID_320F&PID_226E\5&242A2F40&0&1`:
  - Requests: interrupt OUT endpoint `0x05`, 64-byte HID report.
  - Replies: interrupt IN endpoint `0x82`, 64-byte HID report.
- Report ID byte 0 = `0x04`.
- Unrelated mouse input traffic on endpoint `0x81` (8-byte reports) was present
  in every capture and is not part of the config protocol.
- Every 64-byte config packet in the captures was either an OUT request on
  `0x05` or its paired IN reply on `0x82`.
- 237 OUT requests / 237 IN replies across captures 01-08; every request is
  followed by exactly one reply whose first 8 bytes are identical to the
  request's first 8 bytes (CONFIRMED, 0 mismatches).

## 2. 64-byte report framing

Request layout:

| Offset | Size | Meaning | Status |
|---|---:|---|---|
| 0 | 1 | report ID = `0x04` | CONFIRMED |
| 1-2 | 2 | checksum, u16 LE | CONFIRMED |
| 3 | 1 | opcode | CONFIRMED |
| 4 | 1 | payload length (bytes at offset 8+) | CONFIRMED |
| 5-6 | 2 | offset, u16 LE (start of chunk inside the logical block) | CONFIRMED |
| 7 | 1 | `0x00` in all successful requests | CONFIRMED |
| 8-63 | 56 | payload (zero-padded) | CONFIRMED |

Checksum:
- `checksum = (sum of request bytes 3..63) & 0xFFFF`, stored LE at bytes 1-2.
  Verified on all 237 OUT requests across opcodes `01 02 03 05 06 07 09 1A`.
  For writes the payload bytes are included in the sum.
- Examples: `op1A len2 off0` -> `04 1C 00 1A 02 00 00 00`;
  `op03 len34 off0` -> `04 25 00 03 22 00 00 00`;
  `op07 len56 off0` -> `04 3F 00 07 38 00 00 00`;
  `op06 len56 off0` -> `04 3E 09 06 38 00 00 00` (payload included);
  `op09 len56 off0` -> `04 5D 02 09 38 00 00 00` (payload included).

Reply layout:
- Bytes 0..7 echo the request header exactly, including the request checksum
  (CONFIRMED on all 237 replies).
- Bytes 8..(7+len) contain the reply payload; remaining bytes up to 63 are zero
  in the captured replies.
- Byte 7 was `0x00` in every reply observed. Static analysis reports failure
  statuses `FF` / `FE` in that position; not observed live (GUESSED from static).
- Consequence: a reply's bytes 1-2 are NOT a checksum of the reply's own
  bytes 3..63; they are the request checksum echoed back.

## 3. Multi-packet block transfer

A logical block is read or written in chunks. Each chunk request carries its
own `offset` and `length`; the reply echoes the same offset/length and carries
the chunk payload. Chunk order is not necessarily increasing offset.

Confirmed transfer shapes:

| Logical block | Read | Write | Read chunks seen | Write chunks seen |
|---|---|---|---|---|
| 34 bytes (status/page descriptor) | `op03` len=34 | not captured | 34 @ off 0 | - |
| 86 bytes (DPI / polling / sleep / stage enables) | `op05` | `op06` | 1 @ 0 (empty-ish), 56 @ 0, 30 @ 56 | 56 @ 0, 30 @ 56 |
| 126 bytes (key map) | `op07` | `op09` | 56 @ 0, 56 @ 56, 14 @ 112 | 56 @ 0, 56 @ 56, 14 @ 112 |

- The `op05` read sequence in `01_app_launch` requested chunk `len=1 off=0`,
  then `len=56 off=0`, then `len=30 off=56` (all three replies together make
  the 86-byte block). Writes use `op06` chunks `56@0`, `30@56`.
- The `op03` read request has a 34-byte length but the request payload is all
  zeros (it is a read request); the reply carries the 34 bytes.
- Typical save sequence for DPI/polling changes:
  `op01` (no payload) -> `op06` 56@0 -> `op06` 30@56 -> `op02` (no payload).
- Typical save sequence for a key-map change:
  `op03` read (twice) -> `op01` -> `op09` 56@0 -> `op09` 56@56 ->
  `op09` 14@112 -> `op02`.

## 4. Opcodes seen live

| Opcode | Direction | Observed use |
|---|---|---|
| `01` | request/reply (len 0) | begin/query before a write or read sequence |
| `02` | request/reply (len 0) | end/commit after a write or read sequence |
| `03` | read (len 34 @ 0) | 34-byte descriptor read (device/page info) |
| `05` | read (chunks 1, 56, 30) | read the 86-byte settings block |
| `06` | write (chunks 56, 30) | write the 86-byte settings block |
| `07` | read (chunks 56, 56, 14) | read the 126-byte key-map block |
| `09` | write (chunks 56, 56, 14) | write the 126-byte key-map block |
| `1A` | periodic poll (len 2, off 0, payload `00 00`) | every ~10 s; reply 2 bytes at offset 8 |

`0x1A` poll details:
- Request payload `00 00`; reply data 2 bytes.
- `01_app_launch`: first reply `63 01`, later `64 01`.
- `02` capture: `64 01`; `03` capture: `64 02`.
- Meaning not yet established (likely status/counter); mark UNKNOWN.

Opcodes from Phase 2 static analysis that were NOT observed live:
`04`, `0A`, `0B`, `12`, `15`, `17`, `1B`, `1C`, `AA` (dongle mode 2),
and the separate 17-byte `HidD_SetOutputReport` path. Treat their live layout
as unverified until captured/needed.

## 5. 86-byte settings block (CONFIRMED layout where field-labelled)

Baseline observed at launch / after app refresh (`01_app_launch`, `02`, `03`):

```
off 00: 00 01 04 02 00 01 00 FF 00 00 00 02 02 00
off 14: 01 00 07 07 90 01 FF 00 00    preset 1: enabled, X=0x0707, Y=400,   RGB=FF 00 00 (red)
off 23: 01 00 0F 0F 20 03 00 00 FF    preset 2: enabled, X=0x0F0F, Y=800,   RGB=00 00 FF (blue)
off 32: 01 00 1F 1F 40 06 00 FF 00    preset 3: enabled, X=0x1F1F, Y=1600,  RGB=00 FF 00 (green)
off 41: 01 00 2F 2F 80 0C 00 FF FF    preset 4: enabled, X=0x2F2F, Y=3200,  RGB=00 FF FF (cyan)
off 50: 01 00 4F 4F 00 19 FF 00 FF    preset 5: enabled, X=0x4F4F, Y=6400,  RGB=FF 00 FF (purple)
off 59: 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 03 0A 03 0A 01 00 00 00 00   (READ)
```

Important read/write difference in the tail: the launch `op05` read returned
zeros at offsets 61-62 and 70-71, while all 20 captured `op06` write blocks
(captures 02-07) had `03 03` at those offsets (write tail:
`00 00 03 03 00 00 00 00 00 00 00 03 03 00 00 00 00 00 03 0A 03 0A 01 00 00 00 00`).
No op05 read after a write was captured. See `PROTOCOL.md` section 5.1.

Note: later captures (06/07) show that the user's profile had different
first-DPI-field values for presets 2 and 5 by then (`0E 0E` = 3598 and
`50 50` = 20560; JSON had `StageDPIX=3598` and `20560`). The layout below is
unaffected.

### 5.1 14-byte header (offsets 0..13)

| Offset | Observed values | Meaning | Status |
|---:|---|---|---|
| 0 | `00` | constant | observed |
| 1 | `01` | constant | observed; meaning unknown |
| 2 | `04` | constant | observed; meaning unknown |
| 3 | `02` | constant | observed; meaning unknown |
| 4 | `00` | constant | observed |
| 5 | `01` | constant | observed; meaning unknown |
| 6 | `00` | constant | observed |
| 7 | `FF` | constant | observed; meaning unknown |
| 8-10 | `00 00 00` | constant | observed |
| 11 | `02` / `03` | polling rate selector: `02` = 500 Hz, `03` = 1000 Hz | CONFIRMED (`04_polling`); other values not captured |
| 12 | `00`..`04` | active DPI preset, 0-based (0=preset 1 .. 4=preset 5) | CONFIRMED (`02`, `05`) |
| 13 | `00` | constant | observed |

### 5.2 Five 9-byte DPI preset records (offsets 14..58)

Record `i` (0..4) starts at `14 + 9*i`:

| Rel. offset | Size | Field | Status |
|---|---:|---|---|
| 0 | 1 | enabled flag: `01` enabled, `00` disabled | CONFIRMED (`06`: preset 4 at abs 41; `07`: preset 1 at abs 14, preset 5 at abs 50) |
| 1 | 1 | `00` constant | observed |
| 2-3 | 2 | first DPI value, u16 LE (JSON `StageDPIX`) | CONFIRMED value position (`03`: preset 3 bytes 34-35 change with UI DPI edit) |
| 4-5 | 2 | second DPI value, u16 LE (JSON `StageDPIY`) | CONFIRMED equals UI values 400/800/1600/3200/6400 |
| 6 | 1 | R | CONFIRMED from preset colours matching UI (red/blue/green/cyan/purple) |
| 7 | 1 | G | same |
| 8 | 1 | B | same |

Absolute offsets of the enable flags: preset 1 = 14, 2 = 23, 3 = 32, 4 = 41,
5 = 50.

Observed record values at first launch:

| Preset | Enable | First u16 (hex / dec) | Second u16 (dec) | RGB | LED colour |
|---|---|---:|---:|---|---|
| 1 | 14 | `0x0707` / 1799 (UI 400) | 400 | FF 00 00 | red |
| 2 | 23 | `0x0F0F` / 3855 (UI 800; later `0x0E0E` / 3598 = UI 750) | 800 | 00 00 FF | blue |
| 3 | 32 | `0x1F1F` / 7967 (UI 1600) | 1600 | 00 FF 00 | green |
| 4 | 41 | `0x2F2F` / 12079 (UI 2400) | 3200 | 00 FF FF | cyan |
| 5 | 50 | `0x4F4F` / 20303 (UI 4000; later `0x5050` / 20560 = UI 4050) | 6400 | FF 00 FF | purple |

DPI value capture `03_dpi_value` and the other captures together give the
mapping from the UI DPI number D to the first u16:
- `first_u16 = 0x0101 * (D/50 - 1) = 257 * (D/50 - 1)` for every observed
  value (all multiples of 50): 400 -> `0x0707` (7), 750 -> `0x0E0E` (14),
  800 -> `0x0F0F` (15), 1200 -> `0x1717` (23), 1600 -> `0x1F1F` (31),
  2000 -> `0x2727` (39), 2400 -> `0x2F2F` (47), 4000 -> `0x4F4F` (79),
  4050 -> `0x5050` (80). Both bytes are equal to k = D/50 - 1, so
  `D = 50 * (k + 1)`. (CONFIRMED on the 9 observed values; other values,
  especially non-multiples of 50, are unverified.)
- This also corrects the earlier reading of the JSON: `StageDPIX` is this
  encoded value, while the JSON `StageDPIY` (400/800/1600/3200/6400) is a
  separate field that was not changed by the UI edit. The real UI values at
  first launch were 400/800/1600/2400/4000.
- In `03_dpi_value`, preset 3 first u16: `1F 1F` -> `17 17` (UI 1200) ->
  `27 27` (UI 2000) -> `1F 1F` (UI 1600 restore). The second u16 stayed
  `40 06` (1600) throughout.
- Meaning of the second u16 is not confirmed (probably Y-axis DPI); the UI
  edit did not modify it. `StageXY=0` in the JSON; whether a separate X/Y edit
  exists was not captured.

Preset LED colour is fixed per preset in the UI; no separate RGB write command
was produced by any tested action. Changing active preset only updated byte 12.

### 5.3 Trailing 27 bytes (offsets 59..85)

Read baseline: `00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 03 0A 03 0A 01 00 00 00 00`
Write baseline (all op06 writes): `00 00 03 03 00 00 00 00 00 00 00 03 03 00 00 00 00 00 03 0A 03 0A 01 00 00 00 00`
(difference: offsets 61-62 and 70-71 are `03 03` on write, `00 00` in the launch read)

Observed values match JSON `ReportStages`:
- `03 0A 03 0A 01` appears in the tail; JSON has `ble_sleep1=3, ble_sleep2=10,
  device_sleep1=3, device_sleep2=10, key_debounce_time=1`.
- Field positions in the tail are NOT yet confirmed by a UI change capture.
  Treat tail field mapping as GUESSED (candidate, not proven).

## 6. 126-byte key-map block (CONFIRMED)

- Layout observed: 42 records of 3 bytes each (42 * 3 = 126).
- Each record is an assignment code stored big-endian-looking on the wire:
  bytes `10 01 00` correspond to JSON assignment `0x100100`; `13 03 00`
  corresponds to `0x130300`; `10 10 00` corresponds to `0x101000`.
  (Equivalently, code = b0<<16 | b1<<8 | b2 with wire order b0,b1,b2.)
- Baseline first 8 records at launch:
  `10 01 00`, `10 04 00`, `10 02 00`, `10 10 00`, `10 08 00`, `13 03 00`,
  `A0 30 00`, `A0 31 00`; records 8..41 are `00 00 00`.
- Record 3 (bytes 9-11) is the Forward side button changed in `08_button_map`
  (user confirmed: this side button goes forward in a browser; the other side
  button goes back):
  - original: `10 10 00` (0x101000) = Browser Forward (CONFIRMED by user)
  - assigned "DPI Cycle": `13 03 00` (0x130300)
  - assigned "Left click": `10 01 00` (0x100100; same code as record 0)
  - restored: `10 10 00`
- Record 4 is `10 08 00` (0x100800) at launch. By elimination it is the other
  side button (user says that one goes back), so 0x100800 = Backward is
  GUESSED, not yet confirmed by an individual assignment capture.
- Record 5 is already `13 03 00` at launch (another button mapped to DPI Cycle).
- The key-map write uses opcode `0x09`; the read uses `0x07`.
- All remaining records (8..41) were zero in every captured block; no macro or
  keyboard-key assignment was captured.

## 7. 34-byte `op03` block

- Read-only in our captures (never written).
- Reply payload (34 bytes) identical in `01_app_launch` and `08_button_map`:
  `AA 55 00 00 20 2A 18 03 01 25 89 26 95 00 E4 00 00 05 00 00 00 00 00 00
  00 00 00 00 00 00 00 00 00 00`
- Starts with `AA 55`; likely a device/page descriptor or capability block.
  Field meanings are not established (UNKNOWN).

## 8. Read/write sequences seen

1. Page refresh / app launch (`01_app_launch`, twice):
   `op01` -> `op03(34)` -> `op07` chunks (126 B) -> `op02` -> `op05` chunks
   (86 B). No `op06`/`op09` writes.
2. Save DPI/polling/preset settings (`02`, `03`, `04`, `05`, `06`, `07`):
   `op01` -> `op06` 56@0 -> `op06` 30@56 -> `op02`.
   The OUT request is acknowledged by an IN reply echoing the 8-byte header and
   the same payload (observed for every `op06` chunk).
3. Save key map (`08`):
   `op03` read (twice) -> `op01` -> `op09` 56@0 -> `op09` 56@56 ->
   `op09` 14@112 -> `op02`. Each `op09` write is answered by an IN reply
   echoing header + payload.
4. Periodic `op1A`: every ~10.0 s, `op1A` len 2 off 0 request `00 00`; reply
   2 bytes (`63 01`, `64 01`, `64 02` seen).
5. No `op01`/`op02` replies carried payload; both echoed the empty request.

The `00` byte at reply byte 7 in all captures is consistent with "success";
failure statuses from static analysis are unverified live.

## 9. Profile JSON notes (for Phase 5)

- `%LOCALAPPDATA%\Redragon M725-LIT GAMING MOUSE\mouse\2026_10_25_22_50_56_477.Json`
  was modified by the app during the session (mtime 16:55).
- Compared with the pre-experiment backup
  (`captures/backup_profile_before_phase3/`), differences observed during the
  session:
  - `LightInfo.MultiColor`: 255 -> 1 (changed at first app launch, 16:35:39).
  - `DPIStages.StageDPIs[1].StageDPIX`: 3855 -> 3598 (0x0F0F -> 0x0E0E).
  - `DPIStages.StageDPIs[4].StageDPIX`: 20303 -> 20560 (0x4F4F -> 0x5050).
  - These last two changed between captures `03` and `06`, not by any write
    issued in our controlled captures (they were already that way before
    `06`), so they appear to be user/app changes outside the experiments.
  - The app appended placeholder entries `DPIStages.StageDPIs[5]` and `[6]`
    (disabled, X=771, Y=0, RGB 0,0,0), which were absent in the backup.
- The wire 86-byte block at `06`/`07` matched the JSON values at that time
  (preset 2 first field `0E 0E`, preset 5 first field `50 50`).
- Backup remains untouched and can restore the pre-experiment profile if
  wanted.

## 10. Gaps / not yet verified

- No failure replies observed (`status FF/FE` unverified live).
- `op04`, `0A`, `0B`, `12`, `15`, `17`, `1B`, `1C` unobserved.
- No dongle (PID `226E` vs `226F`) or mode-2 (`AA` handshake) traffic captured.
- Tail 27 bytes of the 86-byte block not field-verified by UI changes.
- First DPI u16 conversion to UI DPI not fully derived.
- No write of the 34-byte `op03` block observed.
- No keyboard-key or macro assignment recorded in the 126-byte block.

