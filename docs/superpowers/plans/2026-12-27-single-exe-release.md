# Single-file Windows release (2026-12-27)

Requested follow-up: "make the release into a single exe app".

Starting point: `target/release/m725-gui.exe` (9.3 MB) already held all assets
embedded, but it used the console subsystem (a console window opened behind
the GUI) and imported `VCRUNTIME140.dll` plus UCRT `api-ms-win-crt-*` DLLs, so
it was not a clean single-file app on a PC without the VC++ redistributable.

## Changes

- `crates/m725-gui/src/main.rs`: `#![cfg_attr(not(debug_assertions),
  windows_subsystem = "windows")]` so the release exe is a windowed app with no
  console window; debug builds keep the console.
- `.cargo/config.toml` (new): `[target.x86_64-pc-windows-msvc] rustflags =
  ["-C", "target-feature=+crt-static"]` statically links the MSVC C runtime
  for local builds. The exe now imports only Windows system DLLs.
- `crates/m725-gui/assets/m725.rc` (new) + regenerated
  `assets/m725-icon.res`: keeps the ID 1 icon and adds VERSIONINFO ID 1
  (ProductName/FileDescription `M725 Control`, CompanyName `mayzen`, version
  0.1.0.0, OriginalFilename `m725-gui.exe`). `build.rs` watches `m725.rc` too.
- `tools/package-release.ps1` (new): builds the release GUI and stages the
  single file at `dist/m725-gui.exe`, printing size, version and SHA256
  (`-SkipBuild` restages an existing binary). `dist/` added to `.gitignore`.
- `docs/phase6-gui.md`: new "Single-file Windows release" section under
  Running; `PRODUCT.md`: changelog entry.

## Verification

- `pwsh tools/package-release.ps1`: staged `dist/m725-gui.exe`, 9,490,432 bytes
  (9.05 MB), version 0.1.0.0 / `M725 Control`, SHA256
  `2d531b1b1a9884d8ac381e3cce7858ec8be11d158d03539e492d8cfffb01fd11`;
  identical to `target/release/m725-gui.exe`.
- `dumpbin /dependents`: only OS DLLs remain (kernel32, user32, gdi32,
  uiautomationcore, oleaut32, combase, api-ms-win-core-synch-l1-2-0, dwmapi,
  shell32, advapi32, ole32, hid, cfgmgr32, bcryptprimitives, OPENGL32, imm32,
  uxtheme, ntdll) — no `VCRUNTIME140.dll` or `api-ms-win-crt-*`.
- `dumpbin /headers`: `2 subsystem (Windows GUI)`.
- Win32 `FindResource`: `RT_GROUP_ICON` ID 1 and `RT_VERSION` ID 16 present;
  version resource reads back `M725 Control` / `mayzen` / 0.1.0.0.
- Demo smoke run of both `target/release/m725-gui.exe` and the staged copy
  (scenario `overview-macro`, temp data dir, no hardware): exit 0 and a
  1120x780 screenshot identical in size to the recorded capture.
- Gates: `cargo test --workspace` 352 passed / 0 failed; `cargo check
  --workspace --all-targets` clean; `cargo build --workspace --release`
  success; `m725-cli.exe` also has no redistributable DLL imports.
