# Plan - Button actions complete, profile tools and Quick mouse setup

Date: 2026-12-27. Approved features: #1 Button actions, #4 Profile tools,
#5 Quick mouse setup. #2 Macro Management stays blocked on passive captures.
No new crates, no Cargo changes, no git operations (repo is not a git
repository). Developer credit stays `mayzen` only. UI tokens unchanged.

## Scope and evidence

- Button actions: `FixedAction` gains DPI + / DPI - and the remaining 16
  multimedia entries from the original app's 18-entry table at `0x2D062C`;
  `KEYBOARD_KEYS` gains every non-modifier record (106 keys) from the
  original keyboard table at `0x2D0380`. Only wire-captured actions are
  `Confirmed`; `MiddleClick`/`RightClick`/`Back` stay `LiveTested`; all
  uncaptured entries are `Experimental` in protocol/CLI and shown directly in
  the GUI with plain labels (GUI has no Experimental toggle).
- Profile tools (all local-file only, never touch the mouse):
  - Rename: rewrite `# profile:` in place, keep file/timestamp/contents;
    refuse duplicates case-insensitively; add original app's forbidden
    characters `<>:"/\|?#%&*=` to `validate_profile_name`.
  - Copy: save source backup under a new name + timestamp.
  - Reset: confirmed rewrite to factory defaults (`factory_default_backup`)
    keeping name/path/descriptor; mouse untouched.
  - Export: JSON envelope (`format: "m725-control-profile"`, `version: 1`,
    `name`, `exported`, `summary`, `backup_v1`) with a zero-dependency writer
    and minimal flat-JSON parser; `create_new` (never overwrite); auto-create
    parent dirs; default path `<profiles>/../exports/<stem>.json`.
  - Import: accept JSON envelope or plain v1 backup/profile text; optional
    "Save as" override; duplicate names refused.
  - Original app evidence: decompiled functions `0x46ed50`, `0x46edb0`,
    `0x46ede0`, `0x46f9c0`, `0x46ee40`, `0x46f080`, `0x46f5b0`, `0x40c940`;
    XML labels/messages in `DeviceProfile.xml`, `DpiSetControl.xml`,
    `lan_en.xml`. Linker controls are hidden in the original UI and stay
    unsupported.
- Quick mouse setup: Windows only, spawns
  `rundll32.exe shell32.dll,Control_RunDLL main.cpl @0` (the original
  `windowdeviceset_1` `ShellExecuteW` command); Performance page section with
  explanation, button, disabled state + note on non-Windows; toast on result.

## Steps

1. Protocol/CLI/GUI button actions: extend `FixedAction`, `KEYBOARD_KEYS`,
   `KNOWN_KEY_CODES`, `action_groups`, `keyboard_key_groups`; update tests.
2. `profile_store.rs`: forbidden chars, rename/copy/reset/export/import
   helpers, JSON writer/parser, path helpers; `model::factory_default_backup`.
3. GUI: Backups row buttons, `Import...` header button, five new modals,
   handlers, state fields, scenarios; `mouse_setup` module + Performance
   section.
4. Tests: unit tests for every helper, migration of stale expectations,
   scenario parsing, name suggestion, command constants.
5. Demo screenshots (light/dark, 1120x780 and 960x640) under
   `captures/live-receiver-verification/gui-*`; review each.
6. Docs: `PROTOCOL.md`, `PRODUCT.md`, `docs/phase6-gui.md`,
   `captures/INDEX.md`, this plan and ledger.
7. Gates: `cargo test --workspace`, `cargo check --workspace --all-targets`,
   `cargo build --workspace --release`; no leftover `m725-gui` process;
   `.impeccable` absent.

## Safety

- Demo mode only for all visual checks (`M725_GUI_DEMO=1`); no hardware
  writes in this round.
- No `0x15` upload, no macro work, no original app changes.
- Quick mouse setup only opens the Windows control panel dialog from an
  explicit button click; it does not send mouse protocol commands.
