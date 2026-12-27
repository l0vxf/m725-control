# Phase 5 - Rust implementation (workspace, protocol, device, CLI)

Status: **code and unit tests complete; live reads, all confirmed-range
settings writes, key-map writes, and the experimental paths (custom RGB, DPI
outside 400..=4050, previously guessed key codes) were exercised and restored
on hardware on 2026-12-25.** Live testing found a device quirk: after an
`op09` key-map write the mapping takes effect and persists across a USB
reconnect, but `op07` key-map read-back keeps returning the pre-write block.
The CLI handles this explicitly (see below). Every write command remains
dry-run by default; experimental paths still require `--experimental`.

Implementation source: `PROTOCOL.md` only. No decompiled code was copied.

## Workspace layout

| Crate | Path | Role |
|---|---|---|
| `m725-protocol` | `crates/m725-protocol` | Pure wire protocol. No OS/HID dependencies. |
| `m725-device` | `crates/m725-device` | `Transport`/`Link` session layer + the only `hidapi` code. |
| `m725-cli` | `crates/m725-cli` | `m725-cli` binary plus a host-testable pure-logic library. |

Root `Cargo.toml` is a workspace with all three members. Windows builds use
`hidapi = { version = "2.6.7", default-features = false, features =
["windows-native"] }` (no C compiler needed); other targets use default
`hidapi` features.

## `m725-protocol`

- `frame`: `checksum`, `build_request`, `parse_request`, `validate_reply`.
  Reply validation checks report ID, non-zero status byte 7, then header echo
  bytes 1..6. Replies are never checksum-validated (bytes 1..2 echo the
  request checksum). Request padding after `len` is not required to be zero
  (captured `op06` chunk 2 quirk).
- `ops`: builders for ONLY the 15 captured `(opcode, len, offset)` shapes
  (`is_captured_shape`). Confirmed opcodes: `0x01, 0x02, 0x03, 0x05, 0x06,
  0x07, 0x09, 0x1A`. Unobserved opcodes are not implemented.
- `settings`: 86-byte block accessors preserve every other byte.
  - `write_bytes()` copies the block and sets bytes 61, 62, 70, 71 = `0x03`
    (the write template every captured app write carried; launch reads return
    `0x00` there).
  - `write_settings_chunks()` zero-pads the 30-byte chunk. The live device
    ACCEPTED this on 2026-12-25 (first `op06` write, checksum `02 81`,
    read-back exact). The captured app chunk 2 had stale non-zero padding
    with checksum `08 A5`.
  - `encode_dpi` (strict) accepts only multiples of 50 in 400..=4050;
    `encode_dpi_unverified` accepts multiples of 50 in 50..=12800 (GUESSED
    outside the confirmed range); `decode_dpi` requires equal low/high bytes.
- `keymap`: 126-byte block = 42 x 3-byte big-endian codes; setters touch only
  the three record bytes. Known codes: `0x100100` left-click, `0x130300`
  dpi-cycle, `0x101000` forward, and (live-verified 2026-12-25) `0x100800`
  back, `0x100200` right-click, `0x100400` middle-click. The last three are
  still gated behind `--experimental` in the CLI. Unknown codes are preserved
  on read and can never be written.
- `descriptor`: 34-byte read-only view; `magic()` is `0x55AA` (LE of `AA 55`).
  No write path (never captured).
- `tests/captured.rs` embeds Appendix A vectors A.1-A.8 and checks parsing,
  reply validation, block assembly, and read-modify-write reproduction of the
  captured polling write and the captured Forward -> DPI Cycle key-map write.

## `m725-device`

- `Transport` trait: `write_report(&[u8;64])`, `read_report(timeout_ms)`.
- `Link<T>`:
  - validates every outgoing report with `parse_request` and
    `is_captured_shape` before any I/O;
  - retries timeout / bad report ID / header mismatch up to 3 attempts
    (configurable), 1000 ms default timeout;
  - aborts immediately on backend I/O error or non-zero reply status byte;
  - never sends `op02` after a failed chunk;
  - recipes: `read_settings`, `read_keymap` (`op01, op07x3, op02`),
    `read_descriptor`, `write_settings` (`op01, op06x2, op02`),
    `write_keymap` (`op03 x2, op01, op09x3, op02`, matching the captured
    `08_button_map` flow; 40 ms between steps mirrors the captured 25-40 ms
    spacing, necessity not isolated), `read_all` (exact launch order:
    `op01, op03, op07x3, op02, op05x3`), `poll`.
- `hid`: opens only VID `0x320F`, PID `0x226E`, usage page `0xFF1C`, usage
  `0x0092` (fallback: PID `0x226E`, interface 1, only when usage is
  unreported). Dongle PID `0x226F` is listed but never selected.
- On real hardware `m725-cli list` found the wired config collection:
  `vid=0x320F pid=0x226E iface=1 usage=0xFF1C:0x0092 [WIRED CONFIG]` (product
  string reported by Windows: "3-mode mouse").

## `m725-cli`

Commands:

```
m725-cli list
m725-cli read
m725-cli backup --out FILE
m725-cli restore --input FILE [--apply]
m725-cli dpi set     --preset 1..5 --dpi D [--experimental] [--apply]
m725-cli dpi enable  --preset 1..5 [--apply]
m725-cli dpi disable --preset 1..5 [--apply]
m725-cli dpi active  --preset 1..5 [--apply]
m725-cli polling set --rate 500|1000 [--apply]
m725-cli rgb set     --preset 1..5 --color RRGGBB --experimental [--apply]
m725-cli keymap set  --record 0..41 --code NAME|0xHEX [--experimental] [--apply]
```

- Without `--apply`: prints the summary, byte diff, and all exact 64-byte
  packets, then writes nothing.
- With `--apply`: writes, reads the block back, and checks it with
  `verify_settings_readback` / `classify_keymap_readback`. For settings, a
  difference limited to template bytes 61/62/70/71 reading back `00` instead
  of sent `03` is reported separately as `OnlyWriteTemplateDiffers`; any other
  difference fails with exit code 1.
- Key-map read-back handling (`KeymapReadbackVerdict`):
  - read-back equals the written block -> `Exact`;
  - read-back equals the block read before the write (while the target was
    different) -> `StaleEqualsPrevious`; the CLI reports that the write was
    acknowledged, that the mapping did take effect physically and persists
    (live-verified), and that `op07` read-back cannot confirm it; exit code 0;
  - anything else -> `Mismatch`, exit code 1.
- Because `op07` key-map read-back can be stale, `keymap set --apply` always
  writes the requested block, even when read-back already matches it, and
  `restore --apply` always rewrites the key-map block from the backup.
  Settings are still written only when their read-back differs.
- RGB writes require `--experimental` (fixed per-preset colours only were
  captured). Guessed key codes require `--experimental`. Unknown names/codes
  and non-multiples of 50 / out-of-range DPI are rejected. Clap range-checks
  preset and record numbers before any device I/O; RGB and key-code gating
  also happens before opening the device.
- `backup` reads all blocks and writes v1 text: comment header plus
  `settings=<172 hex>`, `keymap=<252 hex>`, `descriptor=<68 hex>`. It refuses
  to overwrite an existing file. `restore` diffs current read-back vs backup
  and writes settings only if they differ; the descriptor is never written;
  dry-run by default, and `--apply` always rewrites the key map as above.
- `keymap set --record 3 --code dpi-cycle --apply` reproduces the captured
  button-map write packets from `08_button_map` (two `op03` reads, `op01`,
  three `op09` chunks, `op02`).
- Setting `M725_TRACE=1` makes the HID backend print every raw TX/RX frame to
  stderr with timestamps (debug aid; default is silent).

## Test results (`cargo test --workspace`, all 115 pass)

| Suite | Tests |
|---|---|
| `m725-protocol` `tests/frame.rs` | 18 |
| `m725-protocol` `tests/ops.rs` | 9 |
| `m725-protocol` `tests/settings.rs` | 15 |
| `m725-protocol` `tests/keymap.rs` | 8 |
| `m725-protocol` `tests/descriptor.rs` | 2 |
| `m725-protocol` `tests/captured.rs` | 8 |
| `m725-device` `tests/selection.rs` | 5 |
| `m725-device` `tests/session.rs` | 20 |
| `m725-cli` `tests/cli_logic.rs` | 30 |
| **Total** | **115 passed, 0 failed** |

`cargo build --workspace --release` succeeds with no warnings. Release binary:
`target/release/m725-cli.exe`.

## Live verification (2026-12-25, original app closed)

Read-only first:

- `m725-cli list` found `vid=0x320F pid=0x226E iface=1 usage=0xFF1C:0x0092
  [WIRED CONFIG]` (Windows product string for the collection is "3-mode
  mouse", not "Redragon M725-LIT").
- `m725-cli read` (through `hidapi` + `read_all`) succeeded and matched the
  current profile: polling 500 Hz, active Dpi3; Dpi1 400, Dpi2 750, Dpi3
  1600, Dpi4 2400, Dpi5 4050 (second u16 400/800/1600/3200/6400, RGB
  FF0000/0000FF/00FF00/00FFFF/FF00FF); key map identical to the launch
  capture (records 0..7 assigned, 8..41 zero); descriptor magic 0x55AA with
  the same 34 bytes as the launch capture.
- Live settings already read `0x03` at bytes 61, 62, 70, 71 before our first
  write (the launch capture read `0x00` there). The backup captured that live
  state.
- Backup: `captures/live-backup-2026-12-25.txt`. Dry-run restore against it
  reported no byte changes.

First write (explicit user approval, after showing the dry-run packets):

- Change: **Dpi1 400 -> 450 DPI** (non-active preset index 0). Byte diff:
  offset 16 `0x07 -> 0x08`, offset 17 `0x07 -> 0x08`; all other bytes
  unchanged. Packets: `op01`; `op06` 56@0 (`04 50 09 06 38 00 00 00 ...`);
  `op06` 30@56 (`04 81 02 06 1E 38 00 00 ...`, zero-padded); `op02`.
- Result: read-back verification **exact match**. A fresh `read` showed
  Dpi1 450 (encoded 0x0808); `captures/live-after-first-write-2026-12-25.txt`
  differs from the pre-write backup only at settings bytes 16 and 17
  (keymap, descriptor and all other settings identical).
- Confirms live: `hidapi` write/read, the `op01/op06/op06/op02` recipe, the
  zero-padded 30-byte chunk, and the write template bytes 61/62/70/71 =
  `0x03` (persisted in the after-write read).

Restore (explicit user approval):

- Change: Dpi1 450 -> 400 (`--apply`), packets as above with byte 16/17
  restored and chunk 56@0 checksum `4E 09`. Read-back: **exact match**.
- Fresh backup `captures/live-restored-2026-12-25.txt` is **byte-identical**
  to `captures/live-backup-2026-12-25.txt` (SHA-256
  `F47555CA48CF15B612A3AA2BE8CD114EC52FEC87F168079228921D4DBE514BCA`).
  Dry-run `restore --input captures/live-backup-2026-12-25.txt` reported no
  byte changes.

Additional confirmed-range writes (all read-back exact):

- Polling 500 -> 1000 Hz: byte 11 `0x02 -> 0x03`; `captures/live-test-polling-1000.txt`
  differs from the backup only at byte 11. Restored 1000 -> 500 Hz;
  `captures/live-test-polling-restored.txt` is byte-identical to the backup.
- Dpi4 disable/enable: byte 41 `0x01 -> 0x00 -> 0x01`; exact read-back;
  `captures/live-test-dpi4-disabled.txt` differs only at byte 41; restored
  backup is byte-identical.
- Active preset Dpi3 -> Dpi4 -> Dpi3: byte 12 `0x02 -> 0x03 -> 0x02`; exact
  read-back; restored backup is byte-identical. Physical effect observed via
  the key-map test below (a remapped side button cycled the active preset).

### Key-map write and stale read-back (major finding)

- Goal: change record 3 (Forward side button) `0x101000` -> `0x130300`
  (DPI Cycle), the write captured in `08_button_map`.
- The seven write packets sent by `m725-cli keymap set --record 3 --code
  dpi-cycle --apply` match captured frames 13753/13757/13761/13765/13769/
  13773/13777 byte-for-byte, and the device echoed every write reply with the
  identical payload (raw trace in `captures/live-keymap-trace-delayed.log`).
- `op07` key-map read-back stayed at the pre-write block (record 3 =
  `0x101000`) immediately after the write, from fresh processes, and even
  after an unplug/replug of the USB cable.
- Physical check proved the write worked: pressing the Forward side button
  changed the active DPI preset Dpi3 -> Dpi4; after reconnecting it changed
  Dpi4 -> Dpi5. The `op09` mapping took effect and persisted across a
  reconnect while `op07` read-back stayed stale.
- Restoring the baseline key map (record 3 -> `0x101000`) restored the
  physical Forward behaviour (pressing it left active preset at Dpi3), and
  `captures/live-restored-after-keymap-test.txt` is byte-identical to the
  pre-test backup.
- CLI handling after this finding:
  - `keymap set --apply` always writes the requested block, even when the
    read-back already shows that block (otherwise a stale read-back would
    make restoring Forward a no-op).
  - `restore --apply` always rewrites the key map from the backup; settings
    are still written only when they differ.
  - `classify_keymap_readback` reports read-back equal to the pre-write block
    as `StaleEqualsPrevious` (write acknowledged, read-back cannot confirm),
    not as a failure.
- Final CLI live run:
  - `keymap set --record 3 --code dpi-cycle --apply` -> exit 0 with the
    stale-read-back explanation (`captures/live-keymap-apply-fixed-cli.log`).
  - `keymap set --record 3 --code forward --apply` -> wrote the baseline
    block again despite read-back already showing Forward, read-back exact,
    exit 0 (`captures/live-keymap-restore-forward.log`).
  - `captures/live-final-restored.txt` is byte-identical to
    `captures/live-backup-2026-12-25.txt`.
- Whether the two `op03` descriptor reads or the 40 ms inter-packet gap are
  strictly required was not isolated; the exact captured sequence is sent.

### Experimental-path live tests (explicitly approved, all restored)

Custom RGB (Dpi3, the active preset, `#00FF00` -> `#FF0000` -> `#00FF00`):

- `rgb set --preset 3 --color FF0000 --experimental --apply`: settings bytes
  38/39 changed `00 FF -> FF 00`, read-back exact, and the user confirmed the
  mouse LED turned red physically (`captures/live-exp-rgb-red.log`).
- Restored `#00FF00` with `--experimental --apply`, read-back exact, LED
  restored (`captures/live-exp-rgb-restore.log`);
  `captures/live-exp-rgb-restored.txt` is byte-identical to baseline.

DPI outside the confirmed 400..=4050 range (Dpi1, non-active):

- `350` (byte 16/17 `07 07 -> 06 06`), `4100` (`-> 51 51`), `50`
  (`-> 00 00`), and `12800` (`-> FF FF`) all wrote without error with exact
  settings read-back and accepted the unverified formula encoding
  (`captures/live-exp-dpi350.log`, `live-exp-dpi4100.log`,
  `live-exp-dpi50.log`, `live-exp-dpi12800.log`). Only read-back and cursor
  responsiveness were observed; exact physical sensitivity was not measured.
- Restored Dpi1 to 400 with normal (non-experimental) `--apply`, read-back
  exact; `captures/live-exp-dpi-restored.txt` is byte-identical to baseline.

Previously guessed key codes on record 3 (Forward side button), each written
with `--experimental --apply` and physically checked by the user:

- `0x100200` right-click -> a right-click context menu opened
  (`captures/live-exp-keymap-rightclick.log`).
- `0x100800` back -> browser navigated back one page
  (`captures/live-exp-keymap-back.log`).
- `0x100400` middle-click -> hovered link opened in a new tab
  (`captures/live-exp-keymap-middleclick.log`).
- Each write was acknowledged and `op07` read-back stayed stale as expected.
- Restored record 3 to `0x101000` Forward with `keymap set --record 3 --code
  forward --apply` (wrote despite read-back already showing Forward); user
  confirmed the side button behaves as normal Forward again
  (`captures/live-exp-keymap-restore-forward.log`);
  `captures/live-exp-keymap-restored.txt` is byte-identical to baseline.

Final read-only check after all tests:
`polling 500 Hz`, active preset `Dpi3`, Dpi1..5 at 400/750/1600/2400/4050,
RGB restored (Dpi3 `#00FF00`), record 3 `0x101000 forward`.

## Still untested live

- Non-multiples of 50 for DPI (rejected by the CLI; formula behaviour
  UNVERIFIED), independent Y-axis DPI, and exact physical sensitivity at
  experimental DPI values.
- Device failure status bytes (`0xFF` / `0xFE`) and timeout/retry behaviour
  on real hardware (unit tests only so far).
- The original app's own view of a remapped key after our `op09` write (the
  original app stayed closed and was not reopened).
- Why `op07` key-map read-back stays stale, and whether any command refreshes
  it (UNKNOWN).

Phase 6 (GUI) has not been started; the library choice is still open for the
user to decide. Experimental live writes were done one at a time with a fresh
backup and a physical check, since read-back alone cannot verify the key map.
