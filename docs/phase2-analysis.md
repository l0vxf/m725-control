# Phase 2 – static analysis of the Redragon M725-LIT app (copy in `original/`)

Target: `original/Redragon M725-LIT GAMING MOUSE/Redragon M725-LIT GAMING MOUSE.exe`
(x86 PE32, SHA256 856B6AB6…0AA6C). All addresses below are VAs in that file.
Nothing was sent to the mouse; the app was not launched; only the copy was read.

Status labels: **[V]** = verified from disassembly/decompiled code of this exe,
**[A]** = assumption / not yet verified (needs Phase 3 capture).

## 1. HID interface the app talks to

- HID enumeration **[V]**: `HidD_GetHidGuid` → `SetupDiGetClassDevsW(HID GUID, 0, 0, 0x12)`
  (`DIGCF_PRESENT|DIGCF_DEVICEINTERFACE`) → `SetupDiEnumDeviceInterfaces` →
  `SetupDiGetDeviceInterfaceDetailW` (`fn_4bf380`, also `0x4bff60/0x4bff80`).
- Device path parsing **[V]**: the path is matched by substring `vid_`, `pid_`,
  `&mi_`, `&col` (`fn_457660`, `fn_4576b0`, `fn_457700`, `fn_457750`), hex values parsed.
- Matching table **[V]**: static records of 0x9c bytes at `0x6e15a0`, count at `0x6d3820`,
  filled by initializer `fn_402810`. Record fields (u16): `+0 vid, +2 pid, +4 mi, +6 col,
  +8 kind, +a ?, +c ?, +e usagePage, +10 usage, +12 ?, +14 ?`, then DuiLib strings.
  Relevant records:
  - `0x6e1810`: vid 0x320F, pid **0x226E**, mi **01**, col **02**, kind **2**,
    usagePage **0xFF1C**, usage **0x0092**  → wired mouse config interface.
  - `0x6e1948`: vid 0x320F, pid **0x226F**, mi **01**, col **02**, kind **6**,
    usagePage **0xFF1C**, usage **0x0092**  → 2.4G dongle config interface.
  - `0x6e18ac` / `0x6e19e4`: same PIDs, mi 0 col 3 kind 2 / 6, usage page 0x000C usage 1.
  - There is **no** record for MI_02 / 0xFFEF in this table.
- Path open **[V]**: `fn_4c00b0` stores the wide path at `obj+0x20`, opens it with
  `CreateFileW` (overlapped; handle at `obj+0x1c`), then parses report caps
  (`HidD_GetPreparsedData`, `HidD_GetAttributes`, `HidP_GetCaps`,
  `HidP_GetSpecificButtonCaps/ValueCaps/MaxUsageListLength`, `fn_4bf580`).
- Two embedded HID channel objects per config/protocol object:
  - channel A: `config+0x1c` (in page objects: `page+0x898`)
  - channel B: `config+0x2f4` (in page objects: `page+0xb70`)
  - Connector `fn_465c80`: device kind == 6 → channel B + mode setter
    `fn_484ce0(2)`; otherwise → channel A + `fn_484ce0(1)`.
  - `fn_484ce0`: mode 1 → `config+0x64c=0`, `config+0x658=0x38` (chunk 56 B);
    mode 2 → `config+0x64c=1`, `config+0x658=0x18` (chunk 24 B).
- Working conclusion **[A, high confidence, confirm in capture]**:
  wired mouse = PID 0x226E interface `MI_01 Col02` (usage page 0xFF1C, usage 0x0092,
  64-byte IN/OUT), **mode 1**; dongle = PID 0x226F same collection, **mode 2**.
  The MI_02 0xFFEF collection is not referenced by the app's device table.

## 2. Report framing (64-byte reports, request and reply)

Every config transfer goes through one of two transmit routines:
`fn_4815f0` (main) and `fn_482120` (used only by opcode 0x12 builder `fn_4840a0`).
They call the overlapped HID wrappers `fn_4c0200` (WriteFile) and `fn_4c0140`
(ReadFile) on the channel's handle. No `HidD_SetFeature/GetFeature` for config.

Request buffer (64 B, first byte passed to WriteFile is report ID):

| offset | size | meaning |
|---|---|---|
| 0 | 1 | **0x04** (report ID, hard-coded) **[V]** |
| 1 | 2 | LE16 checksum = sum of bytes [3..63] mod 0x10000 **[V]** |
| 3 | 1 | **opcode / command byte** **[V]** |
| 4 | 1 | payload length for this packet (write) or chunk length to read **[V]** |
| 5 | 2 | LE16 offset into addressed data block **[V]** |
| 7 | 1 | 0x00 **[V]** |
| 8 | 56 | data payload (for writes) / 0 padding **[V]** |

Reply buffer: 64 B. **[V]** `reply[3]` must equal `request[3]` (opcode echo);
`reply[7]` is a status byte — `0xFF` or `0xFE` is treated as failure (most builders skip
copying data when `reply[7] ∈ {FF,FE}`); data starts at `reply[8]` (op 0x03 returns the
34-byte block there; op 0x1A returns bytes 6 there). For op 0xAA success requires
`reply[8]==0xFF` and `reply[7] ∉ {FF,FE}`.
**[A]** `reply[0..2,4..6]` probably mirror the request framing; not yet checked.

## 3. Transmit routine `fn_4815f0` (config object `this`)

- Sets `this+4 = 1` (busy) while running; checks `this+0x659 == 0`.
- Copies request to 64-byte stack buffer, zero pads; logs 64 bytes (3×16-byte format
  strings) to the app log.
- Loop up to 3 attempts (`retry < 2`):
  1. `Sleep(10)`; lock; `HidD_FlushQueue(handle)`; overlapped WriteFile, timeout
     **1000 ms (mode 1, channel A)** / **5000 ms (mode 2, channel B)**; unlock.
  2. if write returned 0 → result −1, abort.
  3. lock; `Sleep(10)`; overlapped ReadFile into reply, timeout 1000 / 5000 ms.
  4. if `reply[3] == request[3]` → accepted.
     else if mode 2 and `reply[3] == 0xAA` → result **−101**, abort.
     else retry.
  5. unlock.
- Returns wrapper result (1 = overlapped operation succeeded) with bytes-read out param.
- The lock object is at `config+0x5cc` (critical section enter `fn_47e150` / vtable+0x14 leave).
- `fn_482120` (op 0x12 helper) is simpler: no flush/sleep, write timeout 1000/500 ms (mode1/2),
  up to 3 read attempts with the same echo/0xAA rules, timeouts 1000/500 ms.

Builders wrap each transfer with lock `fn_47e150` (lock object at `config+0x60c`, op 0x0B uses
`config+0x62c`) and call the transmit routine.

## 4. Opcode table (all builders are inside the mouse page class, protocol object at `page+0x87c`)

| op | builder | type | payload / length | notes |
|---|---|---|---|---|
| 0x01 | `fn_482350` | cmd | none (len 0) | sent before reads/writes by many pages |
| 0x02 | `fn_482560` | cmd | none (len 0) | includes extra `Sleep(10)` before send; sent after operations |
| 0x03 | `fn_482990` | read | **34 (0x22) B at offset 0**, chunked | into caller buf; DPI page reads this block |
| 0x04 | `fn_482c70` | write | **34 (0x22) B at offset 0**, single packet | DPI page writes this block back |
| 0x05 | `fn_4845d0(buf, len, off)` | read | len bytes at off, chunked | into buf |
| 0x06 | `fn_484350(buf, len, off)` | write | len bytes at off, chunked | caller `fn_48f6c0` writes 0x15 B at `profile*64` |
| 0x07 | `fn_483620(buf)` | read | total = u16 at `config+0` (≤512), chunked | DPI page reads into 512 B buffer; len set by `fn_484cb0` |
| 0x09 | `fn_482e90(buf, zero)` | write | if zero==0: total = u16 at `config+0`, chunked | length set by caller via `fn_484cb0` |
| 0x0A | `fn_483b70(buf, len, p3, p4)` | read | len bytes, chunked, wire offset = `p3*p4 + local` | into buf |
| 0x0B | `fn_483e00(buf, len, p3, p4)` | write | len bytes, chunked, offset = `p3*p4 + local` | uses lock object `config+0x62c`; callers `0x4A78C0`, `0x4A7BA0` |
| 0x12 | `fn_4840a0(buf, len)` | write | len bytes at offset 0 | only via `fn_482120`; skipped (logged) if busy byte `config+4 != 0`; caller `0x49B7D0` |
| 0x15 | `fn_483150(buf, len)` | write | len bytes from offset 0, chunked | |
| 0x17 | `fn_4833e0(buf, len)` | write | len bytes from offset 0, fixed 56-B chunks | chunk step hard-coded 0x38 |
| 0x1A | `fn_484860(buf, len, off)` | read | single request len bytes at off | copies len bytes from `reply[8]`; callers pass len 6, off 0 |
| 0x1B | `fn_4838c0(buf)` | read | total = u16(`config+0`) / 3, chunked | only caller `0x4996D0` |
| 0x1C | `fn_482780` | cmd | none | only caller `0x4bdf20` |
| 0xAA | `fn_484a50` | cmd | none | sent **only when mode flag `config+0x64c != 0`** (wireless); success = ret 1 && `reply[8]==0xFF` && `reply[7]∉{FE,FF}` |

Chunked means: max bytes per packet = `config+0x658` (56 in mode 1, 24 in mode 2);
each packet carries `[4]=chunkLen`, `[5..6]=offset`; loop stops on first transfer error or
`reply[7] ∈ {FF,FE}`. All builders zero the whole 64-byte buffer first.

## 5. Page functions seen using the protocol object (all at `page+0x87c`)

(Only the DPI page is labelled by literal control names so far.)
- `fn_4abce0` (0x4ABCE0–0x4AC140), strings `DPI_slider_`, `DPI_edit_`, `%s%d`:
  on load: op 0x01 → op 0x03 (34-B block, checks `u16[0]==0x55AA`) → maybe op 0x04 →
  op 0x02 → op 0x07 (512-B read into `+0x1cb8`) → op 0x02; then builds 7 DPI sliders/edits
  (min/max from block offsets +9/+12: 0x8925→0..149; 0x3104→0..(u16@+12 −10); edits 0..10000).
- Macro/shoot-related literal strings appear in `0x49A1E0`, `0x49A7D0`, `0x4AC5B0`,
  `0x4ACAC0`, `0x4AD430`, `0x4AE5C0` (`macro.config`, `MacroInfo`, `.mac`, `Guid`, `Events`,
  `ShootData_`, `.Shoot`) — this family uses ops 0x01/02/03/05/06/0A/0B/12/15/17/1A/AA.
- Other callers of the builders: `0x48F420`, `0x48F5C0`, `0x48F6C0`, `0x4996D0`,
  `0x499810`, `0x499CE0`, `0x49A1E0`, `0x49A7D0`, `0x49B450`, `0x49B7D0`, `0x49DBE0`,
  `0x4A78C0`, `0x4A7BA0`, `0x4ABCE0`, `0x4AC140`, `0x4AC5B0`, `0x4ACAC0`, `0x4AD430`,
  `0x4AE5C0`, `0x4AF320`, `0x4B8BB0`, `0x4B8C30`, `0x4B8DD0`, `0x4BDF20`, `0x467240`.

## 6. Separate, unrelated sender (already noted in Phase 1)

`fn_48f980` builds a **17-byte** buffer starting `0xFF, 0x22|0x44, 0xAA..0xAF, 0x00, …`
(colour bytes), sends with `HidD_SetOutputReport`. Not part of the 64-byte / report-ID-4
config protocol and probably not for this mouse (no direct callers found; likely a virtual or
different-device lighting routine). Treat as out of scope unless a capture shows it.

## 7. What is still open (Phase 3 should answer)

- Capture bytes on the wire (does USBPcap show report ID 0x04 as byte 0 of the 64-B packet?
  Which endpoint/interface?).
- Meaning of each opcode/data block (DPI, polling, button remap, sleep, etc.) and exact
  34-byte block layout; reply header bytes [0..2],[4..6].
- Meaning of the 6-byte op 0x1A read and the 512-B op 0x07 read / macro ops 0x15/0x17 etc.
