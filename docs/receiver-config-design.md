# 2.4 GHz receiver configuration support — design

Status: **implemented and live-verified over the 2.4 GHz receiver**
(2026-12-26) — see `PROTOCOL.md` 5.6 ("Live verification"),
`docs/phase6-gui.md` ("2.4 GHz receiver support") and
`docs/superpowers/plans/2026-12-26-receiver-config-ledger.md`. The original
proposal text below is kept as written (historical context; statements such as
"not implemented" describe the state before implementation).
Status at proposal time: proposed, awaiting approval (2026-12-26).
Chosen approach (user, 2026-12-26): **evidence-first** — capture the original
app writing settings over the 2.4 GHz dongle, then implement receiver
configuration in the shared crates and `m725-gui`.

## Context

- `m725-gui` currently connects through `open_configured()`, which only selects
  wired `PID 0x226E`. With only the 2.4 GHz receiver (`PID 0x226F`) attached,
  the app remains in “Mouse not connected”.
- Receiver battery polling already works (`m725-cli battery --link receiver`),
  and the receiver's config **read** traffic is captured in
  `captures/battery/battery_A_high_2g.pcap`: mode 2 with 24-byte chunks and
  `opAA` wake handshakes before command groups.
- Receiver **writes** (`op06` settings, `op09` key map) were never captured.
  The project rule is to send only wire-confirmed request shapes. Shipping
  receiver writes from assumption would break that rule.
- The original app itself uses the dongle config interface when the charging
  cable is absent and switches to wired `PID 0x226E` when the cable appears.

## Scope

In scope:
1. One passive capture of the original app changing a reversible setting and
   a button mapping over the dongle, to confirm the mode-2 write recipe
   (chunk sizes, `opAA` placement, read/chunk prelude, read-back behaviour).
2. Receiver transfer mode in `m725-protocol` / `m725-device`: per-link
   captured chunk shapes, receiver handshake/wake handling, receiver timeout.
3. `m725-gui`: automatic link selection (wired when present, else receiver),
   reads and Apply (settings + key map) over the receiver with the existing
   read-back verification and warnings, and a small connection-type label in
   the existing graphite/silver UI.
4. `m725-cli` configuration commands gain the same auto link selection and a
   `--link auto|wired|receiver` override (as `battery` already has) so the
   receiver path can be dry-run and live-verified from the console.
5. Documentation and evidence updates (`PROTOCOL.md`, `PRODUCT.md`,
   `docs/phase6-gui.md`, capture plan/index/readings).

Out of scope:
- New opcodes or unconfirmed commands (macro/shoot opcodes `0x0A/0x0B/0x12/
  0x15/0x17/0x1B/0x1C`, `0x04`, firmware/bootloader/reset).
- Receiver writes if the capture does not show them; that branch would stop
  and report before implementing an assumed write.
- Physical device redesign, lighting protocol changes, installer work.
- Any hardware write without showing exact bytes and getting explicit
  approval, and the original app is closed during replacement-app writes.

## Capture phase (before code changes that depend on it)

Use the existing passive capture pipeline (`capture_host.ps1` elevated,
`tools/capture/cap.ps1`) with the receiver plugged in, charging cable
unplugged, and original app open. User changes one reversible setting (e.g.
polling rate or DPI) and, if feasible, one button mapping, then restores them
while the capture runs. Screenshots before/after show the original app's
receiver link.

Record for both settings (`op06`) and key map (`op09`):
- request opcode/length/offset sequence, exact chunk sizes and padding;
- `opAA` handshakes and where they occur relative to `op01`/reads/writes/`op02`;
- `op03` prelude reads before a key-map write (wired app reads descriptor
  twice) and whether they use 24-byte chunks;
- reply status/echoes, read-back results, and whether the stale key-map
  read-back quirk (`op07` returning the previous block) also occurs on the
  receiver;
- timing gaps and any retries/timeouts.

Capture artifacts go under `captures/` with a new index row and notes in
`PROTOCOL.md`. If the capture cannot confirm a write recipe, the
corresponding receiver write path is not implemented.

## Design

### 1. Protocol (`m725-protocol`)

- Add a transfer-mode concept (`Wired` = mode 1, 56-byte max chunks;
  `Receiver` = mode 2, 24-byte max chunks) owned by the protocol crate.
- Add receiver request builders only for shapes confirmed by the capture:
  - reads already confirmed: descriptor `24@0 + 10@24`; settings `1@0, 24@0,
    24@24, 24@48, 14@72`; key map `24@0, 24@24, 24@48, 24@72, 24@96, 6@120`;
  - writes: exact chunks from the new capture (expected by analogy only;
    **not** added until observed).
- Replace the single global allowlist with per-mode captured-shape checks
  so a mode-1 shape cannot be sent on receiver sessions and vice versa.
  Existing wired shapes stay unchanged.
- Keep checksum/payload encoding centralized; zero padding and checksum over
  the full 64-byte request remain.
- Tests: builders produce captured bytes; allowlist accepts all observed
  shapes and rejects unobserved ones per mode; checksum tests unchanged.

### 2. Session and device (`m725-device`)

- `Link<T>` carries its `LinkKind` (wired/receiver). Constructors: wired
  default (`Link::new`) plus `Link::for_link(transport, kind)`; per-command
  session methods choose the mode's builders and allowlist.
- Receiver sequences follow the captured order, including `opAA` before
  command groups; `opAA` reply `0xFF` means awake, `0x00` means asleep.
- Add a shared receiver wake helper (`handshake` retry on `0x00`/timeout,
  500 ms pause, caller-supplied deadline) used by GUI/CLI so a sleeping mouse
  is retried like the existing `battery` loop. Wired never retries.
- Receiver per-transfer timeout defaults to the static-analysis 5000 ms;
  wired remains 1000 ms. (Host-side timeout, not a wire command.)
- `open_config(preference: LinkPreference) -> (HidTransport, LinkKind)`:
  `Auto` prefers wired when its config collection is present, otherwise the
  receiver; `Wired`/`Receiver` are explicit. `battery` keeps its existing
  semantics and can share the same open helper.
- Tests with mock transports verify exact request order bytes for receiver
  reads/writes, handshake retry/abort, per-mode shape rejection, and no
  `op02` after a failed chunk.

### 3. CLI (`m725-cli`)

- Configuration commands (`read`, `backup`, `restore`, settings write
  commands, `keymap`) open with `LinkPreference::Auto` and accept a
  `--link auto|wired|receiver` override (default `auto`), using the same
  `Link::for_link`.
- Dry-run output remains the exact 64-byte packet display; `--apply` keeps
  its read-back verification. Receiver wake waits print an honest progress
  line if needed.
- `battery` behavior and tests remain unchanged (it already has `--link`).

### 4. GUI (`m725-gui`)

- `HidSource::connect` returns the detected link kind and a `HidSession` over
  `Link::for_link(transport, kind)`. `DemoSource` reports wired/demo.
- Worker exposes the active link (e.g. a `LinkKind` field on refreshed/applied
  events or session trait) so the UI can show connection type.
- Refresh/Apply/read-back logic stays shared and unchanged in flow: Apply
  writes settings/key map over the receiver, reads back and reports the same
  verdicts/warnings. If the receiver capture confirms the stale key-map
  read-back quirk, the existing warning applies automatically.
- UI: update the connected pill/status wording to distinguish
  `USB cable` vs `2.4 GHz receiver` (no new pages or controls). All existing
  layout constraints stay: 4/8/12/16/24/32 spacing, 24/14/12 type, 16 px icons
  at 1.6 px stroke, 40 px controls, pinned graphite/silver palette, no
  `.impeccable`.
- Disconnected state stays for neither link present; with both present the
  GUI uses wired, matching the original app. Each command opens a fresh
  device handle, so plug/unplug is picked up on the next Refresh/Apply.
- Wait state: while the receiver handshake retries, the worker reports a
  clear busy message (receiver wake retry bounded, same default timeout as
  the CLI, 30 s) rather than hanging silently.
- Tests: worker tests with a fake receiver source (read, apply, link
  reporting), GUI helper tests for connection label; existing 91 GUI tests
  and layout/regression checks stay green.

### 5. Live verification (after explicit approval per write)

1. Original app closed, receiver only attached.
2. CLI dry-run prints receiver write packets; after approval `--apply`,
   read-back verification, then original app opened over the dongle and
   screenshotted showing the changed setting; revert and re-verify.
3. `m725-gui` launched over the receiver: reads the snapshot, shows the
   receiver connection label, performs an approved edit + Apply, read-back
   succeeds, and the original app (after closing GUI) reflects the change.
4. Cable re-attached: GUI/CLI auto-switch to wired; receiver-only again:
   auto-switch back. Cleanup: original app and GUI closed, no capture host or
   USBPcap processes left.

## Documentation

- `PROTOCOL.md`: receiver write recipe and confirmed chunk table; remove
  “receiver config not implemented”; update evidence notes and remaining
  gaps.
- `PRODUCT.md`: receiver support status.
- `docs/phase6-gui.md`: GUI receiver support note and verification evidence.
- `captures/INDEX.md` + readings: new capture row/notes.
- This design doc stays as the decision record.

## Risks and open questions

- Receiver writes may use different chunking, extra prelude reads, or
  handshakes than guessed; the capture decides. If writes are rejected or
  behave differently, implementation stops at read-only receiver support
  until the protocol is understood.
- Wake timing while the mouse sleeps: retry loop bounds are a host-side
  policy; the wire `opAA`/`FF` handshake is already confirmed.
- Key-map read-back staleness on receiver is unknown until the capture.
- 5000 ms receiver timeout is static-analysis-derived (GUESSED), not observed.
