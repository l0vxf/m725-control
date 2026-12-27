# Product

<!-- impeccable:product-schema 1 -->

## Platform

adaptive

Native desktop app for Windows first, with Linux as a later target. The
visual language is a native desktop utility, not a web page in a window:
dark-first (Dark is the default appearance; Light and System remain in the
sidebar switch) with deep graphite surfaces, hairline borders, restrained
brushed-silver gradients for primary actions and a monochrome silver accent,
two weights of Segoe UI type (semibold and regular) at three sizes, and true
monospace data.

## Stack

delegated: Rust with `eframe`/`egui` 0.38. Chosen because the project is
already a pure-Rust workspace, the app must stay a single lightweight binary
without a webview or extra toolchains, it must work on Windows and later Linux,
and an immediate-mode toolkit fits live device state and an edit-then-apply
workflow. Pure logic stays in testable library modules; only the app shell
draws.

## Users

A Redragon M725-LIT owner on a desktop who wants to adjust DPI stages, polling
rate, per-stage LED colour, and button assignments without launching the
original vendor application. They use it in short sessions, often at a dim
desk, and care most that changes are understood before they reach the mouse
and that the mouse can always be restored.

Inferred from the project brief and `PROTOCOL.md` because the user delegated
the Phase 6 choice and told the agent to proceed; no separate user interview
was run.

## Product Purpose

A focused configuration tool for the Redragon M725-LIT over its USB cable or
2.4 GHz receiver that replaces the vendor app for the features confirmed on the
wire. Success means the user can read the mouse, change a setting, see what is
pending, apply it, keep a backup when they want one, and restore the previous
state without surprises.

## Positioning

Protocol-first and honest about limits: the app writes the captured commands
the UI offers, shows the pending-change summary and the exact byte diff for the
pending changes, keeps backups strictly manual, and tells the truth when the
hardware cannot verify a write (the `op07` key-map read-back is stale after
`op09` writes).

## Operating Context

- Redragon M725-LIT (VID `0x320F`, config collection `0xFF1C:0x0092`) over
  either the USB cable (PID `0x226E`) or the 2.4 GHz receiver (PID `0x226F`,
  same usage page/usage); both support configuration reads and writes through
  the captured recipes (`PROTOCOL.md` 5.6 for the receiver mode-2 chunks and
  write recipes). `--link auto` and the GUI auto-select the wired collection
  when both are present (matching the original app, which switches to wired as
  soon as the charging cable is plugged in), otherwise the receiver. The
  read-only `battery` command keeps its `opAA` wake + `op1A` poll on the
  receiver; the GUI Overview shows the same percent and charging state in a
  read-only battery chip (large 22px glyph, strong 14px label, level-coloured
  fill) fed by one `op1A` poll per read/apply.
- The original Redragon app should stay closed while this app is used.
- Reads are safe and run on launch. Writes are never automatic: Apply writes
  the pending edits on click, and Restore / Load write straight to the mouse
  (asking first only when pending edits would be replaced). No backup is
  created automatically.
- Restore defaults loads factory values as pending edits and never writes to the
  mouse until Apply: each page resets its own settings (Backups stages the whole
  mouse's defaults), and a Restore app defaults button above the theme switch
  stages every page and returns the theme to Dark (the default appearance)
  immediately. The page action sits at the bottom of each editing page's
  scroll content, above the colophon (Overview and About have no page reset);
  Read from mouse stays in the title row. Discard still returns to the last
  read state, and saved profiles and backups are untouched.
- Backups are v1 text files compatible with `m725-cli backup`/`restore`,
  created only by "Save backup now" and removable from the app.
- Named profiles are local v1 text files with a `# profile: <name>` comment,
  kept in the per-user data folder (`profiles/`) and loadable through
  `m725-cli` too. From the Backups page each saved profile can also be
  renamed in place, copied under a new name, reset to factory defaults
  (confirm first), exported to a JSON file, or deleted; `Import...` adds a
  profile from a JSON export or a plain v1 backup/profile text file. None of
  these tools touch the mouse.
- Quick mouse setup (Performance page): a button that opens the Windows Mouse
  Properties dialog (`rundll32.exe shell32.dll,Control_RunDLL main.cpl @0`, the same
  command the original app's `windowdeviceset_1` button runs). It changes
  Windows pointer/wheel/double-click settings on this PC, not the mouse; on
  non-Windows builds the button is disabled with a short note.
- Macro Management (Macros page, seventh sidebar item; local library at
  `%LOCALAPPDATA%\M725Control\macros\macros.json`, overridable with
  `M725_GUI_DATA_DIR`): create, rename (10 characters max), edit, delete,
  export and import `.mac` files. Steps are added manually or captured with an
  in-window recorder (keys and left/right/middle clicks inside the capture
  area only; no OS hook; modifier keys are added as explicit Ctrl/Shift/Alt/Win
  steps). A macro is limited to the 512-byte on-wire payload cap. Library
  edits are local until Apply; the whole list is uploaded with `0x15` before
  the key map whenever the key-map draft references a macro or a pending list
  upload exists with references (receiver: 24-byte chunks; wired: one packet
  of at most 56 bytes). Apply refuses unresolved references or unsupported
  macro codes before sending anything. Nothing is read back from the macro
  slots (no read-back opcode was observed).

## Capabilities and Constraints

- Read settings, key map and descriptor; show connection state.
- Edit DPI (50..=10,000 step 50, by stepper or per-stage slider), preset
  enable, active preset, per-stage LED RGB, polling rate (125, 250, 500 or
  1,000 Hz), debounce (6, 8 or 12 ms), and the four sleep timers (Bluetooth
  Level 1/2, 2.4G Level 1/2) from each field's original option list. Every DPI
  preset shows its factory default value (Default 400 / 800 / 1,600 / 2,400 /
  4,000 DPI) beside the current value. Restoring defaults uses the captured
  factory baseline: those DPI presets and LED colours (red, blue, green, cyan,
  purple, all enabled, Dpi3 active), polling 500 Hz, debounce 8 ms, sleep
  3/10/3/10 min, and the original button map (Left click, Middle click, Right
  click, Forward, Back, DPI Cycle and the two unknown factory codes, records
  8-41 empty). A stored value outside a listed set is preserved as read and
  never silently clamped.
- Named local profiles: save the last read/applied state under a name (1-40
  characters, no control characters and none of `<>:"/\|?#%&*=`, unique
  case-insensitively), load one straight to the mouse, or delete the local
  file. Saving is disabled while edits are pending; the sidebar selector
  shows the last saved/loaded name. Each saved profile row also offers
  Rename (rewrites the stored name in place, keeping file, timestamp and
  contents), Copy (new name, fresh timestamp, source kept), Reset (after
  confirmation, replaces the saved DPI presets, Performance settings and
  button map with factory defaults while keeping the name, file and
  descriptor block), and Export (writes a JSON file
  `{"format":"m725-control-profile","version":1,"name",...,
  "backup_v1":"<v1 text>"}`, never overwriting an existing file, creating
  missing folders). `Import...` accepts that JSON envelope or plain v1
  backup/profile text, saves it as a new timestamped profile, refuses
  duplicate names, and offers an optional "Save as" name override (required
  for a bare v1 backup with no `# profile:` line). The JSON envelope is this
  app's own format, not byte-compatible with the original Redragon app's
  exports. Profile "Reset" only rewrites the saved file; the mouse is not
  changed. The original app's program-linker controls are hidden and not
  implemented.
- Edit the six physical button records the app shows (records 0-5: Left,
  Middle, Right, Forward, Back, DPI cycle) plus any non-empty later record
  (records 8-41; empty on this mouse) with
  these actions: Left click, Middle click, Right click, Back, Forward, DPI +,
  DPI -, DPI Cycle; the 18 multimedia actions in the original app's order
  (Open Player, Play/Pause, Stop, Pre Track, Next Track, Volume -,
  Volume +, Mute, WWW Home, WWW Refresh, WWW Stop, WWW Back, WWW Forward,
  WWW Favorites, WWW Search, My Computer, Calculator, Email); Fire (interval
  in ms + key count); standard keyboard keys (106 curated USB HID usages);
  Sleep, Wake Up, Power; the 11 Office Key functions in the original
  app's order: Open, New, Undo, Save, Copy, Cut, Paste, Find, Select All,
  Zoom Out, Zoom In; and the stored macros in the Macro group. A macro
  assignment carries one of the five release modes (Regular, Release Stop,
  Press Down, Release Immediately, or repeat N times with Rate 1-255),
  editable inline under the row. A macro reference whose index is not in the
  local library shows `(not in library)` and blocks Apply until that macro is
  created/imported or the button is reassigned. Records 6 and 7 (unknown
  factory codes `0xA03000`/`0xA03100`) are not listed, edited or counted by
  the app; they stay untouched in the 42-record key-map block and are written
  back exactly as read. Unknown factory codes on any visible extra record and
  unsupported `70`/`71` macro shapes are preserved and locked. Button-map
  read-back can be stale, so the UI says so and never presents stale
  read-back as confirmation; verify by pressing the button.
- No Experimental opt-in in the GUI: every action and setting the UI offers
  applies directly, with plain labels. That covers all four polling rates,
  all three debounce values, every listed sleep option, custom per-preset LED
  RGB, DPI 50..=10,000 step 50 (the protocol and CLI still encode up to
  the 12,800 formula maximum), all 40 fixed actions, Fire with any non-zero
  interval and key count (1-255), the curated 106-key standard USB HID
  keyboard set (letters, digits, editing/punctuation, F1-F24, navigation,
  number pad, international/extra keys), modifier combinations and Win. The
  CLI keeps its `--experimental` flags and the protocol keeps its evidence
  metadata: only wire-captured action encodings are Confirmed there, while
  the remaining original-app table entries (DPI +/-, 16 multimedia actions,
  the other Office actions, all keyboard keys beyond A/B, and keyboard
  modifiers/combos beyond the captured set) require `--experimental` to
  write. For macro steps, only keyboard `a`/`b`/`c` and mouse buttons 1/2 are
  wire-confirmed; every other selectable key, mouse button 3 and the
  Ctrl/Shift/Alt/Win modifier usages require `--experimental` in the CLI and
  are offered directly by the GUI (no Experimental wording).
- Quick mouse setup (Performance page): a button that opens the Windows Mouse
  Properties dialog on this PC for pointer speed, double-click speed and
  pointer precision, mirroring the original app's Quick mouse setup section.
  It changes Windows settings, not the mouse; nothing is read from or
  written to the device. The hidden inline sliders in the original XML are
  vestigial and not reproduced.
- Backups: manual save only, list, Delete (with confirmation), and Restore.
  Restore writes the backup straight to the mouse (confirming first only when
  pending edits would be replaced) and always rewrites the key-map block.
  Legacy `pre-apply-*` files from older builds stay listed as ordinary
  backups.
- Explicitly unavailable and never written: an empty macro-list upload
  (`M=0`, never observed), wired macro uploads above 56 bytes or wired
  multi-packet uploads (never observed; use the 2.4 GHz receiver for larger
  lists), any global keyboard/mouse hook or background macro recording (the
  recorder only sees events delivered to the app window), macro slot clearing
  or read-back (no opcode observed), System Function values other than Sleep,
  Wake Up and Power, HID usages outside the curated 106-key table, keyboard
  modifier-only mouse-button records (8 records of the original table,
  preserved verbatim; modifiers exist only as explicit macro steps), arbitrary
  raw 24-bit codes, program-linked profiles (linker
  controls hidden in the original app), firmware/bootloader/reset paths, and
  unsupported opcodes. Configuration over
  the 2.4 GHz receiver is limited to the captured mode-2 read chunks and the
  captured settings/key-map write recipes (`PROTOCOL.md` 5.6). Polling,
  debounce and sleep values outside the confirmed sets or each field's original
  option list are refused; unknown factory codes, unsupported macro shapes,
  unlisted sleep values and unknown settings bytes stay preserved read-only.
- Optional per-user installer (`dist/setup.exe`, built by
  `tools/package-installer.ps1`; per-user, no UAC prompt, uninstall entry and
  uninstaller included). No background services.

## Brand Commitments

None imposed by the user. The app is an independent tool, not a Redragon
product; the mouse model name is used only to identify the hardware. The
original Redragon app stays untouched.

## Evidence on Hand

- `PROTOCOL.md`: confirmed protocol, layouts, wire vectors, live notes.
- `docs/phase5-implementation.md`: live test results and CLI behavior.
- `docs/phase6-gui.md`: GUI behaviour, developer hooks, demo-data visual
  verification and the live GUI/UI Automation results, including the parity
  pass (DPI sliders, named local profiles) and the Phase 7 confirmed features
  (four polling rates, debounce, sleep timers, grouped button actions with
  inline Fire/keyboard editors; live GUI read/edit/apply/revert verified
  2026-12-26; later that day the GUI moved to direct Apply/Restore, manual-only
  backups with Delete, and no Experimental opt-in, then added the factory
  default labels, page/app Restore defaults actions, the 10,000 GUI DPI cap,
  and removed the "About" and macros callouts; it was then redesigned with the
  Precision Instrument visual system, briefly made dark and bold, then given a
  final premium dark-graphite-and-silver polish pass at user request — Dark
  default, pinned `#101113` ground, `#181A1D` panels, `#202327` cards,
  `#34383D` hairline borders, `#E5E7EB` ink, `#BFC4CC` / `#D4D8DE` silver
  accent and interactive highlight, brushed-silver gradients on primary
  buttons and active navigation, cool satin Light theme, 24/14/12px type in
  two weights (semibold and regular), 16px icons at one 1.6px stroke, spacing
  on the 4/8/12/16/24/32 grid, barely-visible grain; a read-only Overview
  landing page with a painted mouse and six numbered button callouts plus
  Active stage, Polling, Button map and Saved state cards; a single-word
  `Applied` confirmation toast (icon, `Applied`, close) with full worker notes
  in the hover tooltip;
  91 `m725-gui` tests / 226 workspace tests; 30 baseline and 34 final captures
  with 10 before/after pairs in `captures/silver/polish/`, and 17 light/dark
  composites in `captures/silver/`; Light and System kept in the sidebar
  switch).
- `docs/parity-pass-design.md` and `docs/superpowers/plans/2026-12-25-safe-parity-pass.md`:
  approved design and implementation plan for the parity pass.
- `docs/parity-capture-findings.md`: what the passive capture session
  confirmed, inferred, or left unavailable. Status: implemented per the
  approved Phase 7 design.
- `docs/superpowers/specs/2026-12-26-gui-defaults-and-reset-design.md` and
  `docs/superpowers/plans/2026-12-26-gui-defaults-and-reset.md`: approved
  design and implementation plan for the factory-default labels, 10,000 GUI
  DPI cap, page/app Restore defaults actions and callout removal.
- `docs/superpowers/specs/2026-12-26-precision-instrument-ui-redesign.md` and
  `docs/superpowers/plans/2026-12-26-precision-instrument-ui-redesign.md`:
  approved design and implementation plan for the Precision Instrument
  redesign and its final dark-graphite-and-silver polish pass (pinned
  `#101113`/`#181A1D`/`#202327`/`#34383D` palette, `#E5E7EB` ink, `#BFC4CC`
  accent with `#D4D8DE` highlight, brushed-silver action ramp, two weights
  and 24/14/12px sizes, 16px/1.6px icons, 4/8/12/16/24/32 spacing, radius
  8/10/12/16, `#D4D8DE→#BFC4CC` light grain tint at ~3%; 17 theme tests, 91
  GUI tests / 226 workspace tests, 30 baseline and 34 final captures with 10
  pairs in `captures/silver/polish/` and 17 refreshed light/dark composites
  in `captures/silver/`).
- `docs/superpowers/specs/2026-12-26-gui-battery-chip-design.md` and
  `docs/superpowers/plans/2026-12-26-gui-battery-chip.md`: approved design and
  implementation plan for the Overview read-only battery chip (neutral chip
  left of the connected pill, 16px drawn battery icon with proportional fill,
  `98%` / `98% · charging` / `100% · fully charged` / `—`, narrow-width
  percent-only then hidden fallback, one `op1A` poll per read/apply with a
  failed poll never blocking the settings load; the snapshot/`Applied` result
  is emitted before the one battery poll so a failing receiver poll cannot
  delay it, and a link change drops the old link's battery; polish follow-up:
  inset fill bar keeps the outline legible near full, the hover tooltip is
  scoped to the chip, and a compact charging chip swaps in a 16px bolt glyph);
  279 workspace tests, demo captures at default and 960x640, live read-only
  receiver check matching `m725-cli battery` 93% not charging
  (`captures/live-receiver-verification/`).
- `docs/superpowers/specs/2026-12-27-gui-about-page-design.md` and
  `docs/superpowers/plans/2026-12-27-gui-about-page.md`: approved design and
  implementation plan for the minimal static About page (sixth sidebar item,
  no device actions, renders while loading or disconnected; app mark, name,
  one-paragraph description, independence note, `DEVELOPER mayzen`); version
  labels in About, the sidebar footer and every page colophon now derive from
  `Cargo.toml` (`v0.1.0`); 280 workspace tests at that checkpoint, demo
  captures `gui-about.png` and `gui-about-disconnected.png`.
- `docs/superpowers/specs/2026-12-27-gui-about-page-alive-design.md` and
  `docs/superpowers/plans/2026-12-27-gui-about-page-alive.md`: research-driven
  alive iteration of the About page (two-card row: app identity card + larger
  developer spotlight card with 88px silver medallion, centered `mayzen` at
  24px and role line; slow 6s breathing halo, 80° orbit arc and 150ms hover
  glow/drift limited to About; `M725_GUI_REDUCED_MOTION=1` opt-out). Evidence:
  refreshed `gui-about.png`, `gui-about-disconnected.png`, new
  `gui-about-narrow.png` at 960x640; light and reduced-motion frames checked;
  283 workspace tests at that checkpoint.
- `docs/superpowers/specs/2026-12-27-gui-about-developer-photo-design.md` and
  `docs/superpowers/plans/2026-12-27-gui-about-developer-photo.md`: replaced
  the medallion's `M` monogram with mayzen's supplied photo, using the full
  square frame scaled down with no crop or zoom, masked to a circle and
  embedded as `crates/m725-gui/assets/mayzen-portrait.png` inside the 88px
  brushed-silver medallion (monogram kept only as decode fallback). Evidence:
  recaptured `gui-about.png`, `gui-about-disconnected.png` and
  `gui-about-narrow.png`; light and reduced-motion frames checked; 285
  workspace tests at the final gates.
- `docs/superpowers/specs/2026-12-27-gui-logo-integration-design.md` and
  `docs/superpowers/plans/2026-12-27-gui-logo-integration.md`: applied the
  approved M725 Control logo (`design/logo/m725-control-mark.svg`; graphite
  tile, brushed-silver mouse/M outline, steel-blue wheel accent) as
  `crates/m725-gui/assets/m725-mark.png` in `icons::paint_mark` for the 48px
  sidebar title, 56px About identity card and 56px disconnected connection-note
  badge, plus the native window icon via `ViewportBuilder::with_icon` (and
  since 2026-12-27 a multi-size `assets/m725.ico` linked into the Windows exe
  through `build.rs`).
  Evidence: recaptured `gui-about.png`/`gui-about-disconnected.png`/
  `gui-about-narrow.png`, new `gui-disconnected-note.png`; light frame checked;
  286 workspace tests at the final gates.
- `docs/superpowers/specs/2026-12-27-gui-footer-restore-design.md` and
  `docs/superpowers/plans/2026-12-27-gui-footer-restore.md`: moved each editing
  page's `Restore defaults` button from the title row to a footer strip at the
  bottom of the scroll content above the colophon (`Read from mouse` stays in
  the header; Overview and About have no page reset; staged-only behavior
  unchanged). Evidence: `gui-page-footer-backups.png`; 284 workspace tests at
  the final gates.
- `docs/superpowers/plans/2026-12-27-gui-office-button-functions.md` and
  `...-ledger.md`: added the nine missing Office Key mouse-button functions
  (Open, New, Save, Cut, Paste, Find, Select All, Zoom Out, Zoom In) alongside
  the existing Undo and Copy, giving 22 fixed actions and an 11-entry Office
  Key chooser in the original app's dropdown order. Wire codes come from the
  original executable's Office table at file offset `0x2D0338`; Copy/Undo stay
  wire-confirmed while the nine new entries are `Experimental` in the
  protocol/CLI and offered directly by the GUI (no Experimental toggle).
  Demo evidence: `gui-buttons-office-open.png`, `gui-buttons-office-edit.png`,
  `gui-buttons-office-end.png`, `gui-buttons-office-zoom-in.png` (Zoom In
  staged as `0x20102E`), `gui-profile-save.png`. The earlier custom Profile
  name right-click menu experiment was removed. 286 workspace tests (26
  suites); release build succeeded. Follow-up (same plan/ledger): the chooser
  now lists Fire and Keyboard as one entry each (`Fire`, `Keyboard`) instead
  of 2 Fire presets and 4 keyboard presets — 24 choices total (22 fixed + 2).
  Picking either switches the row to that kind (keeping its existing
  timing/key when already one, else `Fire 50 ms / 2 keys` or `Keyboard A`)
  and the inline row editors set timing, key and modifiers. Evidence:
  `gui-buttons-chooser-fire-keyboard.png`,
  `gui-buttons-fire-keyboard-selected.png`,
  `gui-buttons-keyboard-inline.png`, `gui-buttons-fire-inline.png` (demo
  draft only, nothing applied).
- `docs/superpowers/plans/2026-12-27-gui-button-actions-profile-tools-quick-mouse.md`
  and `...-ledger.md`: implemented the remaining approved original-app
  features - full Button actions (40 fixed actions: DPI +/-, 18 multimedia
  entries, 11 Office keys, plus mouse/system; 106 curated keyboard keys), the
  profile tools (Rename, Copy, Reset, Export, Import with confirm modals on
  the Backups page) and Quick mouse setup on the Performance page. Evidence:
  `gui-backups-profile-tools.png`, `gui-rename-profile.png`,
  `gui-copy-profile.png`, `gui-confirm-reset-profile.png`,
  `gui-export-profile.png`, `gui-import-profile.png`,
  `gui-performance-quick-mouse.png` (light and dark, plus 960x640 narrow
  checks), and `m725-gui/src/mouse_setup.rs` tests. Macro Management was still
  blocked on passive captures at that point.
- `docs/superpowers/specs/2026-12-27-gui-macro-management-design.md` and
  `docs/superpowers/plans/2026-12-27-macro-management.md` (+ `-ledger.md`):
  Macro Management from the 2026-12-27 passive captures (`captures/m01`-`m09`
  and `m06b`/`m06c`, `PROTOCOL.md` 5.5): protocol builder/library/`.mac`
  files, device `Link::upload_macros`, CLI `macro upload` and
  `keymap set --code macro:...`, GUI macro storage, model/worker upload order
  and the Macros page (seventh sidebar item) with library list, step editor
  and in-window recorder, plus the Macro group and inline release timing on
  the Buttons page. Demo evidence: `gui-macros.png` (+ `-narrow` 960x640,
  `-dark`), `gui-macros-editor.png`, `gui-macros-recorder.png`,
  `gui-macros-empty.png`, `gui-macros-corrupt.png`,
  `gui-buttons-macro-group.png`; 349 workspace tests at the final gates.
  Automated tests use scripted transports and demo mode only. Live-verified
  2026-12-27 over the 2.4 GHz receiver with the CLI (user present): the
  52-byte 2-macro list uploaded in 3 `op15` chunks (all echoed), record 3
  assigned `macro:0:stop` (`op09` acknowledged), the Forward side button
  typed a single `a` in Notepad, and the baseline key map was restored
  (`read-back verification: exact match`; Forward no longer typed). Logs:
  `captures/live-receiver-verification/macro-upload-*`.
- Overview polish (2026-12-27, requested follow-up): Overview button callouts
  now resolve macro references through the local macro library (`Macro
  macro_1 · Release Stop` instead of `0x700001 (unknown)`; missing entries read
  `Macro #<n> <release> (not in library)`); the read-only battery chip is
  larger and brighter (32px chip, 22px battery/bolt glyph, strong 14px label,
  `BORDER_STRONG()` outline, level-coloured fill bar/bolt); the Windows exe
  now embeds the app icon (`assets/m725.ico` -> `assets/m725-icon.res`, linked
  by a std-only `build.rs` on MSVC, alongside the runtime window icon).
  Demo evidence: `gui-overview-macro.png`, `gui-overview-macro-dark.png`,
  `gui-overview-macro-narrow.png`, `gui-overview-battery-light.png`,
  `gui-overview-battery-dark.png`; new `overview-macro` scenario; 352
  workspace tests pass at the final gates.
- Single-file Windows release (2026-12-27): `pwsh tools/package-release.ps1`
  stages `dist/m725-gui.exe` as the only file. The release exe uses the Windows
  GUI subsystem (no console window), links the MSVC C runtime statically via
  `.cargo/config.toml` (`+crt-static`; imports only OS DLLs, no
  `VCRUNTIME140.dll`/UCRT redistributable), and embeds icon + version info
  (`assets/m725.rc` -> `assets/m725-icon.res`, `M725 Control` / `mayzen` /
  0.1.0.0). All assets are compiled in; user data lives under
  `%LOCALAPPDATA%\M725Control`. Verified: 2 = Windows GUI subsystem, no
  redistributable DLL imports, `RT_GROUP_ICON` + `RT_VERSION` present, demo
  smoke run exit 0 with the expected 1120x780 screenshot; 352 tests pass.
- Records 6 and 7 removed from the app UI (2026-12-27): the Buttons page lists
  only records 0-5 (Left, Middle, Right, Forward, Back, DPI cycle) plus any
  non-empty record from 8-41, and the Overview's assigned count now counts
  those six buttons ("All buttons assigned" / "N of 6 buttons assigned").
  Records 6/7 (`0xA03000`/`0xA03100`) are still carried untouched in the
  42-record key-map block and restored to their factory values by Restore
  defaults, so no wire write changes. Demo evidence:
  `gui-buttons-six-records-light.png`, `-dark.png`, `-narrow.png`,
  `gui-buttons-extras-light.png`; 353 workspace tests pass.
- Per-user installer `dist/setup.exe` (2026-12-27): `pwsh
  tools/package-installer.ps1` builds the new `crates/m725-setup` binary
  (release, Windows GUI subsystem, static CRT, embedded icon/VERSIONINFO +
  manifest, `windows 0.62.2` already in the lockfile) with the staged
  `dist/m725-gui.exe` embedded, and stages it as `dist/setup.exe` (9.49 MB).
  Interactive install dialog installs for the current user to
  `%LOCALAPPDATA%\Programs\M725 Control` with no UAC prompt, creates Start
  Menu and optional Desktop shortcuts (COM `IShellLink`), writes a standard
  HKCU "Apps & features" uninstall entry (`Publisher mayzen`, `DisplayVersion
  0.1.0`, `EstimatedSize`, `QuietUninstallString`), and copies itself as
  `uninstall.exe`; Finish launches the app when checked. The installed
  uninstaller confirms, removes app/shortcuts/registry entry, keeps user data
  in `%LOCALAPPDATA%\M725Control`, removes the folder and self-deletes.
  Silent mode (`--silent [--dir] [--no-desktop] [--no-start-menu] [--launch]
  [--log]`, `uninstall.exe --uninstall --silent`) and test-hook environment
  overrides keep automated tests away from the real Start Menu, Desktop and
  Apps & features registry. Evidence: `captures/installer/setup-install.png`,
  `setup-installed.png`, `setup-uninstall.png`, `setup-uninstalled.png`;
  `tools/test-installer.ps1` passes 40 checks; `m725-setup` 5 unit tests.
- `docs/superpowers/specs/2026-12-26-gui-overview-and-minimal-toast-design.md`
  and `docs/superpowers/plans/2026-12-26-gui-overview-and-minimal-toast.md`:
  approved design and implementation plan for the read-only Overview dashboard
  (first and default sidebar page: painted mouse hero with six numbered button
  callouts, Active stage, Polling, Button map and Saved state cards, no edit
  controls or Restore defaults) and the single-word `Applied` confirmation
  toast (icon, `Applied`, close; warnings and notes in the hover tooltip); 91
  `m725-gui` tests / 226 workspace tests, 30 baseline + 34 final captures, 10
  before/after pairs and 17 light/dark composites at 960x640 / 100%.
- `docs/receiver-config-design.md` and
  `docs/superpowers/plans/2026-12-26-receiver-config.md`: approved design and
  plan for 2.4 GHz receiver configuration (mode-2 read chunks, captured
  settings/key-map write recipes, `--link` CLI selection, GUI auto link
  detection, wake retry and connection-type wording). Wire evidence lives in
  `PROTOCOL.md` 5.6 and `captures/INDEX.md`. Live replacement-app verification
  completed 2026-12-26 (explicit approval per write): `captures/live-receiver-verification/`
  logs and screenshots; results in `PROTOCOL.md` 5.6 and `docs/phase6-gui.md`.
- `docs/superpowers/specs/2026-12-26-phase7-confirmed-features-design.md`,
  `docs/superpowers/plans/2026-12-26-phase7-confirmed-features.md` and
  `docs/phase7-implementation.md`: approved design, implementation plan, and
  protocol/CLI/GUI implementation, safety matrix, TDD, demo verification and
  live CLI/GUI verification record for Phase 7. After explicit approval on
  2026-12-26, live CLI and GUI writes were run and the mouse was restored with
  the baseline block written and read back byte-identical. Physical
  button-press confirmation was obtained on the Forward side button for
  Volume + (Windows volume 40% -> 44%), keyboard A (typed `a`), Ctrl+B
  (Ctrl+B key-down) and Fire 50 ms / 2 keys (two left clicks 55 ms apart);
  other remapped actions, keyboard combos and Fire parameters were not
  physically pressed/observed. A full screen-reader speech session (skipped
  by the user) and Linux (no WSL or Linux target installed) remain
  unverified.
- `docs/phase7-capture-plan.md`: the passive capture plan, executed
  2026-12-25/26 (original app wrote; this project only recorded).
- `captures/live-backup-2026-12-25.txt`: real baseline snapshot used for demo
  data and visual checks.

## Product Principles

1. Safe by default: reading never writes; writes happen only on an explicit
   click, pending edits are shown before Apply, and backups are manual and
   reversible.
2. Say what is known: the GUI never claims stale key-map read-back confirms a
   write; the CLI and protocol keep evidence labels for their own output.
3. Never fake confirmation: stale key-map read-back is disclosed, not hidden.
4. Keep the mouse usable: warnings when a change could remove left click.
5. The tool disappears into the task: bold, legible, keyboard-reachable
   controls with no decorative noise.
