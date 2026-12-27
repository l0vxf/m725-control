# 2.4 GHz Receiver Configuration Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [x]`) syntax for tracking.

**Goal:** Make `m725-cli` and `m725-gui` read and configure the Redragon M725-LIT over the 2.4 GHz receiver (PID `0x226F`) with the captured mode-2 recipes, while keeping wired support and every existing safety rule intact.

**Architecture:** Add a protocol-owned `TransferMode` (`Wired` / `Receiver`) with per-mode chunk builders and per-mode captured-shape allowlists. `Link<T>` carries its `LinkKind`, selects the matching sequences and timeout, and gains a shared bounded wake-retry helper. The CLI and GUI worker open through `open_config(LinkPreference)`, use the shared wake helper, and report the active link; the GUI shows `USB cable` vs `2.4 GHz receiver`.

**Tech Stack:** Rust workspace (`m725-protocol`, `m725-device`, `m725-cli`, `m725-gui`), clap 4, `hidapi`, eframe/egui 0.38.1, PowerShell capture/verification tooling.

**Spec:** `docs/receiver-config-design.md`; capture evidence is recorded in `PROTOCOL.md` section 5.6 and `captures/INDEX.md` (captures `receiver_write_2g` and `receiver_keymap_2g`).

## Global Constraints

- Only wire-confirmed requests may be sent. Receiver write shapes come only from `captures/receiver-config/receiver_write_2g.pcap` and `receiver_keymap_2g.pcap`; never add an uncaptured opcode or chunk shape.
- Every replacement-app hardware write needs the exact bytes shown and explicit user approval first. The original Redragon app must be closed during replacement-app writes. No firmware/bootloader/reset/unknown opcodes; never invent bytes.
- Per-mode allowlists: a wired (mode-1) shape must be rejected on a receiver session and a receiver (mode-2) shape rejected on a wired session. `opAA` is receiver-only (`battery_A_wake_probe_2g`, `battery_A_high_2g`, and the receiver captures); wired captures never contain `opAA`.
- Keep zero padding and checksum over the full 64-byte request. The captured receiver final `op06 14@72` chunk had stale non-zero padding at indices 22, 30, 31 (`03 03 03`); our builder zero-pads and checksums the zero-padded report (final header `04 76 00 06 0e 48 00 00` instead of captured `04 7f 00 06 0e 48 00 00`). Live acceptance of zero padding on the receiver is unverified until Task 7.
- Receiver per-transfer timeout defaults to 5000 ms (static mode 2, GUESSED as a host timeout); wired stays 1000 ms. Wake retry pause is 500 ms; wake timeout default is 30 s. Wired never retries.
- The repository is **not a git repository**: do not run `git add`/`git commit`. Treat each Commit step as a checkpoint: run the listed tests and record their result.
- UI constraints stay: changes in `crates/m725-gui` only; spacing 4/8/12/16/24/32 px; type 24/14/12 px; 16 px icons at 1.6 px stroke; 40 px controls; pinned graphite/silver palette; no `.impeccable`; no `m725-gui` process left running. No new pages or controls; preserve existing edit flows, safety, and reset behavior.
- Battery command behavior and its existing tests stay unchanged (already has `--link` and wake retry behavior).
- Do not implement receiver writes if live verification in Task 7 rejects them; stop and report instead of guessing (design risk clause).

## Review Focus

1. **Explicit `--link wired` / `--link receiver` must not fall back to the other link.** `Auto` prefers wired when both exist, else receiver; explicit preferences error with the existing `NotFound` message when absent. Owned by Task 2 (`select_config_link` tests) and Task 3 (`--link` parse tests).
2. **Cross-mode shape rejection and no `opAA` on wired.** A receiver session must reject mode-1 chunks and a wired session must reject `opAA` / mode-2 chunks before any I/O. Owned by Task 1 allowlist tests and Task 2 `transact` tests.
3. **Failed wake handshake or chunk must abort immediately.** No later chunks, no `op02`, no further `opAA` after a failed write chunk; a sleeping `0x00` handshake reply stops before the next request. Owned by Task 2 receiver sequence abort tests.
4. **Sleeping receiver must not hang or silently fail.** Refresh/Apply retry bounded with a visible `Busy` message, then return the real error after the deadline; wired fails immediately. Owned by Task 2 `retry_while_waking` deadline/wired tests and Task 4 worker wake-event tests.
5. **Link can change between commands (plug/unplug) and receiver key-map read-back may be stale.** Each GUI command reconnects and refreshes the reported link label; Apply uses the newly detected link; receiver stale-keymap read-back takes the existing warning path. Owned by Task 4 tests (link switch + receiver stale read-back) and Task 5 label tests.

---

### Task 1: Protocol transfer modes, receiver builders, per-mode allowlist

**Files:**
- Modify: `crates/m725-protocol/src/ops.rs`
- Modify: `crates/m725-protocol/src/lib.rs` (exports and module-doc safety model)
- Modify: `crates/m725-protocol/tests/ops.rs`
- Modify: `crates/m725-protocol/tests/captured.rs` (the one `is_captured_shape` call)

**Interfaces:**
- Consumes: existing `request(opcode, offset, payload)` helper, `build_request`, existing wired builders.
- Produces:
  - `pub enum TransferMode { Wired, Receiver }` (derive `Debug, Clone, Copy, PartialEq, Eq`)
  - `pub fn read_descriptor_for(mode: TransferMode) -> Vec<[u8; REPORT_LEN]>`
  - `pub fn read_settings_chunks_for(mode: TransferMode) -> Vec<[u8; REPORT_LEN]>`
  - `pub fn write_settings_chunks_for(block: &[u8; SETTINGS_LEN], mode: TransferMode) -> Vec<[u8; REPORT_LEN]>`
  - `pub fn read_keymap_chunks_for(mode: TransferMode) -> Vec<[u8; REPORT_LEN]>`
  - `pub fn write_keymap_chunks_for(block: &[u8; KEYMAP_LEN], mode: TransferMode) -> Vec<[u8; REPORT_LEN]>`
  - `pub fn is_captured_shape(mode: TransferMode, opcode: u8, len: u8, offset: u16) -> bool` (replaces the 3-arg function)
  - Existing wired helpers `read_descriptor()`, `read_settings_chunks()`, `write_settings_chunks()`, `read_keymap_chunks()`, `write_keymap_chunks()` keep their signatures and bytes.

**Exact receiver shapes (from `PROTOCOL.md` 5.6, `battery_A_high_2g`, `receiver_write_2g`, `receiver_keymap_2g`):**

- Reads: `op03`: `24@0`, `10@24`; `op05`: `1@0`, `24@0`, `24@24`, `24@48`, `14@72`; `op07`: `24@0`, `24@24`, `24@48`, `24@72`, `24@96`, `6@120` (all-zero payloads; headers are checksum-validated).
- Writes: `op06`: `24@0`, `24@24`, `24@48`, `14@72`; `op09`: `24@0`, `24@24`, `24@48`, `24@72`, `24@96`, `6@120`; each chunk is `[8+len, 64]` zero-padded and checksummed over all 64 bytes.
- `_for(TransferMode::Wired)` returns the same frames as the existing wired builders (descriptor: single `34@0`).

- [x] **Step 1: Write failing tests in `crates/m725-protocol/tests/ops.rs`**

Add:
- `receiver_read_builders_match_captured_headers_and_order`: assert `read_descriptor_for(Receiver)` is 2 frames with first 8 bytes `04 1b 00 03 18 00 00 00`, `04 25 00 03 0a 18 00 00`; `read_settings_chunks_for(Receiver)` has 5 frames with headers `04 06 00 05 01 00 00 00`, `04 1d 00 05 18 00 00 00`, `04 35 00 05 18 18 00 00`, `04 4d 00 05 18 30 00 00`, `04 5b 00 05 0e 48 00 00`; `read_keymap_chunks_for(Receiver)` has 6 frames with headers `04 1f 00 07 18 00 00 00`, `04 37 00 07 18 18 00 00`, `04 4f 00 07 18 30 00 00`, `04 67 00 07 18 48 00 00`, `04 7f 00 07 18 60 00 00`, `04 85 00 07 06 78 00 00`. Assert every frame has zero payload/padding and valid checksum via `parse_request`.
- `receiver_write_settings_chunks_match_captured_first_write_with_zero_padding`: use the 86-byte first-write block from `PROTOCOL.md` 5.6 (baseline `WRITE_BLOCK` with byte 11 changed from `02` to `03`). Call `write_settings_chunks_for(&block, Receiver)`; assert 4 chunks with lengths/offsets `(24,0),(24,24),(24,48),(14,72)`, headers `04 ca 02 06 18 00 00 00`, `04 e3 03 06 18 18 00 00`, `04 10 05 06 18 30 00 00`, `04 76 00 06 0e 48 00 00`; joined payloads equal the block; every chunk's bytes after `8+len` are zero; every checksum valid. (The captured final chunk header was `04 7f ...` because of stale padding; our zero-padded one is `04 76 ...`.)
- `receiver_write_keymap_chunks_match_captured_writes`: build write-1 keymap (baseline keymap with record 3 = `10 01 00`). Assert 6 chunks with `(len, offset)` `(24,0),(24,24),(24,48),(24,72),(24,96),(6,120)` and headers `04 38 02 09 18 00 00 00`, `04 39 00 09 18 18 00 00`, `04 51 00 09 18 30 00 00`, `04 69 00 09 18 48 00 00`, `04 81 00 09 18 60 00 00`, `04 87 00 09 06 78 00 00`; first payload equals `100100100400100200100100100800130300a03000a03100`; chunks 2..6 payloads are zero; all padding zero and checksums valid. Repeat with record 3 = `10 10 00` and assert only chunk 0 header/payload changes to `04 47 02 09 18 00 00 00` and `...101000...`.
- `is_captured_shape_is_per_mode`: for `TransferMode::Wired` accept the existing wired list (including `OP_BEGIN 0@0`, `OP_END 0@0`, `OP_POLL 2@0`) and reject `OP_HANDSHAKE 0@0` plus every receiver-only shape (`op03 24@0`, `op05 1@0`, `op06 24@0`, `op09 24@0`, `op07 6@120`); for `TransferMode::Receiver` accept `OP_BEGIN/OP_END/OP_POLL`, `OP_HANDSHAKE 0@0`, and all receiver read/write shapes above, and reject every wired chunk shape (`op03 34@0`, `op05 56@0`, `op05 30@56`, `op06 56@0`, `op06 30@56`, `op07 56@0`, `op07 14@112`, `op09 56@0`, `op09 14@112`) and unknown opcodes (`0x04`, `0x15`, etc.).
- Update existing tests that call `is_captured_shape` to pass `TransferMode::Wired`, and update `op15_and_macro_codes...` to check both modes.

- [x] **Step 2: Run tests to verify failure**

Run: `cargo test -p m725-protocol`
Expected: compile failure (missing `TransferMode` / `_for` functions / arity mismatch on `is_captured_shape`).

- [x] **Step 3: Implement in `crates/m725-protocol/src/ops.rs` and export in `src/lib.rs`**

Implement `TransferMode`, the five `_for` functions (receiver arms use `request(OP_..., offset, &[0u8; len])` or block slices with the existing `request` helper; wired arms return the existing frames), and `is_captured_shape(mode, opcode, len, offset)` with the mode tables above. Keep existing wired helper functions delegating or unchanged. Update the module-level safety doc in `lib.rs` to say receiver reads/writes use the captured mode-2 chunks and that `opAA` is receiver-only. Export `TransferMode` and the new functions from `lib.rs`.

- [x] **Step 4: Run protocol tests to verify pass**

Run: `cargo test -p m725-protocol`
Expected: all tests pass, including `captured.rs` with `TransferMode::Wired`.

- [x] **Step 5: Checkpoint**

Run: `cargo check -p m725-protocol --all-targets`. Record pass; no git commit (repo is not a git repo).

---

### Task 2: Device layer receiver recipes, per-link timeout, wake helper, `open_config`

**Files:**
- Modify: `crates/m725-device/src/session.rs`
- Modify: `crates/m725-device/src/hid.rs`
- Modify: `crates/m725-device/src/lib.rs`
- Modify: `crates/m725-device/tests/session.rs`
- Modify: `crates/m725-device/tests/selection.rs`

**Interfaces:**
- Consumes: Task 1's `TransferMode`, `*_for` builders, `is_captured_shape(mode, ...)`.
- Produces:
  - `LinkKind::transfer_mode(self) -> TransferMode` (`Wired => Wired`, `Receiver => Receiver`)
  - `pub const RECEIVER_TIMEOUT_MS: i32 = 5000;`
  - `pub const WAKE_RETRY_PAUSE: std::time::Duration = std::time::Duration::from_millis(500);`
  - `pub const DEFAULT_WAKE_TIMEOUT_SECS: u64 = 30;`
  - `Link::for_link(transport: T, kind: LinkKind) -> Self` (sets timeout 1000 for Wired, 5000 for Receiver; `with_timeout` still overrides); `Link::new(transport)` equals `for_link(transport, LinkKind::Wired)`; `pub fn kind(&self) -> LinkKind`.
  - `pub fn is_wake_retryable(kind: LinkKind, err: &SessionError) -> bool` (Receiver and `HandshakeRejected {..}` or `Timeout` only)
  - `pub fn retry_while_waking<T, F>(kind: LinkKind, deadline: std::time::Instant, pause: std::time::Duration, on_retry: impl FnMut(&SessionError), op: F) -> Result<T, SessionError> where F: FnMut() -> Result<T, SessionError>` (calls `op`; on wake-retryable error and `Instant::now() < deadline` calls `on_retry(&err)` then sleeps `pause` and retries; otherwise returns result)
  - `pub fn open_config(preference: LinkPreference) -> Result<(HidTransport, LinkKind), DeviceError>` in `hid.rs`; `open_battery` delegates to it and keeps existing behavior; `open_configured()` delegates to `open_config(LinkPreference::Wired)` and returns just `HidTransport` (kept for any remaining caller, wired-only)
  - Pure helper in `hid.rs`: `pub(crate) fn select_config_link(preference: LinkPreference, wired: Option<usize>, receiver: Option<usize>) -> Result<(usize, LinkKind), DeviceError>` used by `open_config` and unit-tested in `tests/selection.rs` via a small `#[cfg(test)]`-free public path or re-export; keep it `pub fn` for tests (`m725_device::hid::select_config_link`).

**Receiver sequences to implement in `Link` (all captured in `PROTOCOL.md` 5.6; every request goes through `exchange_raw`, which validates per-mode allowlist):**

- `read_descriptor`: Wired = single `op03 34@0`. Receiver = `handshake()`, then `op03 24@0` + `op03 10@24`, assemble `[0..24]` + `[24..34]`.
- `read_settings`: Wired unchanged. Receiver = `handshake()`, then `op05` chunks `1@0`, `24@0`, `24@24`, `24@48`, `14@72`; assemble 86 bytes: byte 0 from `1@0`, then copy `24@0` into `[0..24]`, `24@24` into `[24..48]`, `24@48` into `[48..72]`, `14@72` into `[72..86]`.
- `read_keymap`: Wired unchanged (`begin`, chunks, `end`). Receiver = `handshake()`, `begin()`, `op07` chunks `24@0, 24@24, 24@48, 24@72, 24@96, 6@120`, `end()` (no handshake before `end`, matching `battery_A_high_2g` frames 41-47).
- `read_all`: Wired unchanged. Receiver = `handshake()`, `begin()`, descriptor chunks (no extra handshake inside the group), keymap chunks, `end()`, `handshake()`, settings chunks (no extra handshake before `end`) — matching `battery_A_high_2g` frames 1-71 apart from its extra periodic idle `opAA` before `op01`.
- `write_settings`: Wired unchanged. Receiver = `handshake()`, `begin()`, `handshake()`, `op06` chunks `24@0, 24@24, 24@48, 14@72` from `write_settings_chunks_for(&block.write_bytes(), Receiver)`, `handshake()`, `end()`.
- `write_keymap`: Wired unchanged (two descriptor reads with 40 ms gaps, begin, chunks, end). Receiver = `handshake()`, descriptor chunks (`24@0`, `10@24`), `handshake()`, descriptor chunks, `handshake()`, `begin()`, `handshake()`, `op09` chunks `24@0, 24@24, 24@48, 24@72, 24@96, 6@120`, `handshake()`, `end()`. Put a 40 ms gap between consecutive requests (the receiver capture spaced requests ~30-47 ms apart), mirroring the existing wired key-map gap.
- On any failed handshake or chunk, return the error immediately; send no later handshake, chunk, or `end` (`op02`). Existing `exchange_raw` retry (3 attempts on timeout/mismatch) stays; non-zero status aborts immediately.

- [x] **Step 1: Write failing tests in `crates/m725-device/tests/session.rs` and `tests/selection.rs`**

Session tests (use `Link::for_link(transport, LinkKind::Receiver)` and scripted replies built with `reply_with` / captured header echo; include valid receiver data blocks in the replies):
- `receiver_link_uses_5000ms_timeout_and_wired_uses_1000ms`: `Link::new(t).timeout_ms() == 1000`; `Link::for_link(t, Receiver).timeout_ms() == 5000`; `with_timeout` overrides.
- `receiver_read_all_sends_captured_mode2_sequence`: script replies for `opAA FF`, `op01`, `op03 24@0` (first 24 descriptor bytes), `op03 10@24` (remaining 10), `op07` × 6 (keymap source chunked in 24/24/24/24/24/6), `op02`, `opAA FF`, `op05 1@0` (`00`), `op05 24@0/24@24/24@48/14@72` (baseline settings), then assert returned snapshot equals baseline blocks, every timeout was 5000, and `writes` equals the exact frame list `[handshake, begin, op03 24@0, op03 10@24, op07 24@0, op07 24@24, op07 24@48, op07 24@72, op07 24@96, op07 6@120, end, handshake, op05 1@0, op05 24@0, op05 24@24, op05 24@48, op05 14@72]`.
- `receiver_write_settings_sends_captured_handshake_groups`: script `opAA FF`, `op01`, `opAA FF`, replies echoing each of the 4 `op06` chunks, `opAA FF`, `op02`; assert exact 9-frame write list matches `[handshake, begin, handshake, op06 24@0, op06 24@24, op06 24@48, op06 14@72, handshake, end]` and payload is `block.write_bytes()` split 24/24/24/14.
- `receiver_write_keymap_sends_two_descriptor_preludes_and_six_chunks`: script the 17-request sequence; assert writes exactly `[handshake, op03 24@0, op03 10@24, handshake, op03 24@0, op03 10@24, handshake, begin, handshake, op09 24@0, op09 24@24, op09 24@48, op09 24@72, op09 24@96, op09 6@120, handshake, end]` and chunk payloads join to the 126-byte keymap.
- `receiver_asleep_handshake_stops_before_any_command`: script `opAA` reply `HandshakeRejected { reply: 0 }` (header echo `04AA00AA00000000` + `00`); assert `read_settings` / `write_settings` / `read_keymap` return that error and the only sent frame is one `opAA`.
- `receiver_failed_write_chunk_aborts_without_later_handshake_or_end`: script `opAA FF`, `op01`, `opAA FF`, then for the first `op06` chunk give 3 timeout reads; assert error `Timeout`, writes end after 3 attempts of chunk 1, no later chunk/`opAA`/`op02`. Repeat analogous for keymap chunk failure after the preludes (or one test each).
- `receiver_link_rejects_wired_mode1_shapes_and_wired_link_rejects_opaa`: on `Link::for_link(t, Receiver)`, `transact(&read_descriptor())` (wired `op03 34@0`) returns `UnsupportedShape { opcode: 0x03, len: 34, offset: 0 }` and sends nothing; on `Link::new(t)` (wired), `transact(&handshake())` returns `UnsupportedShape { opcode: 0xAA, len: 0, offset: 0 }` and sends nothing. Also receiver rejects `op05 56@0`, wired rejects `op03 24@0`.
- `retry_while_waking_retries_only_receiver_wake_errors_until_deadline`: with `pause = Duration::ZERO`, receiver closure returns `HandshakeRejected{reply:0}`, then `Ok(7)` -> returns `Ok(7)`, `on_retry` called once. Wired with `HandshakeRejected` -> returns error immediately, no retry. Receiver with `DeviceStatus{status:0xFF}` -> no retry. Receiver with `HandshakeRejected` always and `deadline = Instant::now()` (already reached) -> one attempt then error, no sleep (do not subtract from `Instant::now()`).
- Selection tests in `tests/selection.rs`: `select_config_link` with `Auto` + both -> `(wired_idx, Wired)`; `Auto` + receiver only -> `(rx_idx, Receiver)`; `Auto` + none -> `Err(DeviceError::NoBatteryLink)`; `Wired` + receiver only -> `Err(DeviceError::NotFound { link: "wired", pid: 0x226E })`; `Receiver` + wired only -> `Err(DeviceError::NotFound { link: "2.4 GHz receiver", pid: 0x226F })`; `Receiver` + both -> `(rx_idx, Receiver)`.

- [x] **Step 2: Run tests to verify failure**

Run: `cargo test -p m725-device`
Expected: compile/test failures for missing `for_link`, timeout constants, `retry_while_waking`, `select_config_link`, receiver sequences.

- [x] **Step 3: Implement in `session.rs`, `hid.rs`, `lib.rs`**

Add constants, `transfer_mode()`, `Link::for_link`, `kind()`, per-mode branches in `read_descriptor`, `read_settings`, `read_keymap`, `read_all`, `write_settings`, `write_keymap`; update `exchange_raw` to call `is_captured_shape(self.kind.transfer_mode(), ...)`. Add `is_wake_retryable` and `retry_while_waking`. In `hid.rs`, add `select_config_link` and `open_config` (reuse existing selection logic; `open_battery` and `open_configured` delegate). Export new items in `lib.rs`: `open_config`, `RECEIVER_TIMEOUT_MS`, `WAKE_RETRY_PAUSE`, `DEFAULT_WAKE_TIMEOUT_SECS`, `is_wake_retryable`, `retry_while_waking`. Update `m725-device/src/lib.rs` doc comment (wired and receiver config).

- [x] **Step 4: Run device tests to verify pass**

Run: `cargo test -p m725-device`
Expected: all pass. Note: the receiver key-map test sleeps 40 ms per gap (~16 gaps) once; keep timeouts deterministic.

- [x] **Step 5: Checkpoint**

Run: `cargo check -p m725-device --all-targets`. Record pass.

---

### Task 3: CLI link selection (`--link`) and receiver dry-run packets

**Files:**
- Modify: `crates/m725-cli/src/lib.rs`
- Modify: `crates/m725-cli/src/main.rs`
- Modify: `crates/m725-cli/tests/cli_logic.rs`

**Interfaces:**
- Consumes: `open_config`, `Link::for_link`, `LinkKind::transfer_mode`, `TransferMode`, `write_settings_chunks_for`, `write_keymap_chunks_for`, `retry_while_waking`, `is_wake_retryable`, `WAKE_RETRY_PAUSE`, `DEFAULT_WAKE_TIMEOUT_SECS`.
- Produces:
  - `pub fn settings_write_packets_for(block: &SettingsBlock, mode: TransferMode) -> Vec<[u8; 64]>`
  - `pub fn keymap_write_packets_for(block: &KeyMapBlock, mode: TransferMode) -> Vec<[u8; 64]>`
  - Existing `settings_write_packets` / `keymap_write_packets` delegate with `TransferMode::Wired`.
  - CLI `Command` variants add `link: BatteryLink` to `Read`, `Backup`, `Restore`, `Dpi`, `Polling`, `Debounce`, `Sleep`, `Rgb`, `Keymap`; default `BatteryLink::Auto`. For variants with a nested `#[command(subcommand)]`, mark the field `#[arg(long, value_enum, default_value_t = BatteryLink::Auto, global = true)]` so `m725-cli dpi set ... --link receiver` and `m725-cli dpi --link receiver set ...` both parse. Keep `Battery` unchanged (`--link`, `--wake-timeout`). Update `BatteryLink` doc to "Link selection for CLI commands."

**Receiver packet plans (exact frames from PROTOCOL 5.6):**

- `settings_write_packets_for(block, Receiver)` = `[handshake(), begin(), handshake(), op06 24@0, op06 24@24, op06 24@48, op06 14@72, handshake(), end()]` (9 packets); chunks from `write_settings_chunks_for(&block.write_bytes(), Receiver)`.
- `keymap_write_packets_for(block, Receiver)` = `[handshake(), op03 24@0, op03 10@24, handshake(), op03 24@0, op03 10@24, handshake(), begin(), handshake(), op09 24@0, op09 24@24, op09 24@48, op09 24@72, op09 24@96, op09 6@120, handshake(), end()]` (17 packets); descriptor chunks from `read_descriptor_for(Receiver)`.
- Wired plans remain exactly 4 and 7 packets as before.

**CLI main behavior:**
- `open(link: LinkPreference) -> Result<(Link<HidTransport>, LinkKind), String>` calls `open_config(link)` then `Link::for_link(transport, kind)`.
- Config commands open with the parsed `link`: `read`, `backup`, `restore`, `dpi`, `polling`, `debounce`, `sleep`, `rgb`, `keymap`. Dry runs print packets using `kind.transfer_mode()` (e.g. `settings_write_packets_for(new, kind.transfer_mode())`, `keymap_write_packets_for(new, kind.transfer_mode())`; in `cmd_restore` both blocks use the mode).
- Initial reads in config commands use a shared wake helper `with_wake_retry(link, kind, wake_timeout_secs, |link| link.read_all()/read_settings()/read_keymap())` built on `retry_while_waking` with `DEFAULT_WAKE_TIMEOUT_SECS` (30), `WAKE_RETRY_PAUSE`, and eprintln on retry #1 and every 10th retry: `"waiting for the wireless mouse to wake ({err}); retrying for up to {timeout}s..."` (same format as `battery`). Writes themselves keep the captured write sequence without extra pre-wake (the preceding read already woke the mouse); `--apply` read-back verification stays unchanged. Update `cmd_battery` to call the shared `is_wake_retryable` + `retry_while_waking` with the user's `wake_timeout` seconds and preserve its exact output/behavior.
- Invalid/out-of-range validation stays before opening the device. `--link` does not weaken any existing `--experimental` gate or dry-run default.

- [x] **Step 1: Write failing tests in `crates/m725-cli/tests/cli_logic.rs`**

- Update the existing `parses_dpi_set_dry_run_by_default` and `parses_all_subcommands` expected `Command::*` values to include `link: BatteryLink::Auto`.
- Add `config_commands_accept_link_override`: parse `["m725-cli", "read", "--link", "receiver"]` -> `Command::Read { link: BatteryLink::Receiver }`; `["m725-cli", "dpi", "set", "--preset", "2", "--dpi", "750", "--link", "receiver"]` -> `Command::Dpi { link: BatteryLink::Receiver, cmd: ... }`; `["m725-cli", "keymap", "set", "--record", "3", "--code", "left-click", "--link", "wired"]`; `["m725-cli", "backup", "--out", "x", "--link", "auto"]`; `["m725-cli", "restore", "--input", "x", "--link", "receiver"]`; `["m725-cli", "polling", "set", "--rate", "500", "--link", "receiver"]`; `["m725-cli", "debounce", "set", "--ms", "8", "--link", "wired"]`; `["m725-cli", "sleep", "set", "--field", "bt-l1", "--minutes", "10", "--link", "receiver"]`; `["m725-cli", "rgb", "set", "--preset", "2", "--color", "ff8000", "--experimental", "--link", "receiver"]`. Assert `--link other` is rejected for `read` and a subcommand.
- Add `receiver_settings_write_packets_include_handshakes_and_four_chunks`: build the first-write settings block (baseline `WRITE_BLOCK` with byte 11 = `03` or `SettingsBlock` from captured bytes); `settings_write_packets_for(&block, TransferMode::Receiver)` has len 9 and equals `[handshake(), begin(), handshake(), chunks[0..4], handshake(), end()]`; assert packets[3..7] equal `write_settings_chunks_for(&block.write_bytes(), Receiver)` and packet[6][1..3] == [0x76, 0x00] for that payload (zero padded checksum).
- Add `receiver_keymap_write_packets_include_two_descriptor_preludes_and_four_handshakes`: `keymap_write_packets_for(&keymap_with_record3_left_click, Receiver)` has len 17 and equals the exact list in the Interfaces section above; first payload matches captured write 1; packets[3..5] and packets[9..15] match receiver builders; wired `keymap_write_packets` test remains unchanged.
- Add `wake_retry_is_receiver_only`: unit-level assertion on `is_wake_retryable` and `retry_while_waking` for Receiver vs Wired (zero pause) — or rely on m725-device tests if already covered; keep one CLI-facing test that `BatteryLink::Receiver` maps to `LinkPreference::Receiver` (existing) and the new config `--link` parses.

- [x] **Step 2: Run tests to verify failure**

Run: `cargo test -p m725-cli`
Expected: compile failures for missing fields/functions and packet assertions.

- [x] **Step 3: Implement in `lib.rs` and `main.rs`**

Add fields/args and packet functions; update main command dispatch and helpers as described. Ensure `main.rs` imports `open_config` instead of `open_configured` for config commands and keeps `cmd_list` unchanged. Update `main.rs` top doc comment to mention wired + receiver auto selection.

- [x] **Step 4: Run CLI tests to verify pass**

Run: `cargo test -p m725-cli`
Expected: all pass.

- [x] **Step 5: Checkpoint**

Run: `cargo run -q -p m725-cli -- --help` and `cargo run -q -p m725-cli -- read --help` (no hardware opened by help). Confirm `--link` appears on `read` and subcommands. Record pass.

---

### Task 4: GUI worker link reporting, receiver `HidSource`, wake retry, live events

**Files:**
- Modify: `crates/m725-gui/src/worker.rs`
- Modify: `crates/m725-gui/src/demo.rs`
- Modify: `crates/m725-gui/tests/worker.rs`
- Modify: `crates/m725-gui/tests/demo.rs`
- Modify: `crates/m725-gui/src/main.rs` (doc comment only)

**Interfaces:**
- Consumes: `open_config`, `LinkPreference::Auto`, `Link::for_link`, `LinkKind`, `SessionError`, `retry_while_waking`, `is_wake_retryable`, `WAKE_RETRY_PAUSE`, `DEFAULT_WAKE_TIMEOUT_SECS`.
- Produces:
  - `pub trait DeviceSession { fn kind(&self) -> LinkKind; fn wake(&mut self) -> Result<(), SessionError>; fn read_all(&mut self) -> Result<Snapshot, SessionError>; fn write_settings(&mut self, block: &SettingsBlock) -> Result<(), SessionError>; fn write_keymap(&mut self, block: &KeyMapBlock) -> Result<(), SessionError>; fn read_settings(&mut self) -> Result<SettingsBlock, SessionError>; fn read_keymap(&mut self) -> Result<KeyMapBlock, SessionError>; }`
  - `SessionSource::connect(&mut self) -> Result<Self::Session, String>` unchanged.
  - `pub enum Event { Busy(String), Link(LinkKind), Refreshed(Result<Snapshot, String>), Applied(Result<ApplyReport, String>) }`
  - `pub fn run_command<S: SessionSource>(source: &mut S, command: Command, emit: &mut dyn FnMut(Event))` (streams events, including wake-retry Busy updates); existing `pub fn process_command` collects `run_command` events into a `Vec<Event>`; `spawn_worker` calls `run_command` and sends each emitted event immediately.
  - `HidSource` is a unit struct that calls `open_config(LinkPreference::Auto)` on every `connect`, wraps in `Link::for_link(transport, kind)`, and returns `HidSession`; `HidSession::kind()` returns `self.link.kind()`, `wake()` calls `self.link.handshake()` only if `kind.requires_handshake()` else `Ok(())`.
  - `DemoSource`/`DemoSession` report `LinkKind::Wired`; `DemoSource::missing()` error message mentions both links (e.g. `no Redragon M725-LIT config collection found: plug in the 2.4 GHz receiver (PID 0x226F) or the USB cable (PID 0x226E), and close the original Redragon app if it is holding the device`).

**Worker flow:**
- On `Refresh`: emit `Event::Busy("Reading from mouse...")`; `connect` (map error to `Event::Refreshed(Err(message))` without a Link event); on success emit `Event::Link(session.kind())`; then `retry_while_waking(session.kind(), now + 30s, WAKE_RETRY_PAUSE, on_retry, || session.read_all())`; `on_retry` increments a counter and emits `Event::Busy(format!("Waiting for the wireless mouse to wake ({err}); retrying for up to {DEFAULT_WAKE_TIMEOUT_SECS}s..."))` on retry 1 and every 10th; then emit `Event::Refreshed(result.map_err(|e| e.to_string()))`. Wired: `is_wake_retryable` false so no retries.
- On `Apply`: emit `Event::Busy("Applying changes...")`; `connect`; emit `Event::Link(session.kind())`; then before any writes run `retry_while_waking(session.kind(), deadline, WAKE_RETRY_PAUSE, wake_on_retry, || session.wake())` with the same wake Busy message; if it fails emit `Event::Applied(Err(...))`; otherwise run existing apply logic (write settings, read-back verify, write keymap, read-back verify, final read_all, snapshot replace, warnings) using `SessionError` mapped with `e.to_string()` and same user-facing error strings/warnings as today, then emit `Event::Applied(...)`. A receiver pre-wake adds one extra `opAA` before the captured write sequence (recipient accepts consecutive handshakes; captured read-all had two `opAA` before `op01`); wired `wake()` sends nothing.
- `Apply` link-kind reporting: `Event::Link` is emitted before writes so the UI reflects a cable plug/unplug detected at Apply time.

- [x] **Step 1: Write failing tests in `crates/m725-gui/tests/worker.rs` and `tests/demo.rs`**

Update fake infrastructure:
- `FakeState` gains `link: LinkKind` (default `Wired`), `wake_failures: Vec<SessionError>` (or `wake_results: VecDeque<Result<(), SessionError>>`), and `read_all_failures: VecDeque<SessionError>`; `FakeSession` implements `kind()` (returns state link), `wake()` (pops scripted wake result; default Ok), `read_all` (pops scripted error before returning snapshot unless after-write failure applies), and other methods return `Result<_, SessionError>` (use `SessionError::TransportIo("device disconnected during refresh".into())` for the after-write refresh failure; `DeviceStatus`/`HandshakeRejected` where needed).
- `FakeSource::connect` picks a fresh `FakeSession` with current state.link; add helper to change `link` between commands.
- Update existing expected event lists to include `Event::Link(LinkKind::Wired)` after the initial Busy: `refresh_reads_snapshot_and_emits_busy_then_result`, `spawn_worker_processes_commands_over_channels`; update `refresh_reports_connection_errors` to expect `[Busy, Refreshed(Err)]` with no Link event; other apply tests that pop the last event still work.
- New tests:
  - `refresh_reports_receiver_link`: set `state.link = LinkKind::Receiver`; assert events are `[Busy("Reading from mouse..."), Link(LinkKind::Receiver), Refreshed(Ok(baseline))]`.
  - `refresh_retries_sleeping_receiver_and_emits_wake_busy`: set link Receiver, queue first `read_all` error `HandshakeRejected { reply: 0 }` then success; call `process_command(&mut source, Command::Refresh)`; assert second event is `Link(Receiver)`, a `Busy` event whose text contains `"waiting for the wireless mouse to wake"` (case-insensitive check for `"wireless mouse to wake"`) appears before `Refreshed(Ok(_))`, and state shows 2 `read_all` calls. (One 500 ms pause occurs; acceptable.)
  - `wired_refresh_does_not_retry_wake_errors`: set link Wired and queue first `read_all` error `HandshakeRejected { reply: 0 }`; assert events `[Busy("Reading from mouse..."), Link(Wired), Refreshed(Err(msg))]`, only one `read_all` attempt, no wake Busy event.
  - `apply_over_receiver_wakes_reports_link_and_applies_both_blocks`: link Receiver, queue `wake()` Ok, run `Apply` with settings + keymap; assert events `[Busy("Applying changes..."), Link(Receiver), Applied(Ok(report))]`, writes `["write_settings","write_keymap"]`, verdicts Exact, snapshot updated.
  - `apply_retries_sleeping_receiver_wake_then_writes`: link Receiver, queue `wake()` first `HandshakeRejected { reply: 0 }` then Ok, run Apply settings only; assert a `Busy` with `"wireless mouse to wake"` between Link and Applied, wake called twice, write_settings once, report applied.
  - `apply_on_receiver_with_stale_keymap_readback_warns`: link Receiver, stale_keymap_readback = true, Apply keymap only; assert report keymap verdict `StaleEqualsPrevious` and warning mentions read-back (existing behavior preserved).
  - `refresh_after_link_change_reports_new_link`: Refresh with Wired -> `Link(Wired)`; set state.link = Receiver; Refresh -> `Link(Receiver)`. Confirms per-command reconnect picks up plug/unplug.
- Update `tests/demo.rs`: `demo_missing_source_reports_connection_error` checks the message mentions `"2.4 GHz receiver"` (and/or `"no Redragon"`), not `"no wired Redragon"`; add assertion in the first demo test that Refresh events contain `Event::Link(LinkKind::Wired)` (or leave pop-based assertion unchanged; the pop last Event::Refreshed still works).

- [x] **Step 2: Run tests to verify failure**

Run: `cargo test -p m725-gui --test worker --test demo`
Expected: compile failures for `Event::Link`, `SessionError` return types, `kind`/`wake`, `run_command`.

- [x] **Step 3: Implement in `worker.rs`, `demo.rs`, `main.rs` doc comment**

Implement the trait, `HidSession`/`HidSource`, `DemoSession`/`DemoSource`, `Event::Link`, streaming `run_command`, `process_command`, `spawn_worker`, wake retries as specified. Ensure `apply` keeps exact existing user-facing messages (settings write failed / settings read-back verification failed / button-map write failed / etc.) and fallback snapshot behavior. Update `main.rs` doc comment to mention auto wired/receiver selection.

- [x] **Step 4: Run GUI worker/demo tests to verify pass**

Run: `cargo test -p m725-gui --test worker --test demo`
Expected: all pass (including two wake-retry tests that each pause ~500 ms).

- [x] **Step 5: Checkpoint**

Run: `cargo check -p m725-gui --all-targets`. Record pass.

---

### Task 5: GUI connection wording (`USB cable` vs `2.4 GHz receiver`)

**Files:**
- Modify: `crates/m725-gui/src/app.rs`
- (Only if a doc/test reference requires it) `crates/m725-gui/Cargo.toml` description / `crates/m725-gui/src/main.rs` doc line

**Interfaces:**
- Consumes: `m725_device::LinkKind`, `worker::Event::Link`.
- Produces (in `app.rs`, pure and unit-tested):
  - `pub fn link_label(kind: LinkKind) -> &'static str`: `Wired => "USB cable"`, `Receiver => "2.4 GHz receiver"`.
  - `pub fn connected_pill_text(kind: Option<LinkKind>) -> String`: `Some(k) => format!("Connected · {}", link_label(k))`, `None => "Mouse connected".into()`.
  - `App` field `link: Option<LinkKind>` initialized `None`; `handle_events` handles `Event::Link(kind) => self.link = Some(kind)`, sets `self.link = None` on `Event::Refreshed(Err(_))`, and leaves `self.link` unchanged on all other events.

**UI copy changes (no layout/control changes):**
- Sidebar footer status (`app.rs` around lines 974-993): when `self.busy` -> `(TEXT_MUTED, "Talking to the mouse.")`; when snapshot present -> `(SUCCESS, self.link.map(link_label).unwrap_or("Mouse connected"))`; else `(ERROR, "No mouse found")`. Version text becomes `"v0.1"` (drop `" · wired"`).
- Overview hero pill (`overview_hero_card`): pass `link: Option<LinkKind>` from `page_overview` (`self.link`); `pill_text = connected_pill_text(link)` instead of `"Mouse connected"`. Width is already computed from the text, so `"Connected · 2.4 GHz receiver"` fits the existing card padding at minimum widths; do not change pill geometry.
- Disconnected state (`disconnected_state`): eyebrow `"CONNECTION NOTE · USB OR 2.4 GHz RECEIVER"`; body `"M725 Control could not open the Redragon M725-LIT configuration interface."`; bullets: `"Connect the mouse with its USB cable or plug in the 2.4 GHz receiver."`, `"Close the original Redragon application; it holds the same configuration interface."`, `"Wake the mouse, then try reading again."` Keep the error text box and Try again button unchanged.

- [x] **Step 1: Write failing unit tests in `crates/m725-gui/src/app.rs` tests module**

Add `connection_labels_distinguish_usb_and_receiver`:
- `assert_eq!(link_label(LinkKind::Wired), "USB cable");`
- `assert_eq!(link_label(LinkKind::Receiver), "2.4 GHz receiver");`
- `assert_eq!(connected_pill_text(Some(LinkKind::Wired)), "Connected · USB cable");`
- `assert_eq!(connected_pill_text(Some(LinkKind::Receiver)), "Connected · 2.4 GHz receiver");`
- `assert_eq!(connected_pill_text(None), "Mouse connected");`

- [x] **Step 2: Run the test to verify failure**

Run: `cargo test -p m725-gui --lib connection_labels_distinguish_usb_and_receiver`
Expected: compile failure (missing `link_label` / `connected_pill_text`).

- [x] **Step 3: Implement helpers, `App.link`, event handling, copy changes**

Add imports `use m725_device::LinkKind;` and `use crate::worker::{..., Event};` already imports Event. Add field init and event arm. Update sidebar footer, `page_overview` -> `overview_hero_card(..., self.link)`, `overview_hero_card` signature and pill text, disconnected copy. Update existing unit tests if any assert snapshot signature/old copy (grep `overview_hero_card` / `overview_data` calls; `overview_data` unchanged). Do not add any `.impeccable` directory or change theme tokens.

- [x] **Step 4: Run GUI tests to verify pass**

Run: `cargo test -p m725-gui`
Expected: all existing GUI tests plus the new label test pass (count increases by 1; existing 91 baseline stays green).

- [x] **Step 5: Checkpoint**

Run: `cargo check -p m725-gui --all-targets`. Record pass.

---

### Task 6: Documentation and module-status updates (before live verification)

**Files:**
- Modify: `PROTOCOL.md` (status/implementation wording only; section 5.6 evidence already written)
- Modify: `PRODUCT.md`
- Modify: `docs/phase6-gui.md`
- Modify: `crates/m725-protocol/src/lib.rs`, `crates/m725-device/src/lib.rs`, `crates/m725-cli/src/lib.rs`, `crates/m725-gui/src/main.rs` doc comments if not already updated in earlier tasks
- Verify: `captures/INDEX.md` already has the two receiver capture rows

- [x] **Step 1: Update `PROTOCOL.md` status text**

Change the receiver implementation notes in section 1 / section 3 from "reads/writes not implemented" to "implemented for the captured mode-2 read chunks and the captured receiver write recipes in 5.6; live replacement-app verification pending/complete per Task 7 log". Keep `opAA` receiver-only and all UNKNOWN/GUESSED labels (receiver timeout stays GUESSED 5000 ms; zero-padding acceptance stays UNVERIFIED until Task 7). Ensure section 3 chunk table / bullets mention receiver write shapes (`op06` 24/24/24/14 and `op09` 24×5+6) and the receiver key-map prelude `op03 24@0 + 10@24`. Note receiver key-map read-back staleness remains UNKNOWN until live test.

- [x] **Step 2: Update `PRODUCT.md`**

Operating Context: replace "The 2.4 GHz receiver ... is supported only by the read-only battery command; receiver configuration is not implemented." with: wired PID `0x226E` and 2.4 GHz receiver PID `0x226F` both support configuration reads and writes through the captured recipes; auto selection prefers wired when both are present; battery polling remains. Capabilities/Constraints: update "wireless/dongle configuration (the read-only battery poll is the only receiver command)" to reflect captured receiver settings and key-map configuration supported; keep firmware/bootloader/macro/unconfirmed opcodes unavailable.

- [x] **Step 3: Update `docs/phase6-gui.md`**

Add a short "2.4 GHz receiver support (2026-12-26)" section/note: auto link selection (wired preferred, else receiver), receiver wake retry bounded to 30 s with busy status, connected pill/sidebar wording `USB cable` vs `2.4 GHz receiver`, Apply/read-back behavior over receiver, tests added, and pointer to Task 7 live evidence/logs. Update Launch/connection-state bullets that currently say wired USB only. Do not rewrite historical sections.

- [x] **Step 4: Checkpoint docs**

Run: `rg -n "not implemented|wired only|wireless dongle is not supported|PID 0x226F" PROTOCOL.md PRODUCT.md docs/phase6-gui.md` and inspect hits; only historical/unrelated statements should remain. No code test needed; run `cargo test --workspace` once at end of task.

---

### Task 7: Full workspace checks and live verification (explicit approval per write)

**Files:**
- Create: `captures/live-receiver-verification/` logs/screenshots (or `captures/live-receiver-*.log` matching existing naming)
- Modify: `PROTOCOL.md`, `docs/phase6-gui.md`, `captures/INDEX.md` / `captures/battery/readings.txt` with live results

**Hardware preconditions:** receiver only attached (charging cable unplugged); original Redragon app closed before any replacement-app access; original app still installed and usable for parity screenshots after closing our tools; no capture host needed unless a new capture is explicitly requested.

- [x] **Step 1: Full automated checks**

Run: `cargo test --workspace` (expected: all pass; record exact count) and `cargo check --workspace --all-targets` (expected: clean, no warnings). Run once more if Task 7 reveals a bug and a fix is made.

- [x] **Step 2: Read-only live check over receiver**

With original app closed, receiver-only: run `m725-cli list`, `m725-cli read --link receiver` and `m725-cli read` (auto). Expected: read succeeds with receiver shapes, snapshot matches the baseline/current mouse state, no wake error; `--link wired` fails with a clear NotFound error while receiver is attached. Record output to `captures/live-receiver-verification/read-receiver.log`. (Read-only; still confirm user is ready to close the original app before access.)

- [x] **Step 3: Approved settings write over receiver (CLI)**

Choose a reversible setting (e.g. polling 500 -> 1000 Hz). Dry-run: `m725-cli polling set --rate 1000 --link receiver`; capture output showing exact 64-byte packets (9 packets per `settings_write_packets_for` with zero-padded final `op06 14@72` checksum `04 76 00 06 0e 48 00 00 ...`) and show them to the user. Use the `question` tool to obtain explicit approval for those exact bytes before `--apply`. After approval run `m725-cli polling set --rate 1000 --link receiver --apply`; expected read-back verification exact match. Close CLI, launch original app, confirm it shows receiver link (Wi-Fi arcs) and 1000 Hz, screenshot to `captures/live-receiver-verification/polling-1000-original-app.png`; close original app. Dry-run and get a second explicit approval to restore `--rate 500 --link receiver --apply`; verify read-back and original app screenshot/state baseline. Record all output/approval notes. If the receiver rejects zero padding or behaves unexpectedly, stop and document; do not attempt other bytes.

- [x] **Step 4: Approved key-map write over receiver (CLI) and read-back staleness check**

Dry-run `m725-cli keymap set --record 3 --code left-click --link receiver` (or another reversible confirmed action); show exact 17 packets (two `op03` preludes with handshakes, `op01`/`op09` chunks, `op02`) and get explicit approval via `question`. After approval run `--apply`; record whether read-back is exact or stale (`KeymapReadbackVerdict` output). Physically test the side button if user is willing (confirm remap took effect). Then dry-run restore `--record 3 --code forward --link receiver`, get explicit approval, `--apply`, and verify. Record results including whether receiver has the same stale `op07` read-back quirk as wired; update PROTOCOL 5.6/5.2 and docs accordingly (if stale, existing warning/flow already handles it; if exact, note receiver differs).

- [x] **Step 5: Live GUI check over receiver**

Launch `m725-gui` with receiver only, original app closed (use existing screenshot hook/env vars from docs if useful). Confirm: reads snapshot; connected pill shows `Connected · 2.4 GHz receiver`; sidebar status shows `2.4 GHz receiver`; no `.impeccable` created. Make a reversible pending edit (e.g. polling), show user the exact diff/packets? GUI Apply has no packet confirmation dialog; per project rule show the worker's exact packets via equivalent dry-run or CLI before user clicks Apply and get explicit approval for the same bytes, then click Apply; confirm read-back success toast/warnings and that UI shows applied state; screenshot under `captures/live-receiver-verification/gui-receiver.png`. Close GUI. Launch original app to confirm the change and receiver link; screenshot; restore via approved GUI or CLI write and close everything.

- [x] **Step 6: Auto link selection with both links attached**

Plug charging cable into mouse (receiver stays in PC). Run `m725-cli read` (auto) and confirm it selects wired (`--link wired` works; `battery` auto selects wired as before). Check GUI launches/Refresh shows `Connected · USB cable` and sidebar `USB cable`; screenshot `gui-wired-auto.png` if useful. Unplug charging cable (receiver only), confirm auto selects receiver again (CLI/read or GUI refresh shows receiver label). Record evidence.

- [x] **Step 7: Cleanup and final docs**

Close original app, GUI, CLI processes; ensure no capture host/USBPcap processes running (`Get-Process | Where-Object { $_.ProcessName -match 'Redragon|m725-gui|USBPcap' }`); confirm `.impeccable` absent (`Test-Path .impeccable` -> False). Append live verification results, exact approval notes, screenshots/log paths to PROTOCOL.md (status GUESSED/UNVERIFIED -> CONFIRMED where evidenced), docs/phase6-gui.md, captures/INDEX.md, and readings if battery state recorded. Run `cargo test --workspace` and `cargo check --workspace --all-targets` one final time; record outputs.

---

## Self-review notes (done before saving)

- Spec coverage: protocol transfer modes + allowlist (Task 1), session sequences + receiver timeout + wake helper + `open_config` + pure selection fallback tests (Task 2), CLI `--link` and receiver dry-run packets + wake retry (Task 3), GUI `HidSource`/`DemoSource`, link reporting, receiver Apply/Refresh, wake busy events, stale read-back warning (Task 4), connected pill/status wording `USB cable` vs `2.4 GHz receiver` and disconnected copy (Task 5), docs (Task 6), live approval-gated verification + cleanup (Task 7). Battery behavior preserved (Task 3 wraps existing loop only). No receiver macro/opcode additions.
- Type consistency: all functions/types referenced across tasks are defined in the task Interfaces or earlier tasks (`TransferMode`, `*_for`, `Link::for_link`, `LinkKind::transfer_mode`, `retry_while_waking`, `open_config`, `select_config_link`, `Event::Link`, `link_label`, `connected_pill_text`).
- Review Focus tests exist in the owning tasks (see list above).
