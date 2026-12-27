# Battery percentage and charging status: capture plan (2026-12-26)

Goal: record the original Redragon M725-LIT app reading real battery level
and charging status over the 2.4 GHz receiver (and while charging), so the
`battery` CLI can be written from observed bytes and verified against the
original app's readout on both receiver and cable.

Safety rules for this task:

- Only requests actually seen in a capture will be sent by our tools. No byte
  values are invented.
- The exact request bytes (with checksum) are shown to the user and explicitly
  approved before the first send from `hidapi`.
- The original app is closed before our CLI touches the device.
- No firmware, bootloader, reset or other unknown commands.
- If a captured exchange is unclear, another capture is requested instead of
  guessing.
- Captures themselves are passive: only the original app talks to the mouse.

## 1. USB inventory

### Live receiver state (2026-12-26 ~19:52, dongle plugged in, cable unplugged)

`VID_320F&PID_226F` composite is present (`USB\VID_320F&PID_226F\5&242A2F40&0&1`,
hardware IDs `USB\VID_320F&PID_226F&REV_0102`, bus-reported description
`2.4G Wireless Receiver`). `PID_226E` is not present. Present collections:

| Collection | Live device | HyID / usage |
|---|---|---|
| MI_00 Col01 | HID Keyboard Device | keyboard collection |
| MI_00 Col02 | HID-compliant mouse | mouse collection |
| MI_00 Col03 | HID-compliant consumer control device | consumer collection |
| MI_00 Col04 | HID-compliant system controller | system collection |
| MI_00 Col05 | HID-compliant vendor-defined device | `UP:FF00_U:0000` |
| MI_00 Col06 | HID-compliant vendor-defined device | `UP:FF01_U:0000` |
| MI_01 Col01 | HID Keyboard Device | keyboard collection |
| MI_01 Col02 | HID-compliant vendor-defined device | `UP:FF1C_U:0092` (config collection) |

There is no MI_02 on the receiver. The config collection is the same
`0xFF1C/0x0092` usage as wired `PID_226E`.

### Earlier wired state (2026-12-26 ~19:18, cable plugged in, dongle absent)

`VID_320F&PID_226E` composite is present; receiver `VID_320F&PID_226F` is not.
Present HID collections:

| Collection | Present device |
|---|---|
| MI_00 Col01 | HID Keyboard Device |
| MI_00 Col02 | HID-compliant mouse |
| MI_00 Col03 | HID-compliant consumer control device |
| MI_00 Col04 | HID-compliant system controller |
| MI_00 Col05 | HID-compliant device |
| MI_01 Col01 | HID Keyboard Device |
| MI_01 Col02 | HID-compliant vendor-defined device (wired config collection, `0xFF1C/0x0092`) |
| MI_02 | HID-compliant vendor-defined device (MI_02 USB Input Device) |

### Receiver expectation (static OS residue only, unverified live)

Registry children of `USB\VID_320F&PID_226F` exist from earlier sessions:
composite with MI_00 collections Col01-Col06 and MI_01 collections
Col01/Col02 (mouse, keyboard and vendor HID collections). `PROTOCOL.md` lists
the receiver config collection as `0xFF1C/0x0092`, mode 2, 64-byte report ID
`0x04`, currently **GUESSED**. (Superseded by the live receiver state above.)

### Commands to run in each physical state

Run in a normal PowerShell window (no admin needed):

```powershell
Get-PnpDevice -PresentOnly |
  Where-Object { $_.InstanceId -match 'VID_320F' } |
  Sort-Object Class, InstanceId |
  Format-Table -AutoSize Status, Class, FriendlyName, InstanceId

Get-ChildItem 'HKLM:\SYSTEM\CurrentControlSet\Enum\USB\VID_320F*' |
  ForEach-Object { $_.PSChildName }

Get-ChildItem 'HKLM:\SYSTEM\CurrentControlSet\Enum\HID' |
  Where-Object { $_.PSChildName -match 'VID_320F' } |
  ForEach-Object { $_.PSChildName }
```

Required states:

| State | Cable | Receiver | Expect to see |
|---|---|---|---|
| A. Receiver only | unplugged | plugged | `VID_320F&PID_226F` present; `PID_226E` absent |
| B. Charging on receiver | plugged into mouse | plugged | likely `PID_226F` plus `PID_226E`; note which HID collection the app uses |
| C. Cable only (baseline) | plugged | unplugged | `VID_320F&PID_226E` as above |

Save the command output for each state alongside the captures.

## 2. Capture tooling on this machine

- USBPcap 1.5.4 service is running; `C:\Program Files\USBPcap\USBPcapCMD.exe`
  captures the root hub at `\\.\USBPcap1` (full-speed root hub used by all
  earlier captures in `captures/`).
- `C:\Program Files\Wireshark\tshark.exe` 5.0.1 reads pcap/pcapng, but Npcap
  `wpcap.dll` is not installed and Wireshark's `extcap` folder has no USBPcap
  extcap, so the Wireshark GUI cannot start a live USBPcap capture here.
- Proven live-capture path: `tools/capture/capture_host.ps1` (elevated once)
  drives `USBPcapCMD.exe -d \\.\USBPcap1 -o <name>.pcap -A -s 65535 -b 67108864`;
  `tools/capture/cap.ps1` sends `START <name>` / `STOP` / `EXIT`.
- Captured `.pcap` files open in Wireshark GUI (`File > Open`) or can be read
  with `tshark`.

## 3. Exact capture steps

Use distinct names: `battery_A_high_2g`, `battery_B_mid_2g`,
`battery_B_low_2g`, `battery_C_charging_2g`, `battery_D_wired_charging`.
Keep the original app closed until step 4 in each capture.

1. Plug in only the receiver (cable unplugged) and run the inventory commands
   from section 1; confirm `PID_226F` appears.
2. In an elevated PowerShell (Administrator) in the repo:

   ```powershell
   .\tools\capture\capture_host.ps1 -Root (Join-Path (Get-Location) 'captures\battery')
   ```

   Wait for `status.txt` to show `IDLE` (the host stays open).
3. In a normal PowerShell:

   ```powershell
   .\tools\capture\cap.ps1 start battery_A_high_2g -Root captures\battery
   ```

   Wait for `status: CAPTURING battery_A_high_2g ...`.
4. Launch the original Redragon app (`C:\Program Files (x86)\Redragon M725-LIT
   GAMING MOUSE\Redragon M725-LIT GAMING MOUSE.exe`), open the page that shows
   the mouse battery (the power indicator on the main screen), and write down:
   the displayed percentage, the charging/powered wording or icon, and the
   local time to the second.
5. Leave the app open on that page for 20-30 seconds so any periodic battery
   poll repeats. For the charging capture, plug/unplug the charging cable
   while the capture is running and note the time of each change.
6. Close the original app, then stop the capture:

   ```powershell
   .\tools\capture\cap.ps1 stop -Root captures\battery
   ```

   Wait for `status: IDLE stopped=battery_A_high_2g size=...`.
7. Repeat steps 3-6 for each state:

   | Capture | Physical setup | Original app reading |
   |---|---|---|
   | `battery_A_high_2g` | receiver only, battery near full | __% / not charging / time |
   | `battery_B_mid_2g` | receiver only, clearly lower charge (about 50-70%) | __% / not charging / time |
   | `battery_B_low_2g` | receiver only, clearly lower again (below 50% if reachable) | __% / not charging / time |
   | `battery_C_charging_2g` | receiver plugged, charging cable plugged into mouse, note plug/unplug times | __% / charging or powered / times |
   | `battery_D_wired_charging` | cable only, charging | __% / charging / time |

   At least two clearly different percentages while not charging, plus one
   charging capture on the receiver, are needed to derive scaling and the
   charging flag.
8. When finished, exit the elevated host from the normal PowerShell:

   ```powershell
   .\tools\capture\cap.ps1 exit -Root captures\battery
   ```

9. Copy the inventory command output for each state into
   `captures\battery\inventory.txt` (or send it in the reply) and list the
   display readings beside the capture names.

Wireshark-only alternative (if a machine has the USBPcap extcap or Npcap
installed): start Wireshark as Administrator, double-click the `USBPcap1`
interface (the root hub carrying the receiver), reproduce steps 4-6, stop with
the red square and save as `captures\battery\<name>.pcapng`. No display filter
is required; all root-hub traffic is small, and filtering while viewing is
enough.

## 4. Results so far (2026-12-26)

Checks: `captures\battery\inventory.txt`, `captures\battery\readings.txt`.
Raw captures and screenshots live in `captures\battery\`.

| Capture | State | Original app reading | Result |
|---|---|---|---|
| `battery_A_wake_probe_2g` | receiver only, first launch while receiver asleep | "Device not detected" dialog at 8 s | 0xAA handshakes every ~5 s; first four replies carried payload[0]=`0x00`; at 20.15 s the reply payload[0] became `0xFF`; app then ran its normal init and one `0x1A` len-2 poll (`61 00`). Receiver stays reachable while asleep but needs the handshake to wake. |
| `battery_A_high_2g` | receiver only, second launch (receiver awake) | **97%**, Wi-Fi logo, battery icon, **no charging bolt** (19:56:40, 19:56:56, 19:57:28) | App connected immediately. Init sequence = same framing/opcodes as wired, with `0xAA` handshakes before groups and 24-byte read chunks (mode 2): `op03` 24@0, `op07` 24@0/24/48/72/96 + 6@120, `op05` 1@0 + 24@0/24/48 + 14@72. Every ~10.1 s: `0xAA` handshake (reply payload[0]=`0xFF`), then `04 1C 00 1A 02 00 00 00` + 56 zeros; reply header echo + `61 00`. `0x61` = 97 decimal matches 97%; payload[1] = `0x00` matches "no charging bolt". `opAA` handshakes every ~3 s in between. |
| `battery_C_charging_2g` | receiver plugged, charging cable plugged into mouse during capture | before plug-in **96%**, Wi-Fi arcs, no bolt (20:19:43); after **100%**, filled battery icon, **no Wi-Fi arcs**, no bolt (20:21:12) | Receiver `PID_226F` (address 7) polled `60 00` (96%, state 0) x5 at 20:19:30-20:20:10. At 20:20:16.37 the charging cable plug-in enumerated wired `PID_226E` ("3-mode mouse", address 8); app switched to the wired config collection (`MI_01 Col02`, endpoints `0x05`/`0x82`), sent wired `op1A` only (no `opAA`) every 10 s: `60 01` (96%, state 1) x2 at 20:20:16/20, `60 02` (96%, state 2) x4 at 20:20:30-21:00, `64 02` (100%, state 2) at 20:21:10. Receiver config traffic stopped after 20:20:14. 59/59 64-byte OUT config requests have valid checksums. |
| `battery_D_wired_charging` | charging cable initially plugged (wired), unplugged ~20:33:57, replugged ~20:34:03 while original app stays open; receiver remains plugged | before unplug: **100%**, filled battery icon, no bolt; after replug: **97%**, **blue lightning-bolt battery icon**, no Wi-Fi arcs (crops at 20:34:12.9 and 20:34:24.4) | Before unplug, wired polls (address 8) at 20:32:10-20:33:00 returned `64 02` (100%, state 2) x6. After replug, wired re-enumerated (address 9) and polls at 20:34:10, 20:34:20, 20:34:30 returned `61 01` (97%, state 1) x3; receiver (address 7) only answered 4 `opAA` handshakes (one `00`, three `FF`), no receiver `op1A`. Confirms state 1 = blue lightning bolt (`powering.png`) live. |

Evidence files: `battery_A_high_2g.pcap`, `battery_A_high_2g_97pct.png`,
`battery_A_high_2g_97pct_crop.png`, `battery_A_wake_probe_2g.pcap`,
`battery_E_parity_2g_96pct.png` (original app at 20:12, after the CLI check),
`battery_C_charging_2g.pcap`,
`battery_C_charging_2g_before_96pct.png` (+ `_crop.png`),
`battery_C_charging_2g_after_100pct.png` (+ `_crop.png`),
`battery_D_wired_charging.pcap`,
`battery_D_wired_charging_97pct_charging.png` (+ `_crop.png`, + `_late.png`,
+ `_late_crop.png`).

Live CLI parity check (2026-12-26, receiver only, original app closed, after
explicit approval of the exact captured requests):
`cargo run -q -p m725-cli -- battery --link receiver --wake-timeout 30`
printed:

```
link: 2.4 GHz receiver (PID 0x226F)
battery: 96%
charging status: not charging
```

The original app, launched over the same receiver right afterwards, showed
**96%**, Wi-Fi logo, battery icon, **no charging bolt**
(`battery_E_parity_2g_96pct.png`). The 97% -> 96% difference is battery drain
between the two checks. Wired live CLI parity is recorded below (both links
confirmed).

Findings:
- On the receiver the battery query on the wire is the same `op1A` len-2
  request as wired (`04 1C 00 1A 02 00 00 00` + 56 zero bytes), preceded by the
  `0xAA` handshake `04 AA 00 AA 00 00 00 00` + 56 zero bytes. No 6-byte
  `op1A` request was seen in any wired capture or in the receiver capture
  (static code has a len-6 helper; this device does not use it on the wire).
- Receiver reply payload[0] is the battery percentage directly (0x61 = 97);
  payload[1] is the charging/power status (0x00 while not charging).
- The charging cable plug-in itself enumerates wired `PID_226E` and the app
  switches to it; receiver battery polling cannot be captured while charging
  because the mouse leaves the receiver link. In `battery_C_charging_2g`
  state 1 (`60 01`, charging at 96%) lasted ~14 s, then state 2 (`60 02` at
  96%, then `64 02` at 100%) followed. In `battery_D_wired_charging`, state 1
  (`61 01`, 97%) persisted across 3 polls for >20 s after replug and the app
  showed the blue lightning-bolt battery icon (`powering.png`) live, so the
  brief C state-1 window was not a fixed timer.
- Wired captures 01/02 show the same len-2 poll with reply payloads
  `63 01` (99%, state 1) -> `64 01` (100%, state 1) -> `64 02` (100%, state 2)
  and later captures stay `64 02`. Static UI code maps 0/1/2 to
  `power/powered.png`, `power/powering.png` (lightning bolt), `power/power.png`.
  All three states are now confirmed against the live UI: state 0 at 96/97%
  with Wi-Fi arcs and no bolt; state 1 at 97% with blue lightning bolt and no
  Wi-Fi arcs (`battery_D_wired_charging`); state 2 at 100% with filled battery,
  no bolt, no Wi-Fi arcs (`battery_C_charging_2g`).

Still needed:
1. A clearly lower receiver percentage (`battery_B_mid_2g` / `battery_B_low_2g`)
   when the battery drains below 96%, to confirm the linear scaling over a
   second point.
2. Inventory and readings for future captures; the charging-state inventory
   and readings are already appended to `inventory.txt` / `readings.txt`.

Live CLI parity (both links confirmed):
- Receiver only, original app closed: `battery --link receiver` printed 96% /
  not charging; original app then showed 96% with Wi-Fi arcs and no bolt.
- Charging cable + receiver plugged in: `battery --link wired` and `battery`
  (auto) printed `wired (PID 0x226E)`, 100% / fully charged, matching the
  original app's 100% filled-battery (state 2) display after wired reply
  `64 02`; `auto` correctly preferred wired while both were present.

## 5. What happens after the captures arrive

1. Parse each pcap with tshark for interrupt IN/OUT transfers with payload
   (`usb.data_len`), separate receiver `PID_226F` and wired `PID_226E`
   traffic, and list candidate request/reply pairs around the times the
   original app displayed or changed the battery reading.
2. Identify the battery request bytes, reply layout, percentage scaling and
   charging flag; cross-check against the static analysis of the original app.
3. Update `PROTOCOL.md` with the observed request/reply formats, percentage
   formula and charging flag, each marked **CONFIRMED** (seen in the capture)
   or **GUESSED** (not yet established).
4. Show the exact request bytes and checksum to the user and wait for explicit
   approval before the first `hidapi` send. The original app must be closed.
5. Implement `battery` in `crates/m725-cli` (using `hidapi`) with receiver and
   cable selection, sleeping-mouse retry, and unit tests built from the
   captured replies. Verify the CLI reading matches the original app's
   percentage and charging status on both receiver and cable.
