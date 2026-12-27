# Ledger - per-user installer `dist\setup.exe` (2026-12-27)

Plan: `docs/superpowers/plans/2026-12-27-installer-setup.md`

## Status: DONE

- **Approach**: Inno Setup / NSIS were not installed and their downloads were
  unreachable from this machine, so the installer is a native Rust binary in
  the new workspace crate `crates/m725-setup`, built with the existing
  toolchain and the already-locked `windows 0.62.2` crate (present via
  `accesskit_windows`; no new external crate). `installer/m725.iss` (the
  abandoned Inno script) and the empty `installer/` folder were removed.
- **Workspace**: root `Cargo.toml` members now include `crates/m725-setup`;
  `Cargo.lock` records `m725-setup` plus the `windows 0.62.2` features it uses
  (no new package versions).
- **Crate**: `crates/m725-setup/{Cargo.toml,build.rs,setup.rc,setup.manifest,setup.res,src/main.rs,src/imp.rs}`.
  - `build.rs` copies `dist/m725-gui.exe` (or `M725_APP_EXE`) into `OUT_DIR`
    for `include_bytes!`; an empty placeholder keeps `cargo test --workspace`
    building without the staged app (runtime error asks for a rebuild).
  - `setup.rc` / `setup.res` compiled with `rc.exe` 10.0.26100.0: icon ID 1
    (app icon), VERSIONINFO ID 1 (`M725 Control Setup`, `mayzen`, 0.1.0.0,
    OriginalFilename `setup.exe`, `Copyright (c) mayzen`), manifest (Common
    Controls 6, PerMonitorV2, `asInvoker`), dialogs 100 (install) and 101
    (uninstall).
  - Interactive dialogs: install (title, body, per-user path, "Create a
    desktop shortcut" checked, "Launch M725 Control when setup finishes"
    checked, Install / Cancel) → after Install the dialog switches to
    "M725 Control is installed" with Finish (Cancel and path hidden; the
    launch checkbox is kept so Finish honours it) → Finish launches the app
    when checked. Uninstall asks for confirmation, then shows a completion
    message box and removes app/shortcuts/registry entry/folder.
  - Installer: per-user, no UAC, default `%LOCALAPPDATA%\Programs\M725 Control`;
    writes `m725-gui.exe`, copies itself as `uninstall.exe`, `COM
    IShellLink` shortcuts `M725 Control.lnk` in Start Menu Programs and
    (optionally) Desktop, HKCU uninstall entry under
    `Software\Microsoft\Windows\CurrentVersion\Uninstall\M725 Control`
    (`DisplayName`, `DisplayVersion 0.1.0`, `Publisher mayzen`,
    `DisplayIcon`, `InstallLocation`, `UninstallString`,
    `QuietUninstallString`, `NoModify=1`, `NoRepair=1`, `EstimatedSize`,
    `InstallDate` UTC `YYYYMMDD`).
  - Uninstaller: removes the app, both shortcuts and the uninstall key, keeps
    `%LOCALAPPDATA%\M725Control` (backups, profiles, macros), renames the
    running `uninstall.exe` to `<parent>\.m725-uninstall-<pid>.tmp`, removes
    the folder, and spawns a hidden `cmd.exe /C ping … & del …` (with
    `.raw_arg` so the nested quotes survive) to delete the temp copy.
  - Flags: `--silent`/`/S`, `--uninstall`, `--dir PATH`/`--dir=PATH`,
    `--no-desktop`, `--no-start-menu`, `--no-launch`, `--launch`,
    `--log PATH`/`--log=PATH`; unknown/incomplete flags exit 2. Silent
    installs launch the app only with `--launch` (the interactive Finish
    button uses its checkbox). Test env hooks: `M725_SETUP_START_MENU`,
    `M725_SETUP_DESKTOP`, `M725_SETUP_UNINSTALL_SUBKEY`.
  - 5 unit tests (silent/install/uninstall/launch parsing, rejected flags,
    civil date for `InstallDate`, 8-digit install date, NUL-wide strings).
- **Packaging**: `tools/package-installer.ps1` stages the app if
  `dist\m725-gui.exe` is missing (`-BuildApp` rebuilds it first, `-AppExe`
  embeds a specific exe), builds `m725-setup` in release, copies
  `target\release\m725-setup.exe` to `dist\setup.exe`, prints size, SHA256,
  version and payload. Staged artifact: 9,949,184 bytes (9.49 MB), SHA256
  `6022c0126bcfd96e35196d6b6305216285915c09f2b38d767544540da7eb9fba`,
  payload `dist\m725-gui.exe` 9,490,944 bytes SHA256
  `b1ad63e6375ac7d34934d4f8625c76908072ed52a1d95e5621d7d7a45742c484`.
  (A later `cargo build --workspace --release` relinks `m725-setup` to a
  different hash because of linker build-id/PDB nondeterminism; `dist` keeps
  the tested copy — re-run `package-installer.ps1` to restage.)
- **Binary inspection** (`dumpbin`): x64, `2 subsystem (Windows GUI)`,
  static CRT — imports only `kernel32`, `user32`, `shell32`, `combase`,
  `ole32`, `advapi32`, `oleaut32`, `ntdll`, `api-ms-win-core-synch-l1-2-0`;
  file properties `M725 Control Setup` / `mayzen` / `0.1.0.0`; resources
  `RT_ICON #1-#7`, `RT_GROUP_ICON #1`, `RT_VERSION #1`, `RT_MANIFEST #1`,
  `RT_DIALOG #100, #101`.
- **Silent end-to-end test**: `tools/test-installer.ps1` passes all 40 checks
  using temp folders and `HKCU\Software\M725ControlSetupTest\Uninstall`:
  install exit 0, files + hashes, both shortcut targets/working dirs/icons/
  descriptions, every registry value, installed-app demo-mode screenshot run
  (exit 0, no hardware), silent uninstall exit 0, folder/shortcuts/registry
  removed, self-delete temp file gone, plus a `--no-desktop --no-start-menu`
  install/uninstall cycle.
- **Interactive test** (temp-scoped hooks, driven with `PostMessage`):
  install dialog captured (541x335), Install → installed stage → Finish exit
  0 with app/uninstaller/shortcuts/registry present; uninstall dialog →
  Uninstall → completion message box → exit 0 with folder, both shortcuts,
  registry key and temp copy all gone. First capture showed clipped body text
  in the installed stage; dialog 100 was grown by 8 dialog units (150→158),
  `setup.res` recompiled, and the recaptured `setup-installed.png` shows the
  full text. Default-path dialog was opened and closed via WM_CLOSE without
  installing: neither `%LOCALAPPDATA%\Programs\M725 Control` nor the real
  uninstall key exists, no leftover `setup`/`uninstall` processes.
- **Docs**: `docs/phase6-gui.md` installer subsection (+ capability line),
  `PRODUCT.md` capability wording and changelog bullet, `captures/INDEX.md`
  installer dialog table with captures in `captures/installer/`
  (`setup-install.png`, `setup-installed.png`, `setup-uninstall.png`,
  `setup-uninstalled.png`), this plan and ledger.
- **Gates**: `cargo test --workspace` 358 passed / 0 failed (353 existing + 5
  `m725-setup`); `cargo check --workspace --all-targets` clean;
  `cargo build --workspace --release` succeeds; temporary test folders,
  scripts and `HKCU\Software\M725ControlSetupTest` removed.

## Notes

- `setup.exe` and `uninstall.exe` are unsigned (no code-signing certificate),
  so Windows SmartScreen may warn when run on other PCs.
- Per-user only: no Program Files / all-users install and no UAC elevation.
- Regenerate `setup.res` with `rc /nologo /fo setup.res setup.rc` from
  `crates/m725-setup` after editing `setup.rc` or `setup.manifest`; `build.rs`
  links the precompiled resource and does not run `rc.exe`.
- `setup.exe` embeds the app at build time; rebuild and restage it with
  `tools/package-installer.ps1` whenever `dist\m725-gui.exe` changes.
