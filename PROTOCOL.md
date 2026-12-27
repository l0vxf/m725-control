# Redragon M725-LIT configuration protocol (wired and 2.4 GHz receiver)

Status: protocol reference (started as the Phase 4 document, 2026-12-25;
updated 2026-12-26 with the Phase 7 passive capture results, captures 09-39,
`docs/parity-capture-findings.md`, and the battery/2.4 GHz receiver capture
`captures/battery/battery_A_high_2g.pcap`). This is the implementation source
for the replacement tool: code is written from this document, not from the
decompiled original.

Evidence basis:
- Live USB captures in `captures/` (index: `captures/INDEX.md`, notes:
  `docs/phase3-findings.md`, `docs/parity-capture-findings.md`) for wired PID
  `0x226E`, and in `captures/battery/` for receiver PID `0x226F`
  (`docs/battery-capture-plan.md`).
- Static analysis of the original app in `docs/phase2-analysis.md` where noted.

Status labels used below:
- **CONFIRMED** - observed on the wire in our captures (or stated by the user
  for a UI label) and reproduced consistently.
- **GUESSED** - inferred from static analysis or extrapolation, not yet seen
  live. Treat as tentative; verify before relying on it in a write path.
- **UNKNOWN** - not established.

Safety rules for this protocol (from the project requirements):
- Only send **CONFIRMED** commands/opcodes to the mouse.
- Never send firmware update, bootloader, factory reset, or unknown opcodes.
- Prefer read-modify-write: read the block, change only known fields, write the
  whole block back, preserving all unknown bytes.
- Before any custom write testing, the original app must be closed (tray +
  background processes). The Phase 3 and Phase 7 captures (00-39) were passive:
  only the original app wrote. Replacement-app writes (settings, RGB, button
  remaps) were live-verified in Phases 5-6 on 2026-12-25; keep experimental
  paths gated as documented in the implementation notes.

## 1. Device and HID channel

| Item | Value | Status |
|---|---|---|
| Wired device | `USB\VID_320F&PID_226E` (USB composite) | CONFIRMED |
| Config interface | MI_01, collection Col02, usage page `0xFF1C`, usage `0x0092` | CONFIRMED |
| Config endpoints | interrupt OUT `0x05`, interrupt IN `0x82` | CONFIRMED |
| Report size | 64 bytes per transfer, both directions | CONFIRMED |
| Report ID | byte 0 = `0x04` | CONFIRMED |
| Other traffic | endpoint `0x81` 8-byte mouse input reports, unrelated | CONFIRMED |
| Dongle (2.4 GHz receiver) | `USB\VID_320F&PID_226F` (REV_0102, "2.4G Wireless Receiver"); config collection MI_01 Col02, usage page `0xFF1C`, usage `0x0092`; interrupt OUT `0x05` / IN `0x82`; same 64-byte report framing as wired | CONFIRMED live (2026-12-26, `battery_A_high_2g`) |
| Receiver wake handshake | `opAA` len 0 off 0: `04 AA 00 AA 00 00 00 00` + 56 zeros; reply header echo + payload[0] = `0xFF` when awake, `0x00` while asleep (retry every ~5 s) | CONFIRMED (`battery_A_high_2g`, `battery_A_wake_probe_2g`) |
| Receiver chunking (reads) | Reads use 24-byte chunks (mode 2): `op03` `24@0`, `10@24`; `op07` `24@0, 24@24, 24@48, 24@72, 24@96, 6@120`; `op05` `1@0, 24@0, 24@24, 24@48, 14@72` | CONFIRMED (`battery_A_high_2g` frames 9-71) |
| Receiver chunking (writes) | Writes also use 24-byte chunks: `op06` `24@0, 24@24, 24@48, 14@72`; `op09` `24@0, 24@24, 24@48, 24@72, 24@96, 6@120`; `op03` prelude for key-map writes is `24@0, 10@24` | CONFIRMED (`receiver_write_2g`, `receiver_keymap_2g`) |
| Charging cable plugged into mouse | Wired `PID_226E` enumerates as a new USB composite device ("3-mode mouse", address 8 in `battery_C_charging_2g`); the original app switches from the receiver (`PID_226F`) to the wired config collection (same MI_01 Col02 / usage `0xFF1C:0x0092`, endpoints `0x05`/`0x82`) and stops receiver `opAA`/`op1A`. Wired charging polls send `op1A` only (no `opAA`) every 10 s. | CONFIRMED live (`battery_C_charging_2g`) |
| Receiver timeout | 5000 ms per transfer (static mode 2) | GUESSED (static; no timeout occurred on the wire) |
| MI_02 | usage page `0xFFEF`, not used by the config protocol | GUESSED (static) |
| Timeouts / retries | mode 1: ~1000 ms per write/read, up to 3 attempts, 10 ms sleeps around transfer; accept reply only if `reply[3] == request[3]` | GUESSED (static) |

Receiver traffic is wire-confirmed for `opAA` + `op1A` battery polling
(`battery` command) and, from the 2026-12-26 receiver captures
`receiver_write_2g` / `receiver_keymap_2g`, for receiver configuration reads
and writes (`op03`, `op05`, `op06`, `op07`, `op09` in mode-2 chunks; see 5.6).
`m725-protocol`, `m725-device`, `m725-cli` and `m725-gui` implement those
captured mode-2 read chunks and receiver write recipes (as of 2026-12-26);
receiver writes use zero padding. Live replacement-app verification over the
receiver was completed on 2026-12-26 with explicit approval for every write
(see 5.6 and `captures/live-receiver-verification/`): settings writes read
back exact, key-map writes were acknowledged and took effect physically with
stale `op07` read-back (same as wired), and auto link selection chose wired
when both links were attached. `battery --link auto` and config commands
prefer the
wired collection when both are present, matching the original app, which
switches to wired as soon as the charging cable is plugged in. `opAA` is
receiver-only and is never sent on wired.

## 2. 64-byte report format

### 2.1 Request (host -> mouse, OUT `0x05`)

| Offset | Size | Field | Status |
|---|---:|---|---|
| 0 | 1 | report ID = `0x04` | CONFIRMED |
| 1-2 | 2 | checksum, u16 LE = `sum(bytes[3..63]) & 0xFFFF` | CONFIRMED |
| 3 | 1 | opcode | CONFIRMED |
| 4 | 1 | payload length for this packet (0..56) | CONFIRMED |
| 5-6 | 2 | offset, u16 LE: start of this chunk inside the logical block | CONFIRMED |
| 7 | 1 | `0x00` in every successful request | CONFIRMED |
| 8-63 | 56 | payload (valid bytes `8 .. 8+len-1`); unused bytes normally `0x00` | CONFIRMED |

Checksum:
- `checksum = sum of all request bytes 3..63, mod 0x10000`, including payload
  and any padding bytes actually present in the 64-byte report.
- Verified on all 237 OUT config requests of captures 01-08 and on all OUT
  config requests of the Phase 7 captures 09-39 (0 mismatches).
- Read requests carry a zero payload, so their checksum reduces to
  `opcode + length + offset_lo + offset_hi` (mod 65536).

Examples (first 8 bytes, rest zeros for empty requests):

| Meaning | Header bytes |
|---|---|
| `op01`, len 0, off 0 | `04 01 00 01 00 00 00 00` |
| `op02`, len 0, off 0 | `04 02 00 02 00 00 00 00` |
| `op03` read 34 B at 0 | `04 25 00 03 22 00 00 00` |
| `op05` read 1 B at 0 | `04 06 00 05 01 00 00 00` |
| `op05` read 56 B at 0 | `04 3D 00 05 38 00 00 00` |
| `op07` read 56 B at 0 | `04 3F 00 07 38 00 00 00` |
| `op06` write 56 B at 0 | `04 4F 09 06 38 00 00 00` (one captured payload) |
| `op09` write 56 B at 0 | `04 5D 02 09 38 00 00 00` (one captured payload) |
| `opAA` wake handshake, len 0, off 0 | `04 AA 00 AA 00 00 00 00` (receiver only; reply carries `FF` at byte 8 when awake) |
| `op1A` battery/status poll, len 2, off 0 | `04 1C 00 1A 02 00 00 00` |

### 2.2 Reply (mouse -> host, IN `0x82`)

| Offset | Size | Field | Status |
|---|---:|---|---|
| 0-7 | 8 | exact echo of request bytes 0..7 (including request checksum) | CONFIRMED |
| 8 .. 8+len-1 | len | reply data (chunk or block bytes) | CONFIRMED |
| remaining | - | `0x00` in all captured replies | CONFIRMED |

Important consequences:
- Every request is answered by exactly one 64-byte reply with the same
  `report ID / checksum / opcode / length / offset / byte 7` as the request
  (237/237 wired pairs and all 48/48 reply pairs in `battery_A_high_2g`
  checked, 0 checksum mismatches).
- Receiver `opAA` replies also echo the request header; byte 8 is `0xFF` when
  the wireless link is awake and `0x00` while it is asleep (CONFIRMED,
  `battery_A_high_2g` / `battery_A_wake_probe_2g`).
- A reply's bytes 1-2 are the **request's** checksum echoed back; they are not
  a checksum of the reply's own bytes 3..63. Do not validate reply checksum.
- Byte 7 was `0x00` in every captured reply (success). Static analysis says
  `0xFF` and `0xFE` at reply byte 7 indicate failure. **Failure statuses have
  not been observed live; treat `reply[7] != 0x00` as failure (GUESSED on the
  exact meaning, safe default).**
- Validate `reply[0] == 0x04`, `reply[3] == request[3]`,
  `reply[4] == request[4]`, `reply[5..6] == request[5..6]`; reject/retry
  otherwise. (`reply[3]` echo match is CONFIRMED and also cited in static.)

### 2.3 Padding quirk on write chunks

In the captured `op06` second chunk (`len=30`, `offset=56`) of the 86-byte
block, the app fills bytes 38..63 of the 64-byte report with stale/garbage
bytes (non-zero) even though `len=30`; those bytes are included in the
checksum and are echoed back in the reply. The mouse accepted these packets.
- Only bytes `8 .. 8+len-1` belong to the block payload.
- **UNKNOWN** whether the device checks or ignores bytes beyond `8+len-1`.
- When writing: put the real payload bytes at 8.., zero-fill the rest, and
  compute the checksum over the **entire** final 64 bytes (bytes 3..63) as
  always. Zero-fill was live-verified accepted for the 30-byte `op06` chunk
  on 2026-12-25 (exact read-back), even though the captured app's own packet
  carried non-zero padding.
- Live-verified over the receiver on 2026-12-26: the zero-padded final
  `op06 14@72` settings chunk (`04 76 00 06 0e 48 00 00` + 14 payload bytes +
  zeros, checksum `0x0076`; the captured app sent `04 7f ...` with stale `03`
  bytes at indices 22, 30, 31) was acknowledged and read back exactly (both
  the 1000 Hz and 500 Hz writes). Receiver key-map chunks are zero-padded in
  the captures and were accepted live as well.

## 3. Logical blocks and chunked transfer

| Block size | Purpose | Read opcode | Write opcode | Captured wired (mode 1) read chunks | Captured wired (mode 1) write chunks |
|---:|---|---|---|---|---|
| 34 B | descriptor / capability block | `0x03` | none captured | `34 @ 0` | - |
| 86 B | DPI, polling, sleep/debounce-ish tail | `0x05` | `0x06` | `1 @ 0`, `56 @ 0`, `30 @ 56` | `56 @ 0`, `30 @ 56` |
| 126 B | key map (42 x 3-byte records) | `0x07` | `0x09` | `56 @ 0`, `56 @ 56`, `14 @ 112` | `56 @ 0`, `56 @ 56`, `14 @ 112` |

Captured receiver (mode 2, PID `0x226F`) chunks (section 5.6):

| Block size | Read opcode | Captured receiver read chunks | Write opcode | Captured receiver write chunks |
|---:|---|---|---|---|
| 34 B | `0x03` | `24 @ 0`, `10 @ 24` | none captured | - |
| 86 B | `0x05` | `1 @ 0`, `24 @ 0`, `24 @ 24`, `24 @ 48`, `14 @ 72` | `0x06` | `24 @ 0`, `24 @ 24`, `24 @ 48`, `14 @ 72` |
| 126 B | `0x07` | `24 @ 0`, `24 @ 24`, `24 @ 48`, `24 @ 72`, `24 @ 96`, `6 @ 120` | `0x09` | `24 @ 0`, `24 @ 24`, `24 @ 48`, `24 @ 72`, `24 @ 96`, `6 @ 120` |

Chunk rules (CONFIRMED):
- Each chunk is one request/reply pair. `len` = bytes in this chunk, `offset` =
  byte offset inside the logical block.
- For writes, the reply echoes the request packet (header + payload).
- Chunks may cover the whole block or only part; maximum chunk payload is 56
  bytes in mode 1 (wired). The receiver (mode 2) uses 24-byte chunks, except
  the captured `1@0` settings probe and final tails (`10@24` descriptor,
  `14@72` settings, `6@120` key map). Receiver writes use the captured mode-2
  chunk shapes above; the key-map write is preceded by two `op03` descriptor
  preludes (`24@0` + `10@24`), each surrounded by `opAA` handshakes.
- Mimic the captured chunk shapes when talking to the mouse; do not assume
  arbitrary chunking is accepted (only the shapes listed above were tested).
- Receiver writes using the zero-padded mode-2 chunks above were live-verified
  on 2026-12-26: settings writes read back exact, key-map writes were
  acknowledged and took effect physically (see 5.6).

### 3.1 Transaction recipes (CONFIRMED on the wire)

Read all settings (what the app does on page load / start):

```
-> op01 (len 0, off 0)                      ; begin
-> op03 read  34 @ 0                        ; 34-byte block
-> op07 read  56 @ 0, 56 @ 56, 14 @ 112     ; 126-byte key map
-> op02 (len 0, off 0)                      ; end
-> op05 read  1 @ 0, 56 @ 0, 30 @ 56        ; 86-byte settings block
```

(The 1-byte `op05 @ 0` read returns just byte 0 = `0x00`; the following
56@0 and 30@56 reads give the full block. No trailing `op02` was sent after
the `op05` reads in the captured page refresh.)

Write the 86-byte settings block (DPI value, active preset, polling rate,
preset enable/disable - all use this same write):

```
-> op01
-> op06 write 56 @ 0    (block[0..55])
-> op06 write 30 @ 56   (block[56..85])
-> op02
```

Write the 126-byte key map (captured button remap; the app also reads `op03`
twice first, but the write part is):

```
-> op03 read 34 @ 0                         ; the app does this twice before edit
-> op01
-> op09 write 56 @ 0    (block[0..55])
-> op09 write 56 @ 56   (block[56..111])
-> op09 write 14 @ 112  (block[112..125])
-> op02
```

Battery/status poll (app sends this while running, roughly every 10 s when idle):

```
Wired (captures 01-39):
-> op1A len 2 off 0, payload 00 00
<- reply data[0..1] (observed 63 01, 64 01, 64 02)

2.4 GHz receiver (battery_A_high_2g):
-> opAA len 0 off 0 (wake handshake; reply byte 8 = FF when awake)
-> op1A len 2 off 0, payload 00 00
<- reply data[0..1] (observed 61 00 -> battery 97%, not charging)
```

The app also sends `opAA` every ~3 s while idle on the receiver even between
polls; every `op1A` poll is immediately preceded by `opAA`. On wired no `opAA`
was ever seen. See 5.4 for the reply fields.

## 4. Opcode reference

| Op | Live evidence | Meaning / use | Status |
|---:|---|---|---|
| `0x01` | CONFIRMED, len 0, eased reply | begin / query before a sequence | CONFIRMED opcode; exact semantic role GUESSED as "begin" |
| `0x02` | CONFIRMED, len 0 | end / commit after a sequence | CONFIRMED opcode; exact semantic role GUESSED as "end" |
| `0x03` | CONFIRMED, read 34 B @ 0 | read 34-byte block | CONFIRMED |
| `0x04` | not seen live | static: write 34-byte block @ 0, single packet | GUESSED; do not send |
| `0x05` | CONFIRMED, read chunks | read 86-byte block | CONFIRMED |
| `0x06` | CONFIRMED, write chunks | write 86-byte block | CONFIRMED |
| `0x07` | CONFIRMED, read chunks | read 126-byte key map | CONFIRMED |
| `0x09` | CONFIRMED, write chunks | write 126-byte key map | CONFIRMED |
| `0x1A` | CONFIRMED, len 2, off 0 (wired + receiver) | battery/status poll; reply 2 bytes at 8: `[0]` battery %, `[1]` power state (0 not charging, 1 charging, 2 fully charged) | request/length/reply layout CONFIRMED; percent and state 0 CONFIRMED vs live UI; states 1/2 wire values CONFIRMED, UI icon meaning static (see 5.4) |
| `0x15` | CONFIRMED: `28_btn_macro` wired 38 B @0 in one packet; `m01`-`m09` receiver 2026-12-27, 24-byte chunks; reply echoes each chunk | uploads the whole stored macro list (payload layout fully decoded in 5.5) | opcode/payload layout/reply CONFIRMED; implemented in protocol/device/CLI/GUI (5.5; wired >56 B and empty list refused) |
| `0x0A`, `0x0B`, `0x12`, `0x17`, `0x1B`, `0x1C` | not seen live | static: other read/write helpers (macro/shoot family) | GUESSED; do not send |
| `0xAA` | CONFIRMED, len 0, off 0 (receiver captures) | receiver wake/handshake; reply header echo + byte 8 = `0xFF` awake / `0x00` asleep | CONFIRMED on receiver only; used by receiver config reads/writes and battery polling; never seen on wired |

The separate 17-byte `HidD_SetOutputReport` path from static analysis was never
seen in any capture; out of scope.

## 5. Data block layouts

### 5.1 86-byte settings block (`op05` read / `op06` write)

Captured **read** baseline at first app launch (`01_app_launch`, reply to
`op05` read chunks `1@0 + 56@0 + 30@56`; frames 14503/14539):

```
offset 00: 00 01 04 02 00 01 00 FF 00 00 00 02 02 00 01 00
offset 16: 07 07 90 01 FF 00 00 01 00 0F 0F 20 03 00 00 FF
offset 32: 01 00 1F 1F 40 06 00 FF 00 01 00 2F 2F 80 0C 00
offset 48: FF FF 01 00 4F 4F 00 19 FF 00 FF 00 00 00 00 00
offset 64: 00 00 00 00 00 00 00 00 00 00 00 00 00 03 0A 03
offset 80: 0A 01 00 00 00 00
```

**Tail bytes 61-62 and 70-71 (CONFIRMED writable state; meaning UNKNOWN):**
- In Phase 3, the launch `op05` read (`01_app_launch`) returned `00 00` at
  bytes 61-62 and 70-71, while every captured `op06` write (captures 02-07)
  carried `03 03` at both pairs. After the Phase 5 live writes that used
  `03 03`, the Phase 7 launch read (`09_baseline_launch`, read chunks
  1@0 + 56@0 + 30@56, completed at frame 9763) returns `03 03` there too, and
  the whole 86-byte block equals `captures/live-backup-2026-12-25.txt`:

```
offset 00: 00 01 04 02 00 01 00 FF 00 00 00 02 02 00 01 00
offset 16: 07 07 90 01 FF 00 00 01 00 0E 0E 20 03 00 00 FF
offset 32: 01 00 1F 1F 40 06 00 FF 00 01 00 2F 2F 80 0C 00
offset 48: FF FF 01 00 50 50 00 19 FF 00 FF 00 00 03 03 00
offset 64: 00 00 00 00 00 00 03 03 00 00 00 00 00 03 0A 03
offset 80: 0A 01 00 00 00 00
```

- All Phase 7 writes (`10`-`21`) keep `03 03` at 61-62 and 70-71 whatever the
  user changes; each write block differs from the Phase 7 read block only in
  the intended bytes.
- Therefore bytes 61-62 and 70-71 are device state that persists once written;
  the `03 03` values are not explained. Every observed original-app write
  used `03 03` there, even when the launch read still returned `00 00`
  (Phase 3). The existing settings write template (`write_bytes`) applies
  `03 03` at those four offsets and matches every observed app write; after a
  write the read-back also returns `03 03`, so on the current baseline a pure
  read-modify-write and the template agree. Keep all other unknown bytes
  verbatim from the read block.

Interpretation:

**Header, bytes 0..13:**

| Offset | Observed | Meaning | Status |
|---:|---|---|---|
| 0 | `00` | constant in all captures | UNKNOWN |
| 1 | `01` | constant | UNKNOWN |
| 2 | `04` | constant | UNKNOWN |
| 3 | `02` | constant | UNKNOWN |
| 4 | `00` | constant | UNKNOWN |
| 5 | `01` | constant | UNKNOWN |
| 6 | `00` | constant | UNKNOWN |
| 7 | `FF` | constant | UNKNOWN |
| 8-10 | `00 00 00` | constant | UNKNOWN |
| 11 | `00`..`03` | polling rate: `00` = 125 Hz, `01` = 250 Hz, `02` = 500 Hz, `03` = 1000 Hz | CONFIRMED (`04_polling`, `10`-`12`); no other codes observed |
| 12 | `00`..`04` | active DPI preset, 0-based (0 = Dpi1 ... 4 = Dpi5) | CONFIRMED (`02`, `05`) |
| 13 | `00` | constant | UNKNOWN |

**Five DPI preset records, 9 bytes each, starting at offset 14:**

Record index `i = 0..4` (Dpi1..Dpi5) starts at `abs = 14 + 9*i`.

| Rel. off | Size | Field | Status |
|---|---:|---|---|
| 0 | 1 | enabled: `01` = enabled, `00` = disabled | CONFIRMED: Dpi1 abs 14, Dpi2 abs 23, Dpi3 abs 32, Dpi4 abs 41, Dpi5 abs 50 |
| 1 | 1 | `00` constant | observed |
| 2-3 | 2 | DPI value, u16 LE, encoded (see formula below) | CONFIRMED position and values |
| 4-5 | 2 | second DPI value, u16 LE (400/800/1600/3200/6400 at launch) | CONFIRMED position/values; meaning UNKNOWN (likely Y axis; UI edit did not change it) |
| 6 | 1 | R | CONFIRMED (fixed LED colour per preset) |
| 7 | 1 | G | CONFIRMED |
| 8 | 1 | B | CONFIRMED |

Preset enable flags absolute offsets: Dpi1 = 14, Dpi2 = 23, Dpi3 = 32,
Dpi4 = 41, Dpi5 = 50 (`01` enabled / `00` disabled).

Observed preset table at first launch (LED colours are fixed in this UI):

| Preset | Enable abs | DPI u16 LE | k = DPI/50 - 1 | UI DPI | 2nd u16 | RGB |
|---:|---:|---|---:|---:|---|---|
| Dpi1 | 14 | `07 07` | 7 | 400 | 400 | FF 00 00 red |
| Dpi2 | 23 | `0F 0F` | 15 | 800 | 800 | 00 00 FF blue |
| Dpi3 | 32 | `1F 1F` | 31 | 1600 | 1600 | 00 FF 00 green |
| Dpi4 | 41 | `2F 2F` | 47 | 2400 | 3200 | 00 FF FF cyan |
| Dpi5 | 50 | `4F 4F` | 79 | 4000 | 6400 | FF 00 FF purple |

DPI encoding (the "DPI u16 LE" field is stored little-endian, so the two bytes
on the wire are equal: `k k`):

- `encoded_u16 = 0x0101 * (DPI/50 - 1) = 257 * (DPI/50 - 1)` for DPI
  multiples of 50.
- Inverse: `k = encoded_u16 / 257` (both bytes equal `k`), `DPI = 50 * (k + 1)`.
- Confirmed values: 400 -> 1799 (`07 07`), 750 -> 3598 (`0E 0E`),
  800 -> 3855 (`0F 0F`), 1200 -> 5911 (`17 17`), 1600 -> 7967 (`1F 1F`),
  2000 -> 10023 (`27 27`), 2400 -> 12079 (`2F 2F`), 4000 -> 20303 (`4F 4F`),
  4050 -> 20560 (`50 50`).
- The UI edit (1600 -> 1200 -> 2000 -> 1600) changed only this first u16
  (`1F1F -> 1717 -> 2727 -> 1F1F`); the second u16 (`40 06` = 1600) stayed
  unchanged. JSON calls the first field `StageDPIX` and the second
  `StageDPIY`; the second field's actual semantics are UNKNOWN.
- For non-multiples of 50, the formula's behaviour is UNVERIFIED (all captured
  values were multiples of 50). Restrict writes to multiples of 50 until a
  capture shows otherwise.
- The `k` values in the table imply UI 400/800/1600/2400/4000 at first launch
  (the later UI screenshot showed Dpi2=750 after the user changed it; presets 4/5 stayed 2400/4000), not 3200/6400.

**Tail, bytes 59..85 (27 bytes):**

Phase 7 launch **read** tail (`09_baseline_launch`, bytes 59..85):
`00 00 03 03 00 00 00 00 00 00 00 03 03 00 00 00 00 00 03 0A 03 0A 01 00 00 00 00`
(equals `captures/live-backup-2026-12-25.txt`; the Phase 3 launch read differed
only in `00 00` at bytes 61-62 and 70-71 - see above).

All Phase 7 **write** tails (bytes 59..85, `10`-`21`):
`00 00 03 03 00 00 00 00 00 00 00 03 03 00 00 00 00 00 03 0A 03 0A 01 00 00 00 00`
(identical to the Phase 7 read tail except the fields changed below).

Confirmed fields (bytes 59..76 and 82..85 stayed unchanged in every capture):

| Abs bytes | Field | Encoding | Observed values | Status |
|---:|---|---|---|---|
| 77 | Bluetooth Level 1 sleep | minutes, u8 | `03`=3, `05`=5, `0A`=10, `0F`=15 | CONFIRMED (`09`, `17`, `18`, `21`) |
| 78 | Bluetooth Level 2 sleep | minutes, u8 | `0A`=10, `0F`=15, `1E`=30 | CONFIRMED (`09`, `18`, `21`) |
| 79 | 2.4G Level 1 sleep | minutes, u8 | `03`=3, `05`=5 | CONFIRMED (`09`, `19`, `21`) |
| 80 | 2.4G Level 2 sleep | minutes, u8 | `0A`=10, `0F`=15 | CONFIRMED (`09`, `20`, `21`) |
| 81 | Debounce | code: `00`=6 ms, `01`=8 ms, `02`=12 ms | all three | CONFIRMED (`13`-`16`) |

- The default sequence `03 0A 03 0A 01` therefore means BT L1 = 3 min, BT L2 =
  10 min, 2.4G L1 = 3 min, 2.4G L2 = 10 min, debounce = 8 ms. The JSON names
  `ble_sleep1`, `ble_sleep2`, `device_sleep1`, `device_sleep2`,
  `key_debounce_time` line up with bytes 77..81 in that order.
- Original UI option lists (static, `Skin/XML/DeviceXml/mousedevice.xml`):
  BT L1 and 2.4G L1: 1, 2, 3, 5, 10, 15 min; BT L2 and 2.4G L2: 1, 2, 3, 5,
  10, 15, 30 min; Debounce: 6, 8, 12 ms. The direct minute value was observed
  for 3, 5, 10, 15 (byte 78 also 30); 1 and 2 min follow the same direct
  encoding but were not captured individually.
- Each sleep/debounce UI change wrote `op01`, `op06` 56@0, `op06` 30@56, `op02`
  (no `op05` read first) and changed only that one byte. When several UI
  values were changed in quick succession the app sent one write per change
  (see `17`, `18`).
- Post-write `op05` read-back was not captured in this session; the restores
  produced write blocks byte-identical to the baseline template (`12`, `16`,
  `21`).
- Meaning of `03 03` at 61-62 and 70-71, and of bytes 59..76 and 82..85,
  remains UNKNOWN (never varied by UI changes in any capture). Bytes 59..60,
  63..69, 72..76 and 82..85 preserve verbatim from the read block; 61-62 and
  70-71 follow the captured write template `03 03` (see above).

Write workflow for the 86-byte block:
1. `op05` read all chunks (or reuse a just-read block).
2. Modify only the intended confirmed fields; copy all other bytes verbatim
   (including 61-62, 70-71, 59..76 and 82..85).
3. `op01`, `op06` write `56@0`, `op06` write `30@56`, `op02`.
4. Read back (`op05`) and compare if verification is wanted.

### 5.2 126-byte key-map block (`op07` read / `op09` write)

Layout: 42 records x 3 bytes = 126 bytes. Record `i` is at bytes `3*i .. 3*i+2`.

- Code encoding on the wire: 3 bytes `b0 b1 b2`; interpreted as
  `code = b0<<16 | b1<<8 | b2` (big-endian-looking on the wire).
  Examples: `10 01 00` = `0x100100`; `13 03 00` = `0x130300`;
  `10 10 00` = `0x101000`.
- The JSON `KeyList[i].Assignment` uses the same numeric codes in hex
  (`0x100100`, `0x130300`, `0x101000`, ...).

Baseline at launch / restored state (records 0..7; records 8..41 are `00 00 00`):

| Record | Bytes | Code | Meaning | Status |
|---:|---|---|---|---|
| 0 | `10 01 00` | `0x100100` | Left click | CONFIRMED (record 0 = left; user assigned left click to record 3 and wire wrote this same code) |
| 1 | `10 04 00` | `0x100400` | Middle click | CONFIRMED live 2026-12-25 (written to record 3; opened a hovered link in a new tab) |
| 2 | `10 02 00` | `0x100200` | Right click | CONFIRMED live 2026-12-25 (written to record 3; opened a context menu) |
| 3 | `10 10 00` | `0x101000` | Browser Forward side button | CONFIRMED by user (the side button that goes forward in a browser) |
| 4 | `10 08 00` | `0x100800` | Browser Back side button | CONFIRMED live 2026-12-25 (written to record 3; browser navigated back one page) |
| 5 | `13 03 00` | `0x130300` | DPI Cycle | CONFIRMED (user assigned "DPI Cycle" to record 3; wire wrote `13 03 00`) |
| 6 | `A0 30 00` | `0xA03000` | UNKNOWN | UNKNOWN |
| 7 | `A0 31 00` | `0xA03100` | UNKNOWN | UNKNOWN |
| 8..41 | `00 00 00` | `0` | empty / unused | observed |

Button remap capture (`08_button_map`) wrote only record 3:

```
original (Forward) -> 10 10 00  = 0x101000  (CONFIRMED Browser Forward)
DPI Cycle          -> 13 03 00  = 0x130300  (CONFIRMED DPI Cycle)
Left click         -> 10 01 00  = 0x100100  (CONFIRMED Left click)
original           -> 10 10 00  = 0x101000
```

**Phase 7 button-category codes (record 3, bytes 9-11; all CONFIRMED on the wire)**

Every button edit in captures `22`-`39` used the same recipe: `op03` read
34 B @0 twice, `op01`, `op09` write 126 B (56@0, 56@56, 14@112), `op02`; only
record 3 changed (`10 10 00` = Forward at the start, restored to `10 10 00` at
the end of `30` and `39`). Restoring Forward produced a block byte-identical
to the baseline. No `op07` read was sent before these writes.

| Category | Bytes | Code | Meaning | Status |
|---|---|---:|---|---|
| Mouse / DPI | `13 01 00` | `0x130100` | DPI + | Original app multimedia/default tables (`0x2D062C`); not captured (Experimental) |
| Mouse / DPI | `13 02 00` | `0x130200` | DPI - | Original app multimedia/default tables (`0x2D062C`); not captured (Experimental) |
| Fire key | `14 32 02` | `0x143202` | default: interval 50 ms, key count 2 | CONFIRMED (`22`) |
| Fire key | `14 0A 03` | `0x140A03` | interval 10 ms, key count 3 | CONFIRMED (`31`) |
| Standard keyboard | `20 00 04` | `0x200004` | no modifier, A | CONFIRMED (`23`) |
| Standard keyboard | `20 01 05` | `0x200105` | Ctrl + B | CONFIRMED (`32`) |
| Standard keyboard | `20 02 05` | `0x200205` | Shift + B | CONFIRMED (`33`) |
| Standard keyboard | `20 04 05` | `0x200405` | Alt + B | CONFIRMED (`34`) |
| Multimedia | `30 83 01` | `0x308301` | Open Player (Consumer usage `0x0183`) | Original app table (`0x2D062C`); not captured (Experimental) |
| Multimedia | `30 CD 00` | `0x30CD00` | Play/Pause (Consumer usage `0x00CD`) | CONFIRMED (`24`) |
| Multimedia | `30 B7 00` | `0x30B700` | Stop (Consumer usage `0x00B7`) | Original app table; not captured (Experimental) |
| Multimedia | `30 B6 00` | `0x30B600` | Pre Track (Consumer usage `0x00B6`) | Original app table; not captured (Experimental) |
| Multimedia | `30 B5 00` | `0x30B500` | Next Track (Consumer usage `0x00B5`) | Original app table; not captured (Experimental) |
| Multimedia | `30 EA 00` | `0x30EA00` | Volume - (Consumer usage `0x00EA`) | Original app table; not captured (Experimental) |
| Multimedia | `30 E9 00` | `0x30E900` | Volume + (Consumer usage `0x00E9`) | CONFIRMED (`35`) |
| Multimedia | `30 E2 00` | `0x30E200` | Mute (Consumer usage `0x00E2`) | Original app table; not captured (Experimental) |
| Multimedia | `30 23 02` | `0x302302` | WWW Home (Consumer usage `0x0223`) | Original app table; not captured (Experimental) |
| Multimedia | `30 27 02` | `0x302702` | WWW Refresh (Consumer usage `0x0227`) | Original app table; not captured (Experimental) |
| Multimedia | `30 26 02` | `0x302602` | WWW Stop (Consumer usage `0x0226`) | Original app table; not captured (Experimental) |
| Multimedia | `30 24 02` | `0x302402` | WWW Back (Consumer usage `0x0224`) | Original app table; not captured (Experimental) |
| Multimedia | `30 25 02` | `0x302502` | WWW Forward (Consumer usage `0x0225`) | Original app table; not captured (Experimental) |
| Multimedia | `30 2A 02` | `0x302A02` | WWW Favorites (Consumer usage `0x022A`) | Original app table; not captured (Experimental) |
| Multimedia | `30 21 02` | `0x302102` | WWW Search (Consumer usage `0x0221`) | Original app table; not captured (Experimental) |
| Multimedia | `30 94 01` | `0x309401` | My Computer (Consumer usage `0x0194`) | Original app table; not captured (Experimental) |
| Multimedia | `30 92 01` | `0x309201` | Calculator (Consumer usage `0x0192`) | Original app table; not captured (Experimental) |
| Multimedia | `30 8A 01` | `0x308A01` | Email (Consumer usage `0x018A`) | Original app table; not captured (Experimental) |
| System Function | `40 01 00` | `0x400100` | Sleep | CONFIRMED (`36`) |
| System Function | `40 02 00` | `0x400200` | Wake Up | CONFIRMED (`25`) |
| System Function | `40 04 00` | `0x400400` | Power | CONFIRMED (`37`) |
| Office key | `20 10 12` | `0x201012` | Open (Ctrl+O-style, usage O) | Original app table (`0x2D0338`); not captured |
| Office key | `20 10 11` | `0x201011` | New (Ctrl+N-style, usage N) | Original app table; not captured |
| Office key | `20 10 1D` | `0x20101D` | Undo (Ctrl+Z-style, usage Z) | CONFIRMED (`38`) |
| Office key | `20 10 16` | `0x201016` | Save (Ctrl+S-style, usage S) | Original app table; not captured |
| Office key | `20 10 06` | `0x201006` | Copy (Ctrl+C-style, usage C) | CONFIRMED (`29`) |
| Office key | `20 10 1B` | `0x20101B` | Cut (Ctrl+X-style, usage X) | Original app table; not captured |
| Office key | `20 10 19` | `0x201019` | Paste (Ctrl+V-style, usage V) | Original app table; not captured |
| Office key | `20 10 09` | `0x201009` | Find (Ctrl+F-style, usage F) | Original app table; not captured |
| Office key | `20 10 04` | `0x201004` | Select All (Ctrl+A-style, usage A) | Original app table; not captured |
| Office key | `20 10 2D` | `0x20102D` | Zoom Out (Ctrl+-style, usage Minus) | Original app table; not captured |
| Office key | `20 10 2E` | `0x20102E` | Zoom In (Ctrl+= style, usage Equal) | Original app table; not captured |
| Macro Function | `70 II MM` / `71 II NN` | `0x700000`.. | macro list index `II`, release mode `MM` or repeat count `NN` (see 5.5) | All 5 release modes CONFIRMED (`28`, `m02`, `m04`-`m06c`); the app first sends `op15` (see 5.5); implemented (`macro:<index>:<mode>[:<rate>]` in CLI; Macro group on the GUI Buttons page) |

Layout notes:
- **Fire:** `0x14`, interval ms (byte 1, 1..255), key count (byte 2, 1..255).
  Captured 50 ms / 2 keys (defaults) and 10 ms / 3 keys.
- **Standard keyboard:** `0x20`, modifier bitmask (byte 1), USB HID Keyboard
  usage (byte 2). Modifier bits observed: Ctrl = `0x01`, Shift = `0x02`,
  Alt = `0x04`. Win (`0x08`, expected from the pattern) was not captured.
  Usages confirmed: A = `0x04`, B = `0x05`; other keys are assumed to follow
  the standard USB HID usage table (UNVERIFIED beyond A/B).
  The curated key list is 106 keys: every non-modifier record of the original
  app's keyboard table at file offset `0x2D0380` (114 records = 8 modifier-only
  records, which are not encodable/preserved verbatim, plus 106 key usages):
  letters, digits, editing and punctuation, F1-F24, navigation, number pad
  (`num-*`), and international/extra keys; see `KEYBOARD_KEYS` in
  `crates/m725-protocol/src/keymap.rs`. Keys beyond A/B are Experimental in the
  protocol/CLI; the original table's placeholder labels were replaced with
  standard USB HID names.
- **Multimedia:** `0x30`, then a u16 LE USB HID Consumer-page usage: Play/Pause
  `0x00CD` -> `CD 00`, Volume + `0x00E9` -> `E9 00`. The other 16 entries in
  the original app's 18-entry multimedia table (`0x2D062C`) decode/encode by
  the same `30 UU LL` rule (Open Player, Stop, Pre/Next Track, Volume -, Mute,
  web shortcuts, My Computer, Calculator, Email; codes listed above and in
  `FixedAction`). Only Play/Pause and Volume + were captured; the other 16 are
  Experimental in the protocol/CLI until verified.
- **System Function:** `0x40`, then a 16-bit subcode LE: Sleep `0x0001`,
  Wake Up `0x0002`, Power `0x0004` (bytes `01 00`, `02 00`, `04 00`). All three
  captured.
- **Office:** `0x20`, modifier byte `0x10`, USB HID usage of the shortcut key
  (Copy `0x06` = C, Undo `0x1D` = Z). The `0x10` byte differs from the
  keyboard category's Ctrl bit `0x01`; it behaves as an Office-category marker.
  The original app's own 11-entry Office table at file offset `0x2D0338` gives
  the full dropdown order used by the GUI: Open `0x12`, New `0x11`, Undo
  `0x1D`, Save `0x16`, Copy `0x06`, Cut `0x1B`, Paste `0x19`, Find `0x09`,
  Select All `0x04`, Zoom Out `0x2D`, Zoom In `0x2E`. Only Copy and Undo were
  captured on the wire (confirmed); the other nine come from that table and
  have not been captured or live-tested on this mouse (Experimental in the
  protocol/CLI).
- **Macro Function:** `70 II MM` / `71 II NN` - `II` = 0-based index in the
  uploaded macro list, `MM` = release mode (`00` Regular, `01` Release Stop,
  `02` Press Down, `03` Release Immediately) and `NN` = repeat count 1..255
  for `71` (`Stop after the specified number of times`, e.g. `71 00 03` =
  macro_1 repeated 3 times). The app first uploads the full stored macro list
  with `op15` (see 5.5). All five release modes are captured; macro records
  are written by the CLI (`keymap set --code macro:...`) and by the GUI
  Macro group / Macros page, which upload the matching macro list first.
  Unsupported `70`/`71` shapes (anything not matching the five decoded
  modes) are still read/preserved only.
- DPI + `13 01 00` (`0x130100`) and DPI - `13 02 00` (`0x130200`) follow the
  same `0x13` mouse/DPI category as DPI Cycle (`13 03 00`, confirmed). They
  come from the original app's multimedia/default tables and built-in data
  (not wire-captured on this mouse) and are Experimental in the protocol/CLI.
- Still unconfirmed / UNKNOWN: `0xA03000`, `0xA03100` (factory records 6 and
  7), `0x169001`, `0xA00000`, `0xA01B00` and any code not listed in this
  table. Any `14 II NN` record decodes as Fire (non-zero interval and key
  count; e.g. `0x147802` = 120 ms / 2 keys) - only the captured 10/50 ms and
  2/3-key pairs have been observed on this mouse. Records 8..41 were zero in
  every capture.

Write workflow:
1. Read the current keymap if a source block is needed (`op07` read 56@0,
   56@56, 14@112; Phase 7 button edits skipped this and wrote a block built
   from the app's own state - either source is unverified for read-back, see
   live note below).
2. Replace only the 3 bytes of the target record; preserve all else.
3. `op03` read 34@0 twice (the captured app always does this before a
   key-map edit), `op01`, `op09` write 56@0, 56@56, 14@112, `op02`.

Live note (2026-12-25): after an `op09` write the mouse applies the new
mapping (confirmed by physically pressing the remapped side button) and keeps
it across a USB reconnect, but an `op07` read afterwards keeps returning the
pre-write block, even from a fresh process after reconnecting. So `op07`
read-back cannot verify a key-map write; the echoed `op09` replies confirm
the device received the packets, and a physical press check is the only
observed way to confirm the mapping took effect.

Live note (2026-12-26, receiver): the 2.4 GHz receiver (PID `0x226F`) shows the
same stale `op07` read-back quirk. After a receiver `op09` write remapped
record 3 from Forward to Left click, all 17 packets were echoed; an `op07`
read still returned the pre-write block, while physically pressing the
Forward side button performed a left click. After the approved restore write
(record 3 = Forward), read-back showed Forward and the side button no longer
left-clicked (`captures/live-receiver-verification/keymap-*.log`).

### 5.3 34-byte block (`op03` read only in captures)

Reply payload at offset 8 (34 bytes), identical in `01_app_launch` and
`08_button_map`:

```
AA 55 00 00 20 2A 18 03 01 25 89 26 95 00 E4 00
00 05 00 00 00 00 00 00 00 00 00 00 00 00 00 00
00 00
```

- First two bytes `AA 55` = u16 LE `0x55AA` (magic; static code checks it).
- Never written in our captures (`op04` unobserved).
- Field meanings: UNKNOWN. Treat as opaque/read-only in Phase 5.

### 5.4 `0x1A` poll

- Request: `opcode 0x1A`, `len=2`, `offset=0`, payload `00 00`; full header
  `04 1C 00 1A 02 00 00 00`.
- Reply: header echo; 2 data bytes at reply[8..9].
- Observed reply data (both bytes at reply[8..9]):
  - Wired captures 01-39: `01_app_launch` `63 01` (99%, state 1) then
    `64 01` (100%, state 1, 4x); `02_dpi_active_stage` `64 01` (8x) then
    `64 02` (100%, state 2, 11x); all later captures `64 02`.
  - 2.4 GHz receiver `battery_A_high_2g`: `61 00` (97%, state 0) at frames
    79, 99, 121, 145, 165, 1499; `battery_C_charging_2g` before the cable was
    plugged: `60 00` (96%, state 0) x5.
  - Charging capture `battery_C_charging_2g` after plugging the charging
    cable (app switched to wired `PID_226E`): `60 01` (96%, state 1) x2,
    then `60 02` (96%, state 2) x4, then `64 02` (100%, state 2) x1.
  - Replug capture `battery_D_wired_charging`: `64 02` (100%, state 2) x6
    before unplugging the charging cable; after replugging, the new wired
    device (address 9) returned `61 01` (97%, state 1) x3 at 20:34:10,
    20:34:20 and 20:34:30 while the original app displayed **97% with the
    blue lightning-bolt battery icon**.
- Timing: about every 10 s while idle (e.g. 0.00, 10.03, 20.07, 30.09, ...
  s); intervals were longer in `01_app_launch` while the user was moving the
  mouse/using the app (e.g. 85.87 -> 103.34 s). On the receiver the app
  interleaves `opAA` handshakes every ~3 s and sends one immediately before
  each `op1A` poll (receiver polls at 0.731, 10.792, 20.869, 30.946, 41.003,
  51.064 s in `battery_A_high_2g`).
- Reply data meaning: **battery percentage + charging/power state**.
  The original app shows the status by icon only (no status words):

| Reply data byte | Meaning | Status |
|---|---|---|
| `[0]` (reply[8]) | battery percentage, direct 0..100: `0x60` -> 96%, `0x61` -> 97%, `0x63` -> 99%, `0x64` -> 100% | CONFIRMED (`battery_A_high_2g`: `61 00` -> 97%; `battery_C_charging_2g`: `60 00` -> 96%, `60 01`/`60 02` -> 96%, `64 02` -> 100%; wired `01_app_launch` -> 99 then 100) |
| `[1]` (reply[9]) | power state: `0` = not charging (on battery), `1` = charging (`powering.png`, blue lightning bolt), `2` = charge complete / fully charged (`power.png`, filled battery, no bolt) | state `0` CONFIRMED live vs receiver UI (96%/97%, Wi-Fi arcs, no bolt, `battery_A_high_2g` / `battery_C_charging_2g` before plug-in); state `1` CONFIRMED live (`battery_D_wired_charging`: `61 01` x3 at 20:34:10/20/30 and screenshot at 20:34:12 shows 97% with the blue lightning-bolt battery icon, no Wi-Fi arcs; earlier `60 01` in `battery_C_charging_2g` and `63 01`/`64 01` in wired captures); state `2` CONFIRMED live (`battery_C_charging_2g`: `60 02` x4 at 96% then `64 02` at 100%, screenshot at 100% shows filled battery with no bolt and no Wi-Fi arcs); note state 2 occurred at 96% for ~40 s before the poll returned 100% |

### 5.4.1 Battery reply and receiver handshake - wire-confirmed details

Captured on 2.4 GHz receiver in `captures/battery/battery_A_high_2g.pcap`
(2026-12-26, original app showed 97%, Wi-Fi logo, no charging bolt at
19:56:40, 19:56:56 and 19:57:28):

- Request: `04 1C 00 1A 02 00 00 00` + 56 zero bytes (`op1A`, len 2, offset
  0; checksum `0x001C` = `0x1A + 0x02`). Exactly the same request as wired.
- Reply: `04 1C 00 1A 02 00 00 00 | 61 00` + zeros (header echo, payload[0] =
  `0x61` = 97, payload[1] = `0x00`).
- Receiver handshake immediately before each poll: request
  `04 AA 00 AA 00 00 00 00` + 56 zero bytes; reply header echo + `FF` at
  byte 8 (payload[0]). While the mouse/receiver was asleep (first launch,
  `battery_A_wake_probe_2g.pcap`), the handshake reply carried `00` at byte 8
  and the app retried every ~5 s until it became `FF` after ~20 s; only then
  did the app send its init reads and battery poll. Every reply pair in
  `battery_A_high_2g` echoed the request header with 0 malformed pairs.
- Poll cadence: every ~10.1 s while the app is open; `opAA` handshake every
  ~3 s in between.

Static-code cross-check (Ghidra, original exe SHA256 `856B6AB6...0AA6C`):

- `FUN_00484860(payload, len, offset)` builds the `op1A` request with
  `len = param_2`, `offset = param_3`, zero payload, checksum
  `sum(bytes[3..63])`; calls `FUN_004815f0` to transfer it; rejects reply
  byte 7 = `0xFF`/`0xFE`; copies `reply[8..8+len]` into the caller's buffer.
- `FUN_00484a50` builds/sends the `0xAA` handshake and returns true only if
  reply byte 7 is not `0xFF`/`0xFE` and reply[8] == `0xFF`, matching the
  capture.
- `FUN_004ac5b0` (AA handshake + `op1A` len 2) is the call shape matching the
  observed traffic; it copies 6 bytes into the UI buffer, so bytes 2..5 stay
  zero, then overwrites byte 3 with `1` (wireless logo flag). `FUN_00499ce0`
  (handshake + len 6) and `FUN_0048f5c0` (len 6, no handshake) exist in the
  binary but no len-6 request appeared in any wired or receiver capture; do
  not send len 6 (unobserved on this device).
- `FUN_0043e830` (`CMpDevicePowerUI` update, decompiled) for the 6-byte buffer:
  - `buffer[0]`: `device_power_value` text = `sprintf("%d%s", buffer[0], "%")`
    -> e.g. 97 -> `97%`; `device_Power_progress` value = `100 - buffer[0]`
    (the progress bar is drawn inside the battery icon; text match is
    CONFIRMED by the screenshot, bar formula is static only).
  - `buffer[1]`: `device_power_status` image: `0` -> `file='power/powered.png'`,
    `1` -> `file='power/powering.png'`, `2` -> `file='power/power.png'`; other
    values leave the icon unchanged.
  - `buffer[3]`: if non-zero, shows `device_wuxian_logo` (the Wi-Fi arcs in the
    screenshot) when page mode is 2; the caller sets it to `1` when its
    wireless flag is set. If zero, hides the logo.
  - `buffer[4]`: passed as wParam of `SendMessageW(hwnd, 0xD01, byte, 0)`
    (meaning UNKNOWN, not observed changing).
  - `buffer[5]`: charging-device type in page mode 3: 0 none, 1 iPhone,
    2 Samsung, 3 other (phone/dock mode; not relevant to the mouse battery
    readout, GUESSED/static).
- Live CLI parity (2026-12-26): `m725-cli battery --link receiver` sent the
  captured `opAA` then `op1A` and printed `96%` / `not charging`; the original
  app over the same receiver showed 96% with no charging bolt
  (`captures/battery/battery_E_parity_2g_96pct.png`).

### 5.4.2 Charging capture (`battery_C_charging_2g`, 2026-12-26)

`captures/battery/battery_C_charging_2g.pcap` (7,286 frames, 101.2 s, started
20:19:29.086, stopped 20:21:10.295) with both the receiver and the charging
cable connected. Original app launched 20:19:29-ish; screenshots at 20:19:43
(before plug-in) and 20:21:12 (after).

- Before plug-in (receiver `PID_226F`, device address 7, endpoint `0x05`/`0x82`):
  poll sequence and handshake as in 5.4.1; `op1A` replies `60 00` (96%, not
  charging) at relative times 0.75, 10.82, 20.90, 30.98 and 41.04 s, each
  preceded by an `opAA` handshake replying `FF`. Last receiver config frame:
  `opAA` at 45.16 s (20:20:14.25). Screenshot at 20:19:43 shows **96%**, Wi-Fi
  arcs, battery icon, no charging bolt.
- Plug-in / link switch: at relative time 47.28 s (20:20:16.37) a new USB
  composite device `VID_320F&PID_226E` ("3-mode mouse", address 8) enumerates
  while the receiver remains present. The original app switches to the wired
  config collection (`MI_01 Col02`, usage page `0xFF1C`, usage `0x0092`,
  endpoint `0x05`/`0x82`) and sends the wired `op1A` len-2 poll every 10 s,
  with **no `opAA`** and no further receiver config traffic.
- Wired `op1A` reply data after the switch:

| Time (relative) | Absolute time | Reply data | Percent | State |
|---:|---|---|---:|---|
| 47.40 s | 20:20:16 | `60 01` | 96% | 1 (charging) |
| 51.06 s | 20:20:20 | `60 01` | 96% | 1 (charging) |
| 61.08 s | 20:20:30 | `60 02` | 96% | 2 (charge complete/fully charged) |
| 71.12 s | 20:20:40 | `60 02` | 96% | 2 |
| 81.16 s | 20:20:50 | `60 02` | 96% | 2 |
| 91.18 s | 20:21:00 | `60 02` | 96% | 2 |
| 101.21 s | 20:21:10 | `64 02` | 100% | 2 |

- Screenshot at 20:21:12 (after the `64 02` poll): **100%**, battery icon with
  no lightning bolt and **no Wi-Fi arcs** (the app hides the wireless logo on
  the wired link; `payload[3]` overwritten with 0), matching state 2 +
  `power.png`. The app never displayed a text status word; the state-1 blue
  bolt (`powering.png`) was confirmed live later in 5.4.3.
- All 59 64-byte OUT config requests across both devices (43 on receiver, 16
  on wired) have valid checksums; there are 7 wired `op1A` request/reply pairs
  and 5 receiver `op1A` request/reply pairs (plus 23 `opAA` pairs).
- Evidence files: `captures/battery/battery_C_charging_2g.pcap`,
  `battery_C_charging_2g_before_96pct.png` (+ `_crop.png`),
  `battery_C_charging_2g_after_100pct.png` (+ `_crop.png`).
- Still open: a battery percentage clearly below 96% while not charging has
  not been captured.
- Live wired CLI parity (2026-12-26, after explicit approval of the single
  captured `op1A` request `04 1C 00 1A 02 00 00 00` + 56 zeros, checksum
  `0x001C`, no handshake): with both the charging cable and receiver plugged
  in and the original app closed, `m725-cli battery --link wired` and
  `m725-cli battery` (auto) both selected `wired (PID 0x226E)` and printed
  `100%` / `fully charged`, matching the original app's 20:21:12 screenshot
  (100%, filled battery icon, no bolt, no Wi-Fi arcs) after reply `64 02`.

### 5.4.3 Charging icon confirmation (`battery_D_wired_charging`, 2026-12-26)

`captures/battery/battery_D_wired_charging.pcap` (428,224 bytes, 140.5 s,
first frame 20:32:10.034, last frame 20:34:30.532), original app open on the
charging cable, receiver staying plugged into the PC. Unplug/replug performed
at ~20:33:57 / 20:34:03 (monitor log: unplug detected 20:33:56.780, replug
detected 20:34:02.796).

- Before unplug (wired `PID_226E`, device address 8, endpoints `0x05`/`0x82`):
  `op1A` polls every 10 s at 20:32:10-20:33:00 returned `64 02` (100%,
  state 2) x6; no `opAA`. Original app showed 100%, filled battery icon.
- Unplug/replug: the wired device re-enumerated under a new address (9); the
  receiver (`PID_226F`, address 7) saw only `opAA` handshakes (4 requests:
  one `00` reply while asleep, three `FF` replies) and no receiver `op1A`.
- After replug (wired address 9): `op1A` reply `61 01` (**97%, state 1**) at
  20:34:10, 20:34:20 and 20:34:30 (three consecutive polls), with no `opAA`.
- A 22 s screenshot burst from replug detection (`crop_040_10146ms.png` at
  replug + 10.1 s = 20:34:12.9, and `crop_089_21904ms.png` at +21.9 s) shows
  the original app displaying **97% with the blue lightning-bolt battery icon
  (`powering.png`)**, filled white progress behind the bolt, and no Wi-Fi
  arcs (wired link). This confirms state 1 -> `powering.png` live, and also
  confirms that the blue bolt stays visible for at least ~22 s while the
  mouse reports `61 01` (the earlier 20:20:16-20:20:30 transition to state 2
  was a charge-level/top-off state change, not a fixed 10 s timer).
- Evidence files: `captures/battery/battery_D_wired_charging.pcap`,
  `battery_D_wired_charging_97pct_charging.png` (+ `_crop.png`),
  `battery_D_wired_charging_97pct_charging_late.png` (+ `_late_crop.png`).
- Note: replugging changed the reported percentage from 100%/state 2 to
  97%/state 1 (charging), so the earlier 100% reading was not stable across
  the cable reconnect.

### 5.5 Macro upload block (`0x15`) - CONFIRMED 2026-12-27, IMPLEMENTED

Passive captures on 2026-12-27 (`m01`-`m09` plus `m06b`/`m06c`, receiver
address 7; see `docs/macro-capture-plan.md` and `captures/INDEX.md`) decoded
the upload completely: it sends the **whole stored macro list**, not one
macro. The layout below matches every observed payload (30..52 B) and the
original app's own payload builder (decompiled `FUN_0049a7d0`).

Implementation status:
- Protocol: `crates/m725-protocol/src/macros.rs` (`build_macro_payload`,
  `Macro`, `MacroEvent`, `MacroRelease`, `encode_macro_ref`/
  `decode_macro_ref`, validation, labels) with the 512-byte payload cap
  (`MACRO_PAYLOAD_MAX`) and zeroed scratch bytes; local library v1 JSON and
  `.mac` read/write in `macro_file.rs`. Tests pin the M2/M3/M4/`28_btn_macro`
  vectors byte-for-byte.
- Device: `Link::upload_macros` (`crates/m725-device/src/session.rs`) sends
  the receiver recipe below (24-byte `op15` chunks between `opAA`/`op01` and
  `opAA`/`op02`), and the wired single packet of at most 56 bytes. A failed
  chunk aborts without `op02`. Refused: an empty list (`M=0` upload was never
  observed), payloads over 512 B, and wired payloads above 56 B (wired
  multi-packet was never observed; use the 2.4 GHz receiver for larger
  lists).
- CLI: `m725-cli macro upload --file <macros.json|file.mac> [--link ...]
  [--experimental] [--apply]` and `m725-cli keymap set --record N --code
  macro:<index>:<mode>[:<rate>] --macros <file> [--experimental] [--apply]`
  (dry-run prints the payload and `op15`/`op09` packets; `--apply` uploads
  the list before the key map). Events outside the wire-confirmed set
  (keyboard `a`/`b`/`c`, mouse 1/2) need `--experimental`.
- GUI: Macros page (local library `%LOCALAPPDATA%\M725Control\macros\
  macros.json`, in-window recorder, manual step editor), Macro group on the
  Buttons page with the five release modes, and Apply uploads the whole list
  (before settings and key map) whenever the key-map draft references a
  macro or a pending list edit exists with references. Unresolved references
  and unsupported `70`/`71` shapes are refused before anything is sent.
- `m725-cli`/`m725-gui` automated tests never open a device; live upload
  still requires the user present and a mouse with the uploaded list is not
  read back (there is no list read-back opcode). Live-verified 2026-12-27
  over the 2.4 GHz receiver: `m725-cli keymap set --record 3 --code
  macro:0:stop --macros <m4.json> --link receiver --apply` uploaded the
  52-byte M4-equivalent list in 3 `op15` chunks (all echoed by the device),
  wrote the key map (`op09` packets echoed/acknowledged; `op07` read-back
  stayed stale as known), pressing the Forward side button typed a single
  `a` in Notepad, and `restore --apply` from the baseline backup reported
  `read-back verification: exact match` afterwards the button no longer
  typed. Logs: `captures/live-receiver-verification/macro-upload-apply.log`
  (+ `macro-upload-restore-apply.log`, `macro-upload-m4.json`,
  `macro-upload-baseline.backup.txt`). The unreferenced 2-macro test list
  remains in the device's macro slots (no clear opcode).

Traffic recipe (receiver; 24-byte chunks):
- Assign / overwrite / change release mode / delete a macro:
  `op03` read (24@0 + 10@24) -> `op01` -> `op15` chunks (24 B each, remainder
  last; e.g. 30 B = 24@0 + 6@24, 52 B = 24@0 + 24@24 + 4@48) -> `op02`
  -> `op03` read again -> `op01` -> `op09` key-map write (24@0, 24@24, 24@48,
  24@72, 24@96, 6@120) -> `op02`.
- Closing the chooser in the original app can send an extra complete round
  with the default release byte `00` before the final round (M2: record 3
  `70 00 00` then `70 00 01`).
- Removing the last macro assignment (M9, record 3 -> Forward) sends only the
  `op03` read and the `op09` write (`10 10 00 10 08 00 ...`); no `op15`.
- Wired transport (`28_btn_macro`, frames 20497/20499) sent the same payload
  in one 38 B packet at offset 0, header `04 5C 06 15 26 00 00 00`.
- Every request chunk was echoed byte-for-byte by the reply in all captures.

Payload layout (little-endian):

```
off  0   u16  magic 0x55AA
off  2   u16  total_size = 16 + 6*M + 4*E   (M = macros, E = total events)
off  4   u16  M  number of stored macros, in the app's macro list order
off  6   10 B unused in the original app (uninitialized stack garbage in
              captures; the device accepted many different values -> write 00)
off 16   u16  offset[M]  byte offset of each macro block from payload start
              offset[0] = 16 + 2*M; offset[i+1] = offset[i] + 4 + 4*events_i
each macro block at offset[i]:
         u16  event_count
         u16  unused (uninitialized in captures; write 00)
         event_count x 4-byte event:
              u16 delay_ms LE   (verbatim .mac "Delay" decimal string)
              u8  type          (Type | 0x80 when Action == "down")
              u8  button        (verbatim .mac "Button": HID keyboard usage
                                 for keys, 1/2/... for mouse buttons)
```

Confirmed vectors:
- M=1, E=2, 30 B (M2): `AA55 1E00 0100 | 10x00 | 1200 | 0200 0000 | C501 8A04
  0000 0A04` (a down 453 ms, a up 0 ms; offset 18).
- M=1, E=6, 46 B (M3 first upload): offset 18, `0600 0000` then `C501 8A04
  AD05 0A04 EB00 8A05 3202 0A05 9C00 8A06 0000 0A06`.
- M=2, E=6, 52 B (M4-M6c): offsets `[20, 32]`; macro 0 `0200 0000` + a down
  453 / a up 1453; macro 1 `0400 0000` + b down 125 / b up 1031 / c down 140
  / c up 0. Full chunks in Appendix A.11.
- M=1, E=4, 38 B (28_btn_macro): offset 18, four mouse-button events (left
  down 109, left up 422, right down 203, right up 0; types 81/01).
- E=0 (empty macro) was never observed.
- Keyboard events use type 8A (down) / 0A (up); mouse-button events use 81
  (down) / 01 (up) - bit 7 = pressed. The last byte is the HID usage
  (`a`=4, `b`=5, `c`=6, left=1, right=2).

Macro reference in key-map records (5.2) - all five original-app release
modes are now confirmed on the wire (M2, M4, M5, M6, M6b, M6c):

| Release mode combo text | Record bytes | Examples | Meaning |
|---|---|---|---|
| Regular | `70 II 00` | `70 00 00` | one-shot, default |
| Release Stop | `70 II 01` | `70 00 01`, `70 01 01` | one-shot, release stop |
| Press Down | `70 II 02` | `70 00 02` | one-shot, press down |
| Release Immediately | `70 II 03` | `70 00 03` | one-shot, release immediately |
| Stop after the specified number of times | `71 II NN` | `71 00 03` | repeat NN times (Rate 1..255) |

`II` is the 0-based macro index in the uploaded list (macro_1 = 0, macro_2 =
1); the 3 record bytes map to the profile JSON `Assignment` as
`b0<<16 | b1<<8 | b2` (e.g. `70 01 01` -> `0x700101`). The upload precedes the
key-map write; the code alone is not usable without a matching list index.

Local side effects (original app, `%LOCALAPPDATA%\Redragon M725-LIT GAMING
MOUSE\mouse\`):
- Recording + `Storage` (M1): local files only - no config opcode and no
  `0x15` (only the baseline key-map rewrites). Writes `<timestamp>.mac` JSON
  (`Events`: `Action` down/up, `Button`, `Delay` decimal string, `Type`;
  `Guid`, `MacroName`, `Version` 64) and `macro.config` (`MacroInfo`:
  `Guid` + `MacroName` list).
- Rename (M7): local only - `macro.config` only; no opcode at all (only
  `opAA`/`op1A` polls). The upload carries no macro name.
- Delete (M8, deleting `macro_two` which was assigned to record 4): uploads
  the remaining list (30 B, M=1, `macro_1` only), then `op09` with record 4
  reset to its default `10 08 00` and record 3 still `70 00 00`; removes the
  `.mac` file and the `macro.config` entry. The original app asks a prompt
  when the macro is assigned to a button before deleting.
- Delay note: the wire value equals the stored `.mac` `Delay` string. Right
  after recording (M2) the in-memory key-up delay was `00 00`; after the
  list was stored and reloaded (M4/M8) the same key-up carried the stored
  value `1453` (`AD 05`). M3 showed intermediate uploads while the editor
  list was changing.

Still UNKNOWN / not tested:
- No read-back of the macro list and no dedicated clear command was seen
  (only upload of the shorter remaining list); opcodes `0x0A/0x0B/0x12/...`
  remain untouched.
- Whether the uploaded macro list survives a mouse reconnect/power-cycle was
  not tested (the press test was run live on 2026-12-27 without a reconnect:
  `macro_1` typed `a`; no read-back after reconnect was attempted).
- Whether the device enforces a maximum M/E or rejects malformed offsets is
  untested; the app itself checks a buffer limit before building.
- Multiple-macro payloads were captured over the receiver only (wired saw
  one 38 B single-macro upload).
- The 10 header bytes at 6..15 and the 2 pad bytes per macro block were
  ignored by the device (many different garbage values were accepted and
  echoed); our builder will write zero.
- Residual: the device macro table now holds the last upload from this
  session (M8: the single `macro_1`); no button references a macro after M9
  restored the baseline key-map. The original profile folder was restored
  byte-identical from the pre-session backup.
- Residual after the 2026-12-27 live test: the device macro slots hold the
  unreferenced 2-macro M4-equivalent test list (52 B: `macro_1` a 453/1453,
  `macro_2` b 125/1031 + c 140/0); the key map is back to the baseline
  (`read-back verification: exact match`), so nothing references it.

### 5.6 2.4 GHz receiver configuration transfers (CONFIRMED, 2026-12-26)

Two passive captures of the original app over the receiver only (PID `0x226F`,
device address 7, charging cable unplugged), with the mouse awake:

- `captures/receiver-config/receiver_write_2g.pcap` (148.547 s, 10,849
  frames, 21:43:51-21:46:20): user changed polling rate 500 Hz -> 1000 Hz and
  restored it. Two complete settings writes, each:
  `opAA -> op01 -> opAA -> op06 24@0, 24@24, 24@48, 14@72 -> opAA -> op02`.
  All 76 OUT requests had valid checksums; 75 replies echoed the request
  header with status `0x00` (the final `opAA` had no reply before capture
  end). 59 `opAA` replies were `0xFF`; four `op1A` polls replied `5e 00`
  (94%, not charging). No other opcodes occurred.
- `captures/receiver-config/receiver_keymap_2g.pcap` (217.319 s, 13,747
  frames, 21:49:48-21:53:24): user remapped record 3 from Browser Forward
  (`10 10 00`) to Left click (`10 01 00`) and restored it. Two complete
  key-map writes, each:
  `opAA -> op03 24@0 + 10@24 -> opAA -> op03 24@0 + 10@24 -> opAA -> op01
  -> opAA -> op09 24@0, 24@24, 24@48, 24@72, 24@96, 6@120 -> opAA -> op02`.
  All 150 OUT requests had valid checksums and matching replies with status
  `0x00`; 104 `opAA` replies were `0xFF`; 22 `op1A` polls. No `op07` read was
  sent after either write, so whether the receiver has the same stale key-map
  read-back quirk as wired was UNKNOWN until a live write/read-back test;
  live-verified 2026-12-26: the receiver has the same stale read-back quirk
  (see "Live verification" below).

Receiver settings write chunks (first write, block byte 11 = `0x03`; second
write identical with byte 11 = `0x02`). Payload is the same 86-byte block as
wired (`write_bytes()` applies the `03 03` write template); writes are split
into 24-byte mode-2 chunks:

| Chunk | Captured request header (bytes 0..7) | Payload bytes (captured data) |
|---|---|---|
| `op06` 24@0 | `04 ca 02 06 18 00 00 00` (byte 11 = `03`) | `00 01 04 02 00 01 00 ff 00 00 00 03 02 00 01 00 07 07 90 01 ff 00 00 01` |
| `op06` 24@24 | `04 e3 03 06 18 18 00 00` | `00 0e 0e 20 03 00 00 ff 01 00 1f 1f 40 06 00 ff 00 01 00 2f 2f 80 0c 00` |
| `op06` 24@48 | `04 10 05 06 18 30 00 00` | `ff ff 01 00 50 50 00 19 ff 00 ff 00 00 03 03 00 00 00 00 00 00 00 03 03` |
| `op06` 14@72 | `04 7f 00 06 0e 48 00 00` | `00 00 00 00 00 03 0a 03 0a 00 00 00 00 00` |

Second write chunks are identical except chunk 1 payload byte 11 is `0x02`
and its checksum header becomes `04 c9 02 06 18 00 00 00`.

Padding quirk on the receiver final settings chunk: the captured `14@72`
report has three stale non-zero bytes after the 14-byte payload, at report
indices `[22] = 0x03`, `[30] = 0x03`, `[31] = 0x03`; its `04 7f 00 ...`
checksum includes them. Zero-padding the same payload yields checksum
`0x0076` (`04 76 00 06 0e 48 00 00 ...` plus payload and zeros). Whether the
receiver accepts zero padding (as wired does) was UNVERIFIED until a live
write; the replacement builder zero-pads and checksums the full 64 bytes.
Live-verified 2026-12-26: the receiver accepted the zero-padded final chunk
(`04 76 00 06 0e 48 00 00` in both the 1000 Hz and 500 Hz writes) and the
settings read back exactly (see below).

Receiver key-map write chunks. All six chunks were zero-padded in both
captures, and the captured key-map block was the baseline with record 3
changed only:

| Chunk | Captured request header | Payload bytes (write 1: record 3 = Left click `10 01 00`) |
|---|---|---|
| `op09` 24@0 | `04 38 02 09 18 00 00 00` | `10 01 00 10 04 00 10 02 00 10 01 00 10 08 00 13 03 00 a0 30 00 a0 31 00` |
| `op09` 24@24 | `04 39 00 09 18 18 00 00` | 24 zero bytes |
| `op09` 24@48 | `04 51 00 09 18 30 00 00` | 24 zero bytes |
| `op09` 24@72 | `04 69 00 09 18 48 00 00` | 24 zero bytes |
| `op09` 24@96 | `04 81 00 09 18 60 00 00` | 24 zero bytes |
| `op09` 6@120 | `04 87 00 09 06 78 00 00` | 6 zero bytes |

Write 2 restores record 3 = Browser Forward `10 10 00`; its first chunk is
`04 47 02 09 18 00 00 00` + `10 01 00 10 04 00 10 02 00 10 10 00 10 08 00 13 03 00 a0 30 00 a0 31 00`
+ zeros; other chunks are unchanged (offsets 24..125 are all zero).

Receiver descriptor prelude (`op03`) in the key-map write: request `24@0`
(`04 1b 00 03 18 00 00 00` + zeros) replies `aa 55 00 00 20 2a 18 03 ...`
(first 8 bytes shown) and `10@24` (`04 25 00 03 0a 18 00 00` + zeros) replies
zeros. The captured app sent `opAA` before and after each
descriptor read group, before `op01`, before the `op09` chunks, and before
`op02`, as listed in the sequence above. Read recipes (fully captured in
`battery_A_high_2g`) are: `op03` `24@0 + 10@24`; `op07` `24@0, 24@24, 24@48,
24@72, 24@96, 6@120`; `op05` `1@0, 24@0, 24@24, 24@48, 14@72`. In the launch
read sequence the app sent `opAA`, `opAA`, `op01`, descriptor chunks, key-map
chunks, `op02`, `opAA`, settings chunks, `opAA`, `op1A` (a periodic `opAA`
accounted for the extra handshake at the start).

#### Live verification (2026-12-26, explicit approval per write)

Replacement-app tests over the receiver only (original Redragon app closed for
every replacement write; mouse state left at polling 500 Hz, debounce 6 ms,
record 3 Forward). Evidence logs and screenshots are in
`captures/live-receiver-verification/`:

- **Read-only:** `m725-cli list`, `read --link receiver` and auto `read`
  succeeded with receiver shapes (polling 500 Hz, debounce 6 ms, DPI
  400/750/1600/2400/4050, baseline key map, descriptor `aa55...`);
  `read --link wired` failed with the clear wired-not-found error while only
  the receiver was attached. The only diff from the 2026-12-25 backup was
  settings byte 81 (`0x00` = 6 ms debounce vs `0x01` = 8 ms); the captured
  receiver read `battery_A_high_2g` also decodes `00` there.
- **Settings write (9 zero-padded packets):** `polling set --rate 1000 --link
  receiver --apply` (byte 11 `0x02 -> 0x03`) was acknowledged and read-back
  verification was an exact match; the original app then showed the Wi-Fi
  receiver icon and `USB report rate 1000 HZ` (`polling-1000-original-app.png`).
  Restore `--rate 500` (byte 11 `0x03 -> 0x02`) also read back exact
  (`polling-500-restore-apply.log`). The final chunk was
  `04 76 00 06 0e 48 00 00` + payload + zeros (checksum `0x0076`) in both
  writes; the receiver accepted the zero padding.
- **Key-map write (17 zero-padded packets):** `keymap set --record 3 --code
  left-click --link receiver --apply` had all packets echoed; `op07` read-back
  stayed on the pre-write block (same stale read-back quirk as wired), and a
  physical press of the Forward side button performed a left click. The
  approved restore `--code forward` was acknowledged, read-back showed
  Forward, and a physical press no longer left-clicked
  (`keymap-leftclick-apply.log`, `keymap-forward-restore-apply.log`).
- **GUI live check:** launching `m725-gui` over the receiver showed
  `Connected · 2.4 GHz receiver` and sidebar `2.4 GHz receiver`; staging
  polling 1000 Hz and clicking Apply (approved for the same 9 zero-padded
  packets) showed the `Applied` toast and `No pending changes`
  (`gui-receiver.png`); a fresh CLI read confirmed 1000 Hz
  (`gui-applied-read.log`) and the original app showed 1000 Hz with the
  receiver icon (`gui-receiver-original-app-1000.png`). A second approved GUI
  Apply restored 500 Hz with the `Applied` toast and exact read-back
  (`gui-receiver-restored.png`, `gui-restored-read.log`). The sidebar
  subtitle was changed from the static `Redragon M725-LIT · Wired` to
  `Redragon M725-LIT` so it is not wrong over the receiver.
- **Auto link selection (both links attached):** with the charging cable
  plugged into the mouse and the receiver still in the PC, auto `read`
  succeeded, `battery` auto reported `link: wired (PID 0x226E)` (93%,
  charging), and the GUI showed `Connected · USB cable` / sidebar
  `USB cable` (`gui-wired-auto.png`). After unplugging the cable, `battery`
  auto reported `link: 2.4 GHz receiver (PID 0x226F)` (96%, not charging) and
  the GUI Refresh showed `Connected · 2.4 GHz receiver` / sidebar
  `2.4 GHz receiver` (`gui-receiver-after-refresh.png`).
- **Wake retry (follow-up, 2026-12-26):** with the mouse asleep/off,
  `m725-cli read --link receiver` printed 5 `waiting for the wireless mouse to
  wake (receiver wake handshake not ready: reply byte 8 was 0x00, expected
  0xFF ...)` lines, then completed the full read once the mouse woke
  (`wake-cli.log`). `m725-gui` likewise showed `Talking to the mouse...` /
  `Waiting for the wireless mouse to wake (...)` while waiting
  (`gui-receiver-wake-busy.png`); when the mouse was not woken within the
  deadline the GUI ended in its bounded 30 s timeout state `Mouse not
  connected` with the handshake error and `Try again`
  (`gui-receiver-wake-timeout.png`); on retry with the mouse woken before the
  deadline the snapshot loaded over the receiver
  (`gui-receiver-wake-loaded.png`).
- **GUI hot-plug refresh (follow-up, 2026-12-26):** in an already-open
  `m725-gui` session running over the receiver, plugging the charging cable
  into the mouse and clicking `Read from mouse` switched the pill/sidebar to
  `Connected · USB cable` / `USB cable` (`gui-hotplug-wired.png`); unplugging
  the cable and clicking `Read from mouse` switched back to
  `Connected · 2.4 GHz receiver` / `2.4 GHz receiver`
  (`gui-hotplug-receiver.png`; `hotplug-battery.log`: receiver, 98%, not
  charging).
- **Not verified live:** the 5000 ms per-transfer receiver timeout remains
  GUESSED from static analysis (the live runs exercised the wake retry and
  the 30 s host wake deadline, but no individual transfer timed out during
  these checks).

Implementation status (2026-12-26): the mode-2 read chunks and both captured
receiver write recipes are implemented in `m725-protocol` / `m725-device` and
exposed through the CLI (`--link`) and GUI (auto link selection). Live
replacement-app verification of receiver reads/writes, zero-padding acceptance
and receiver key-map read-back staleness was completed on 2026-12-26 (results
above; approval notes and checkpoints in
`docs/superpowers/plans/2026-12-26-receiver-config-ledger.md`).

## 6. Error handling and timeouts

- **CONFIRMED**: replies echo request header; no failure replies seen.
- **GUESSED (static)**: on reply opcode mismatch, retry up to 3 times; on
  timeout/write failure abort the transaction; abort if `reply[7]` is `0xFF`
  or `0xFE`.
- **Recommended implementation**: after each request wait for an IN report
  with matching opcode/offset/length; timeout ~1000 ms; retry up to 3 times;
  fail the whole operation if any chunk fails; never continue a write sequence
  after a failed chunk (do not send `op02` blindly after a failed chunk? The
  captured failure behavior is unknown - GUESSED: abort and report error).
- Do not attempt recovery by resetting or re-enumerating the device
  automatically; report the error to the user.
- If the mouse behaves oddly, stop immediately and tell the user (safety
  rule).

## 7. Implementation notes (Rust)

- Protocol crate: pure builders/parsers, no OS code. Build `[u8; 64]`, encode
  checksum, parse/validate replies.
- HID transport: `hidapi`; open the wired collection (VID `0x320F`, PID
  `0x226E`, usage page `0xFF1C` / usage `0x0092`, or MI_01/index match) or the
  2.4 GHz receiver collection (PID `0x226F`, same usage page / usage) as
  selected by `LinkPreference`. Send 64-byte write reports including report ID
  `0x04`; read 64-byte input reports.
- Receiver mode: send `opAA` before mode-2 recipes (CLI/GUI wake retry: 500 ms
  pause, 30 s default deadline), use the 5000 ms per-transfer timeout (GUESSED;
  no timeout occurred in the live checks), zero-pad and checksum full 64-byte
  reports (live-verified accepted over the receiver 2026-12-26), and reject
  cross-mode chunk shapes before any I/O. Wired never sends `opAA`.
- Read settings first: `op05` 86 B; `op07` 126 B; optionally `op03` 34 B.
- Write operations only for captured/confirmed features:
  - DPI preset value: encode `DPI` (multiple of 50, range observed 400..4050;
    live 2026-12-25: multiples of 50 across 50..=12800 accepted and read back
    exactly with formula `257*(D/50-1)`; non-multiples of 50 UNVERIFIED).
  - Active preset: byte 12 = 0..4.
  - Preset enable: bytes 14/23/32/41/50 = 01/00.
  - Polling: byte 11 = `00` 125 Hz, `01` 250 Hz, `02` 500 Hz, `03` 1000 Hz
    (all four confirmed in `04_polling` and `10`-`12`). Reject other codes.
  - RGB: stored per preset at record+6..8; reading/displaying is CONFIRMED;
    writing custom RGB values was live-verified 2026-12-25 (settings write
    with exact read-back + physical LED change); keep gated as experimental.
  - Debounce: byte 81 = `00` 6 ms, `01` 8 ms, `02` 12 ms (`13`-`16`).
  - Sleep: bytes 77..80 are direct minutes: 77 BT Level 1, 78 BT Level 2,
    79 2.4G Level 1, 80 2.4G Level 2 (`09`, `17`-`21`). Values observed:
    3/5/10/15 (byte 77), 10/15/30 (byte 78), 3/5 (byte 79), 10/15 (byte 80).
    The static UI option lists also contain 1 and 2 minutes and 15 for 2.4G
    Level 1 etc.; treat uncaptured values as unverified until chosen in a
    design.
  - Settings write must preserve every byte not intentionally changed
    verbatim from the read block (bytes 59..76 and 82..85). The captured write
    template sets bytes 61-62 and 70-71 to `03 03`, matching every observed
    original-app write; after a write the device reads back `03 03` there.
  - Button mapping: record = 3 bytes code. Known codes now include:
    - mouse: `0x100100` left, `0x100200` right, `0x100400` middle,
      `0x100800` back, `0x101000` forward (all physically checked);
      `0x130300` DPI cycle; `0x130100` DPI + and `0x130200` DPI - from the
      original app tables (not wire-captured, Experimental);
    - Fire: `14 II NN` = `0x14`, interval ms, key count (`14 32 02` =
      50 ms / 2; `14 0A 03` = 10 ms / 3);
    - Standard keyboard: `20 MM UU` = no modifier `00`, Ctrl `01`, Shift
      `02`, Alt `04`; HID usage A `04`, B `05` (Win bit `08` unverified;
      other usages follow standard HID only as an assumption). The curated
      table has 106 keys: every non-modifier record of the original app's
      `0x2D0380` keyboard table (letters, digits, editing/punctuation, F1-F24,
      navigation, number pad, international/extra); only A and B were
      captured, the rest are Experimental in the protocol/CLI;
    - Multimedia: `30 UU LL` = u16 LE consumer usage (Play/Pause `CD 00`,
      Volume+ `E9 00` captured; the other 16 of the original app's 18-entry
      `0x2D062C` table - Open Player, Stop, Pre/Next Track, Volume -, Mute,
      web shortcuts, My Computer, Calculator, Email - are encoded from that
      table and remain Experimental in the protocol/CLI);
    - System Function: `40 SS 00` = subcode LE Sleep `01`, Wake Up `02`,
      Power `04` (all three confirmed);
    - Office: `20 10 UU` = `0x10` Office marker + the original app's shortcut
      usages (`12` Open, `11` New, `1D` Undo, `16` Save, `06` Copy, `1B` Cut,
      `19` Paste, `09` Find, `04` Select All, `2D` Zoom Out, `2E` Zoom In;
      only Copy and Undo were captured, the rest are from the app's own
      `0x2D0338` table and remain Experimental);
    - Macro reference: `70 II MM` / `71 II NN` (five release modes, 5.5)
      requires the `0x15` macro-list upload. Implemented in
      `m725-protocol` (`macros.rs`), `m725-device` (`Link::upload_macros`),
      `m725-cli` (`macro upload`, `keymap set --code macro:...`) and
      `m725-gui` (Macros page, Macro group, Apply order macro -> settings ->
      key map). Empty list (`M=0`) and wired payloads above 56 B are refused
      because no such transfer was observed.
  - Unknown codes in read blocks should be preserved and not offered for
    writing.
  - Phase 7 confirmed button formats are documented in 5.2 and the wire data
    is re-verified; these formats are implemented in `m725-protocol`, the CLI
    and the GUI per `docs/phase7-implementation.md`. Confirmed and
    Experimental settings and key-map encodings were live-tested through the
    CLI and GUI on 2026-12-26 after explicit approval (settings read back
    exact; key-map writes acknowledged with stale `op07` read-back as
    expected; baseline key-map block restored; fresh backup read back
    byte-identical). Physical button-press confirmation exists on record 3
    (Forward side button) for Volume + (Windows volume 40% -> 44%), keyboard
    A (typed `a`), Ctrl+B (Ctrl+B key-down) and Fire 50 ms / 2 keys (two left
    clicks 55 ms apart); other remapped actions, keyboard combos and Fire
    parameters were not physically observed. A full screen-reader speech
    session (skipped by the user) and Linux (no WSL or Linux target installed)
    remain unverified.
- Unit tests should use the wire vectors in Appendix A (checksum, header echo,
  block assembly/disassembly, read-modify-write byte preservation).
- On first real write test: close the original app, show the user the exact
  bytes, record current settings for restore, test one write, read back,
  restore.

## 8. Known gaps (not verified live)

- Failure replies (`FF`/`FE`) and timeout/retry behaviour.
- Receiver 5000 ms per-transfer timeout (GUESSED from static analysis) is still
  not verified live; no transfer timed out during the 2026-12-26 live checks.
  Receiver zero-padding acceptance (`04 76 00 06 0e 48 00 00` final settings
  chunk) and the stale receiver `op07` key-map read-back after `op09` are now
  live-verified (same stale quirk as wired; see 5.6).
- Charging state bytes `01`/`02` vs live original-app icon/wording, and
  battery percentages well below 97%, still need the charging/low-battery
  captures planned in `docs/battery-capture-plan.md`.
- Opcodes `0x04, 0x0A, 0x0B, 0x12, 0x17, 0x1B, 0x1C`. `0x15` is decoded and
  implemented (5.5: macro-list upload, all five release modes, delete
  re-uploads the remaining list) but has not been exercised live from this
  workspace's CLI/GUI (automated tests use scripted transports); macro slots
  have no observed read-back or clear opcode, wired multi-packet upload
  (>56 B) and `M=0` upload are unobserved and refused, and persistence
  across reconnect was not tested.
- 34-byte `op03` block field meanings (read-only/opaque).
- Meaning of settings tail bytes 59..76 and 82..85; meaning of `03 03` at
  bytes 61-62 and 70-71 (the write template sets `03 03` as in 5.1; all other
  unknown bytes preserve verbatim from read).
- Sleep/debounce values not observed in the original-app captures (e.g. sleep
  1/2 min, 15 min on 2.4G Level 1, other UI option values). On 2026-12-26 the
  CLI wrote every listed option (all confirmed plus all 12 uncaptured listed
  options with `--experimental`) and each byte read back exact; actual timeout
  durations were not timed. Debounce 6/8/12 ms read back exact.
- Fire parameters beyond interval 10/50 ms and key count 2/3: custom pairs
  `1/1`, `25/4` and `255/255` were written through the CLI with
  `--experimental` and acknowledged by the device (stale key-map read-back);
  their physical firing, timing semantics and limits were not observed. The
  confirmed captured Fire pair `50 ms / 2 keys` was physically verified on the
  Forward side button on 2026-12-26: one press produced two left-button
  events 55 ms apart (nominal 50 ms; 1 ms harness timestamp resolution, no
  finer latency measurement). The other captured pair `10 ms / 3 keys` was
  only acknowledged, not physically observed.
- Standard keyboard modifier Win (`0x08`), HID usages other than A (`04`),
  B (`05`), and modifier combinations: `ctrl+shift+z`, `win+a`, F12 and
  Ctrl+Alt+Shift+Win+Print Screen were written through the CLI with
  `--experimental` and acknowledged by the device (stale key-map read-back);
  their physical key output was not pressed/observed. On 2026-12-26 the
  confirmed keyboard actions `key:a` and `ctrl+key:b` were physically verified
  on the Forward side button: one press typed `a` into a focused text box, and
  one press delivered a B key-down with Control held (`Ctrl+B`). The other
  confirmed combos (`shift+key:b`, `alt+key:b`) and the experimental combos
  were not physically pressed. Usages outside the curated 106-key table remain
  unsupported and read-only.
- Multimedia usages beyond Play/Pause (`0x00CD`) and Volume+ (`0x00E9`), and
  whether every original UI entry uses a plain consumer usage. The 16 other
  entries (and DPI + / DPI -) decode/encode end to end from the original app's
  tables and are offered as Experimental, but their bytes were not sent to the
  mouse through the original app nor physically observed.
- System Function values beyond Sleep (`01`), Wake Up (`02`), Power (`04`).
- Live physical output of the nine non-captured Office actions (`0x201012`,
  `0x201011`, `0x201016`, `0x20101B`, `0x201019`, `0x201009`, `0x201004`,
  `0x20102D`, `0x20102E`): the wire codes come from the original app's table
  and decode/encode end to end, and GUI draft assignment was exercised in
  demo mode, but the bytes were not sent to the mouse and the shortcuts were
  not observed live (Experimental in the protocol/CLI).
- DPI values that are not multiples of 50 (formula behaviour unverified).
  Live note (2026-12-25): multiples of 50 across 50..=12800 (tested 50, 350,
  400, 4100, 12800) were accepted by `op06` writes and read back exactly
  using `257*(D/50-1)`; physical sensitivity was not measured.
- Meaning of the second DPI u16 (`StageDPIY`) and whether Y-axis DPI can be
  set independently.
- Truth of key codes other than those listed in 5.2 - e.g. `0xA03000`,
  `0xA03100`, `0x169001`, `0xA00000`, `0xA01B00` remain GUESSED/UNKNOWN.
  `0x130100` / `0x130200` (DPI + / DPI -) and the non-captured multimedia
  codes come from the original app's own tables; they remain Experimental in
  the protocol/CLI until a capture or physical test confirms them.
  - `0x1A` payload[4] (`SendMessageW` wParam) and the phone/dock mode 3
    fields (payload[5]) remain unobserved.
- Live note (2026-12-25): custom per-preset RGB writes were accepted with
  exact settings read-back and physically changed the active preset LED
  (`#00FF00 -> #FF0000 -> #00FF00` on Dpi3).
- Residual device state from the macro capture sessions: the `0x15` uploads
  in `28_btn_macro` (2026-12-25) and `m01`-`m09` (2026-12-27, last upload:
  the single `macro_1`) may remain in the mouse macro table; no button
  references a macro after the baseline key-map was restored in `m09`, and
  the table was not probed.

## Appendix A - wire test vectors (64-byte reports, from `captures/*.config.txt`)

Each vector is `request -> reply`; each 64-byte report is shown as two lines of
32 bytes (two 16-byte rows per line).

### A.1 `op01` (begin) - `04_polling` frame 5447 / 5449

```
req 04 01 00 01 00 00 00 00 00 00 00 00 00 00 00 00  00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00
    00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00  00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00
rsp 04 01 00 01 00 00 00 00 00 00 00 00 00 00 00 00  00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00
    00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00  00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00
```

### A.2 `op02` (end) - `04_polling` frame 5459 / 5461

```
req 04 02 00 02 00 00 00 00 00 00 00 00 00 00 00 00  00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00
    00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00  00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00
rsp 04 02 00 02 00 00 00 00 00 00 00 00 00 00 00 00  00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00
    00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00  00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00
```

### A.3 `op1A` poll - `04_polling` frame 1 / 3

```
req 04 1C 00 1A 02 00 00 00 00 00 00 00 00 00 00 00  00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00
    00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00  00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00
rsp 04 1C 00 1A 02 00 00 00 64 02 00 00 00 00 00 00  00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00
    00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00  00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00
```

### A.4 `op03` read 34 B @ 0 - `01_app_launch` frame 14395 / 14399

```
req 04 25 00 03 22 00 00 00 00 00 00 00 00 00 00 00  00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00
    00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00  00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00
rsp 04 25 00 03 22 00 00 00 AA 55 00 00 20 2A 18 03  01 25 89 26 95 00 E4 00 00 05 00 00 00 00 00 00
    00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00  00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00
```

### A.5 `op05` read 86 B - `01_app_launch` chunks 14463/14467, 14499/14503, 14535/14539

```
chunk 1@0 (14463/14467):
req 04 06 00 05 01 00 00 00 00 00 00 00 00 00 00 00  00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00
    00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00  00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00
rsp 04 06 00 05 01 00 00 00 00 00 00 00 00 00 00 00  00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00
    00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00  00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00
chunk 56@0 (14499/14503):
req 04 3D 00 05 38 00 00 00 00 00 00 00 00 00 00 00  00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00
    00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00  00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00
rsp 04 3D 00 05 38 00 00 00 00 01 04 02 00 01 00 FF  00 00 00 02 02 00 01 00 07 07 90 01 FF 00 00 01
    00 0F 0F 20 03 00 00 FF 01 00 1F 1F 40 06 00 FF  00 01 00 2F 2F 80 0C 00 FF FF 01 00 4F 4F 00 19
chunk 30@56 (14535/14539):
req 04 5B 00 05 1E 38 00 00 00 00 00 00 00 00 00 00  00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00
    00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00  00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00
rsp 04 5B 00 05 1E 38 00 00 FF 00 FF 00 00 00 00 00  00 00 00 00 00 00 00 00 00 00 00 00 00 03 0A 03
    0A 01 00 00 00 00 00 00 00 00 00 00 00 00 00 00  00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00
```

Phase 7 note: the equivalent launch read in `09_baseline_launch`
(1@0 + 56@0 + 30@56, completed at frame 9763) returns the same block except
bytes 61-62 and 70-71 are `03 03` (see 5.1).

### A.6 `op06` write 86 B - `04_polling` frame 5451/5453 and 5455/5457 (polling 500 -> 1000 Hz)

Note the non-zero padding quirk in the second chunk (bytes 38..63).

```
chunk 56@0 (5451/5453):
req 04 4F 09 06 38 00 00 00 00 01 04 02 00 01 00 FF  00 00 00 03 02 00 01 00 07 07 90 01 FF 00 00 01
    00 0F 0F 20 03 00 00 FF 01 00 1F 1F 40 06 00 FF  00 01 00 2F 2F 80 0C 00 FF FF 01 00 4F 4F 00 19
rsp = same 64 bytes as req (verified)
chunk 30@56 (5455/5457):
req 04 A5 08 06 1E 38 00 00 FF 00 FF 00 00 03 03 00  00 00 00 00 00 00 03 03 00 00 00 00 00 03 0A 03
    0A 01 00 00 00 00 00 FF 01 00 1F 1F 40 06 00 FF  00 01 00 2F 2F 80 0C 00 FF FF 01 00 4F 4F 00 19
rsp = same 64 bytes as req (verified)
```

### A.7 `op07` read 126 B chunk 56@0 - `01_app_launch` frame 14401 / 14403

```
req 04 3F 00 07 38 00 00 00 00 00 00 00 00 00 00 00  00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00
    00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00  00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00
rsp 04 3F 00 07 38 00 00 00 10 01 00 10 04 00 10 02  00 10 10 00 10 08 00 13 03 00 A0 30 00 A0 31 00
    00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00  00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00
```

### A.8 `op09` write 126 B - `08_button_map` frame 13765/13767, 13769/13771, 13773/13775

First write of the capture (Forward side button -> DPI Cycle, `13 03 00` at bytes 9..11):

```
chunk 56@0 (13765/13767):
req 04 5D 02 09 38 00 00 00 10 01 00 10 04 00 10 02  00 13 03 00 10 08 00 13 03 00 A0 30 00 A0 31 00
    00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00  00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00
rsp = same 64 bytes as req (verified)
chunk 56@56 (13769/13771):
req 04 79 00 09 38 38 00 00 00 ... (payload all zeros; bytes 36..63 zero)
rsp = same 64 bytes as req
chunk 14@112 (13773/13775):
req 04 87 00 09 0E 70 00 00 00 ... (payload all zeros; bytes 22..63 zero)
rsp = same 64 bytes as req
```

(The header checksums in the last two are `04 79 00 09 38 38 00 00` and
`04 87 00 09 0E 70 00 00`; all payload, padding and remaining bytes are zero.)

### A.9 `op06` write 86 B - `10_polling_250` frame 53541/53543 and 53545/53547 (polling 500 -> 250 Hz)

Block differs from the baseline/500 Hz read only at byte 11: `02 -> 01`.
Second chunk shows the app's non-zero stale padding beyond its 30 valid
payload bytes (bytes 38..63 of that report).

```
chunk 56@0 (53541/53543):
req 04 4D 09 06 38 00 00 00 00 01 04 02 00 01 00 FF  00 00 00 01 02 00 01 00 07 07 90 01 FF 00 00 01
    00 0E 0E 20 03 00 00 FF 01 00 1F 1F 40 06 00 FF  00 01 00 2F 2F 80 0C 00 FF FF 01 00 50 50 00 19
rsp = same 64 bytes as req (verified)
chunk 30@56 (53545/53547):
req 04 A7 08 06 1E 38 00 00 FF 00 FF 00 00 03 03 00  00 00 00 00 00 00 03 03 00 00 00 00 00 03 0A 03
    0A 01 00 00 00 00 00 FF 01 00 1F 1F 40 06 00 FF  00 01 00 2F 2F 80 0C 00 FF FF 01 00 50 50 00 19
rsp = same 64 bytes as req (verified)
```

### A.10 `op09` write 126 B - `31_fire_params` frames 15713/15715, 15717/15719, 15721/15725 (Forward -> Fire 10 ms / 3 keys)

Record 3 at bytes 9..11 changes from `10 10 00` to `14 0A 03`; all other
records stay as in A.8/A.7.

```
chunk 56@0 (15713/15715):
req 04 68 02 09 38 00 00 00 10 01 00 10 04 00 10 02  00 14 0A 03 10 08 00 13 03 00 A0 30 00 A0 31 00
    00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00  00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00
rsp = same 64 bytes as req (verified)
chunk 56@56 (15717/15719):
req 04 79 00 09 38 38 00 00 00 00 00 00 00 00 00 00  00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00
    00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00  00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00
rsp = same 64 bytes as req (verified)
chunk 14@112 (15721/15725):
req 04 87 00 09 0E 70 00 00 00 00 00 00 00 00 00 00  00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00
    00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00  00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00
rsp = same 64 bytes as req (verified)
```

### A.11 `op15` macro upload - `28_btn_macro` (wired) and `m04` (receiver)

Layout in 5.5. **Not implemented; do not send.** Each reply chunk is
byte-identical to its request (verified in every capture).

Wired, single packet, 38 B @0 - `28_btn_macro` frame 20497/20499 (the 10
bytes at 6..15 and `72 00` are uninitialized stack bytes in the original
app; they are written as 0 by a clean builder):

```
req 04 5C 06 15 26 00 00 00 AA 55 26 00 01 00 5C 00  43 00 3A 00 5C 00 55 00 12 00 04 00 72 00 6D 00
    81 01 A6 01 01 01 CB 00 81 02 00 00 01 02 00 00  00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00
```

Receiver, 24-byte chunks, 52 B (two macros, 6 events) - `m04_macro_assign_second`
frames 16343/16349/16353 (payload assembled = M4 op15 in section 5.5):

```
24 B @0   (frame 16343) 04 94 02 15 18 00 00 00 AA 55 34 00 02 00 7A 04  00 00 00 00 00 00 00 00 14 00 20 00 02 00 7A 04
24 B @24  (frame 16349) 04 9F 04 15 18 18 00 00 C5 01 8A 04 AD 05 0A 04  04 00 00 00 7D 00 8A 05 07 04 0A 05 8C 00 8A 06
 4 B @48  (frame 16353) 04 5F 03 15 04 30 00 00 00 00 0A 06
```

The key-map write that follows (`m04` frame 16503, `op09` chunk 0, 24@0):
`04 F2 02 09 18 00 00 00 10 01 00 10 04 00 10 02 00  70 00 01 70 01 01 13 03 00 A0 30 00 A0 31 00`
(record 3 = `70 00 01` Release Stop macro 1, record 4 = `70 01 01` Release
Stop macro 2).

