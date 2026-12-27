# M725 Control

Independent configurator for the **Redragon M725-LIT** gaming mouse over USB
cable or the 2.4 GHz receiver: a native Windows desktop app, a scriptable CLI,
the USB/HID protocol implementation behind them, and a per-user Windows
installer.

M725 Control is not affiliated with or endorsed by Redragon; the mouse model
name is used only to identify the hardware. Developer: **mayzen**.

## Download

Windows 10/11 x64 builds are attached to the
[latest release](https://github.com/l0vxf/m725-control/releases/latest):

| File | What it is |
|---|---|
| [`setup.exe`](https://github.com/l0vxf/m725-control/releases/latest/download/setup.exe) | Per-user installer (9.5 MB). Installs to `%LOCALAPPDATA%\Programs\M725 Control`, no admin prompt; Start Menu and optional Desktop shortcuts; uninstallable from Settings > Apps. |
| [`m725-gui.exe`](https://github.com/l0vxf/m725-control/releases/latest/download/m725-gui.exe) | Single-file portable app (9.1 MB). No runtime files; just run it. |

Both are self-contained x64 executables (static C runtime, no external DLLs
beyond Windows itself) with the app icon and version resources embedded. The
GUI needs an OpenGL-capable display driver.

The release binaries are **unsigned** — no code-signing certificate — so
Windows SmartScreen may warn on first launch on another PC.

### Installer switches

```text
setup.exe --silent [--dir PATH] [--no-desktop] [--no-start-menu] [--launch] [--log PATH]
uninstall.exe --uninstall [--silent] [--log PATH]
```

Uninstalling removes the app, shortcuts and the "Apps & features" entry, and
keeps your data in `%LOCALAPPDATA%\M725Control` (backups, profiles, macros).

## What it does

- Live device state for DPI stages, polling rate, per-stage LED colour, button
  assignments, macros and receiver settings, with an explicit pending → apply
  workflow and backups/restore.
- Only wire-captured, verified operations are exposed for writing; anything
  not captured on the wire stays read-only or experimental and is marked as
  such in the protocol/CLI. Automated tests never touch hardware.
- Demo mode (`M725_GUI_DEMO=1`) runs the GUI from an embedded real capture
  without a mouse attached.

Feature details and the full capability matrix live in
[`PRODUCT.md`](PRODUCT.md); the wire-level protocol notes are in
[`PROTOCOL.md`](PROTOCOL.md).

## Repository layout

| Path | Contents |
|---|---|
| `crates/m725-protocol` | USB/HID packet encoding, decoding and validation |
| `crates/m725-device` | Device transport and high-level operations |
| `crates/m725-cli` | `m725-cli` command-line tool (dry-run by default) |
| `crates/m725-gui` | `m725-gui` / M725 Control desktop app (eframe/egui) |
| `crates/m725-setup` | Per-user installer/uninstaller (`setup.exe`) |
| `tools/` | Packaging and installer test scripts (`package-release.ps1`, `package-installer.ps1`, `test-installer.ps1`) |
| `docs/` | Design notes, phase write-ups, plans and ledgers |
| `design/logo/` | App mark (SVG + previews) |

Reference captures, the original vendor application, Ghidra and build output
are intentionally not committed.

## Build from source

Requires a recent stable Rust toolchain (MSVC on Windows).

```powershell
cargo test --workspace                 # unit/integration tests (no hardware needed)
cargo run -p m725-gui                  # run the GUI in debug
$env:M725_GUI_DEMO = '1'; cargo run -p m725-gui   # run without a mouse attached

pwsh tools/package-release.ps1         # stage the single-file dist\m725-gui.exe
pwsh tools/package-installer.ps1       # stage dist\setup.exe (embeds m725-gui.exe)
pwsh tools/test-installer.ps1          # hermetic silent install/uninstall test
```

`.cargo/config.toml` links the C runtime statically on Windows MSVC so release
binaries stay single-file.
