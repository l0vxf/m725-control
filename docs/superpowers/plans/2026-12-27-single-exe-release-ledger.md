# Ledger - single-file Windows release (2026-12-27)

Plan: `docs/superpowers/plans/2026-12-27-single-exe-release.md`

## Status: DONE

- **GUI subsystem**: `#![cfg_attr(not(debug_assertions), windows_subsystem =
  "windows")]` in `crates/m725-gui/src/main.rs`; `dumpbin /headers` on
  `target/release/m725-gui.exe` reports `2 subsystem (Windows GUI)`. Debug
  builds keep the console.
- **Static CRT**: `.cargo/config.toml` sets
  `[target.x86_64-pc-windows-msvc] rustflags = ["-C",
  "target-feature=+crt-static"]`. `dumpbin /dependents` lists only Windows
  system DLLs for both `m725-gui.exe` and `m725-cli.exe` — no
  `VCRUNTIME140.dll`, no `api-ms-win-crt-*`. No new crates, no Cargo.toml
  edit.
- **Resources**: `crates/m725-gui/assets/m725.rc` keeps icon ID 1 and adds
  VERSIONINFO ID 1 (ProductName/FileDescription `M725 Control`, CompanyName
  `mayzen`, FileVersion/ProductVersion 0.1.0.0, OriginalFilename
  `m725-gui.exe`, InternalName `m725-gui`, LegalCopyright
  `Copyright (c) mayzen`). Recompiled to `assets/m725-icon.res` with
  `rc.exe` 10.0.26100.0; `build.rs` watches `m725.rc` too. Verified via
  `FindResource`: `RT_GROUP_ICON` #1 and `RT_VERSION` #1 present; file
  properties read back `M725 Control` / `mayzen` / 0.1.0.0.
- **Packaging**: `tools/package-release.ps1` builds release and stages the
  single executable at `dist/m725-gui.exe` (also `-SkipBuild`), printing size,
  version and SHA256. `dist/` added to `.gitignore`. Staged file: 9,490,432
  bytes (9.05 MB), SHA256
  `2d531b1b1a9884d8ac381e3cce7858ec8be11d158d03539e492d8cfffb01fd11`,
  byte-identical to `target/release/m725-gui.exe`.
- **Smoke test (no hardware)**: demo `overview-macro` run of both
  `target/release/m725-gui.exe` and `dist/m725-gui.exe` exited 0 and wrote a
  1120x780 screenshot matching the recorded capture size.
- **Docs**: `docs/phase6-gui.md` new "Single-file Windows release" section,
  `PRODUCT.md` changelog bullet, this plan and ledger.
- **Gates**: `cargo test --workspace` 352 passed / 0 failed (with static CRT);
  `cargo check --workspace --all-targets` clean; `cargo build --workspace
  --release` success; no leftover `m725-gui`/`m725-cli` processes; temp check
  folder removed.

## Notes

- `m725-gui.exe` requires 64-bit Windows (x86_64) and an OpenGL-capable
  display driver (eframe glow backend); no installer, no runtime files.
- If `assets/m725.rc` or `m725.ico` changes, recompile the `.res` manually as
  documented in `build.rs`; `build.rs` links the precompiled resource and does
  not invoke `rc.exe`.
