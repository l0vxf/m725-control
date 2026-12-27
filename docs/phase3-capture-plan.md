# Phase 3 – capture plan and live state

Goal: record real USB traffic of the original Redragon M725-LIT app talking to the
wired mouse, one setting per capture, two or more values per setting, saved as pcap
in `captures/`. No custom software writes to the mouse in this phase.

## Safety / preconditions

- [x] Profile backup before any experiment: `captures/backup_profile_before_phase3/`
      (copy of `%LOCALAPPDATA%\Redragon M725-LIT GAMING MOUSE\`, 19 files, 482 284 B).
      Current profile JSON: `mouse\2026_10_25_22_50_56_477.Json`, SHA256
      `59587A704B1E71917A535BDDFDD6AF827025AF6FF32D8ED04E356FC87A5C4553`.
- [x] Redragon app not running.
- [x] Capture tools: `C:\Program Files\USBPcap\USBPcapCMD.exe` 1.5.4 and
      `C:\Program Files\Wireshark\tshark.exe` (Npcap is not installed; tshark is
      used only to read pcaps, not to capture).
- Capture host scripts: `tools/capture/capture_host.ps1` (elevated, runs USBPcapCMD on
  request) and `tools/capture/cap.ps1` (non-elevated start/stop client).

## Step 0 – attach USBPcap (one-time, done around 2026-12-25 16:25)

Findings:
- USBPcap was installed after the previous boot; service was STOPPED, filter not in any
  root-hub stack, so `\\.\USBPcap1` did not exist. `sc start USBPcap` alone starts the
  driver service (state RUNNING) but still creates no control device — the filter must be
  loaded through the USB root-hub stack.
- Machine has a single USB root hub: `USB\ROOT_HUB30\4&3AF0ECE5&0&0`
  (Intel xHCI `PCI\VEN_8086&DEV_51ED`). Mouse composite device:
  `USB\VID_320F&PID_226E\5&242A2F40&0&1` on Port_#0001.
- Decision: **reboot Windows** so the USB class UpperFilter `USBPcap` attaches to the
  root hub at boot. After reboot the first elevated capture-host launch verifies
  `\\.\USBPcap1` is openable.

After reboot:
1. Do **not** launch the Redragon app yet.
2. Resume session and report "rebooted".
3. Agent relaunches `tools/capture/capture_host.ps1` (UAC once). Host log must list
   `\\.\USBPcap1` under "openable control devices".
4. Sanity capture `00_idle_closed` (~3 s, app closed): should contain HID interrupt IN
   traffic from the mouse (and no 64-byte config reports). Stop and check pcap is
   non-empty and readable by tshark. This also confirms USBPcap works on this xHCI hub.

## Step 1 – app launch / initial read sequence

- Start `01_app_launch`; user launches the installed app
  (`C:\Program Files (x86)\Redragon M725-LIT GAMING MOUSE\Redragon M725-LIT GAMING MOUSE.exe`
  or its Start Menu shortcut), mouse page open, wait ~2–3 s; stop.
- Analyse in tshark/pcap: identify report ID 0x04 64-byte OUT/IN pairs, opcode echo,
  reply status byte, initial op 0x01/0x03/0x07 read sequence and the 34-byte block
  contents (expected to contain current DPI stages etc.).

## Step 2 – one setting per capture (two or more values each)

For every experiment: start capture -> user performs exactly one action in the app ->
wait 2 s -> stop capture. Restore changed values afterwards (also captured where useful).

Planned set (order refined after Step 1):
- [x] Active DPI stage switch (`02_dpi_active_stage`, `05_active_stage_cycle`).
- [x] DPI value change (`03_dpi_value`).
- [x] Polling rate (`04_polling`: 500 -> 1000 -> 500 Hz).
- [x] DPI preset enable/disable (`06_dpi_toggle`, `07_dpi_toggle_more`).
- [x] Button mapping (`08_button_map`: Forward side button -> DPI Cycle ->
      Left click -> original Forward).
- [x] Lighting/RGB: the UI has no lighting page or light modes for this device;
      the LED colour is fixed per DPI preset and stored in the 86-byte block.
      Cycling the 5 presets was captured in `05_active_stage_cycle`.
- Remaining profile fields from `Mouse.json` (sleep, debounce, LOD, etc.):
  present in the 86-byte tail but not field-verified by a UI change; Phase 5
  scope is read settings + DPI/polling/RGB/button mapping, so no capture was
  taken for them.

User-facing controls for each capture:
- Agent: `tools\capture\cap.ps1 start <name>` / `stop`.
- User: performs the UI action when told, replies "done", and waits for next step.

## Step 3 - close-out

- [x] Restore original settings: each capture's restore write was verified
      against the pre-change block (active preset 3, polling 500 Hz, preset 3
      DPI, all presets enabled, side button original). Note: profile fields
      changed between captures outside the experiments (see
      `docs/phase3-findings.md` section 9); backup is untouched.
- [x] Save pcaps to `captures/`; index in `captures/INDEX.md`; findings in
      `docs/phase3-findings.md`.
- [x] Stop and close the elevated host (`cap.ps1 exit`). USBPcap service can be
      left as is (it is part of the installed USBPcap driver) or stopped with
      `sc stop USBPcap` from an elevated prompt if user wants; filter remains
      registered in USB class UpperFilters.

## Status

- Phase 3 capture complete 2026-12-25.
- Phase 4 complete 2026-12-25: `PROTOCOL.md` written from the captures (with
  CONFIRMED / GUESSED labels and wire test vectors; 19 complete vectors in the
  appendix checked byte-exact against the captures and checksum-valid).
- Next: Phase 5 (`Cargo` workspace: protocol crate + CLI), awaiting user
  go-ahead.
