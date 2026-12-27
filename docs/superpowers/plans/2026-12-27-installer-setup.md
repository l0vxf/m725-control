# Per-user installer `dist\setup.exe` (2026-12-27)

Requested follow-up: "make a separate installer (setup.exe)".

## Approach

`tools/package-release.ps1` already produced the single-file app
`dist\m725-gui.exe`. Inno Setup / NSIS were not installed and their downloads
were not reachable from this machine, so the installer is a small native Rust
program in a new workspace crate, `crates/m725-setup`, built with the existing
toolchain and the already-locked `windows 0.62.2` crate (used by
`accesskit_windows`; no new external crate is downloaded). No external
installer toolchain is needed at build or run time.

## Changes

- `Cargo.toml`: add `crates/m725-setup` to the workspace members.
- `crates/m725-setup/`
  - `Cargo.toml`: binary `m725-setup`; `windows 0.62.2` features for dialogs,
    COM/IShellLink, known folders and registry (Windows targets only).
  - `build.rs`: copies the staged `dist/m725-gui.exe` (or `M725_APP_EXE`) into
    `OUT_DIR` for `include_bytes!` (empty placeholder when absent so the
    workspace still builds), links `setup.res` on Windows MSVC.
  - `setup.rc` + `setup.manifest` -> `setup.res` (compiled with Windows SDK
    `rc.exe`): icon ID 1 (the app mark), VERSIONINFO ID 1 (`M725 Control
    Setup`, `mayzen`, 0.1.0.0), manifest (Common Controls 6 visual styles,
    PerMonitorV2 DPI, `asInvoker`), install dialog 100 and uninstall dialog
    101.
  - `src/main.rs`, `src/imp.rs`: installer/uninstaller implementation.
    - Interactive dialogs: Install (path, desktop shortcut and launch
      checkboxes; switches to an "installed" stage with Finish) and Uninstall
      (confirmation, completion message box).
    - Install to `%LOCALAPPDATA%\Programs\M725 Control` (per-user, no UAC):
      writes `m725-gui.exe`, copies itself as `uninstall.exe`, creates Start
      Menu and optional Desktop shortcuts via COM `IShellLink`, writes the
      HKCU uninstall entry (`DisplayName`, `DisplayVersion 0.1.0`, `Publisher
      mayzen`, `DisplayIcon`, `InstallLocation`, `UninstallString`,
      `QuietUninstallString`, `NoModify`, `NoRepair`, `EstimatedSize`,
      `InstallDate`).
    - Uninstall: removes app, both shortcuts and the uninstall entry, keeps
      `%LOCALAPPDATA%\M725Control` data, moves the running uninstaller out of
      the folder (rename), removes the folder, then a hidden `cmd.exe` deletes
      the renamed temp file after exit.
    - Silent/test switches: `--silent`, `--dir`, `--no-desktop`,
      `--no-start-menu`, `--no-launch`, `--launch`, `--uninstall`, `--log`;
      env test hooks `M725_SETUP_START_MENU`, `M725_SETUP_DESKTOP`,
      `M725_SETUP_UNINSTALL_SUBKEY`.
    - 5 unit tests (argument parsing, civil date for `InstallDate`, NUL-wide
      strings).
- `tools/package-installer.ps1`: stages the app if needed, builds
  `m725-setup` in release (with `dist\m725-gui.exe` embedded) and copies it
  to `dist\setup.exe`, printing size, SHA256, version and payload.
- `tools/test-installer.ps1`: hermetic end-to-end silent install/uninstall
  test using temp folders and a test registry key (40 checks).
- Docs: `docs/phase6-gui.md` (installer section), `PRODUCT.md` (capability
  wording + changelog), `captures/INDEX.md` (installer dialog captures);
  captures in `captures/installer/`.

## Verification

- `dist\setup.exe`: 9,491,xxx bytes (see ledger for final hash), version
  0.1.0.0 `M725 Control Setup`, x64 Windows GUI subsystem, static CRT (only
  OS DLL imports), resources RT_ICON/RT_GROUP_ICON/RT_VERSION/RT_MANIFEST/
  RT_DIALOG 100+101.
- `tools/test-installer.ps1`: all 40 checks pass.
- Interactive flow driven by PostMessage in a temp-scoped run: install dialog
  -> Install -> installed stage -> Finish exit 0; uninstall dialog ->
  Uninstall -> completion message -> folder/shortcuts/registry removed, no
  leftover temp file.
- Captures inspected: `setup-install.png`, `setup-installed.png`,
  `setup-uninstall.png`, `setup-uninstalled.png` (fixed clipped installed-stage
  text by growing dialog 100).
- Workspace gates: `cargo test --workspace` (all pass, includes 5 setup
  tests), `cargo check --workspace --all-targets` clean, `cargo build
  --workspace --release` succeeds.
