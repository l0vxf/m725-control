# SDD ledger — plan: docs/superpowers/plans/2026-12-25-safe-parity-pass.md

Setup: Workspace is not a git repository. No worktree, no commits, no git-based task scripts. Tasks are tracked here and in the plan checkboxes; each task closes with the named test command run and its result.

Pre-flight: Task 2 consumes Task 1 `profile_store::{profiles_dir, profile_text, save_profile, list_profiles, read_profile, delete_profile, ProfileEntry, validate_profile_name}` — names, parameters and return types match the plan. Task 3 (widgets/app slider) is independent of Task 2 except both touch `app.rs` in disjoint areas. Task 5 consumes all. No conflicts.
Ruling: Execute inline in this session without pausing between tasks — the user's continue instruction and the prior phase pattern; cost if wrong: slower than parallel subagents but same file ownership.

Task 1: complete — `cargo test -p m725-gui --test profile_store` → 8 passed, 0 failed. Observed compile failure before implementation (missing module). All planned tests included.

Task 2: complete — `cargo test -p m725-gui` → lib 8, main 1, backup_store 6, demo 2, model 10, profile_store 8, theme 3, worker 9: all pass, no warnings. Added Icon::Trash, profile fields/modals/scenarios, sidebar selector, Backups PROFILES section, demo profile seeding.

Task 3: complete — red tests observed (missing `snap_slider_value`, `dpi_slider_spec`), then `cargo test -p m725-gui` → lib 10, main 1, backup_store 6, demo 2, model 10, profile_store 8, theme 3, worker 9: all pass, no warnings. Added `widgets::step_slider`, `snap_slider_value`, `dpi_slider_spec`, integrated slider in each stage card.

Task 4: complete — Performance callout replaced with "Not available in this build" (250/125 Hz, debounce, BT/2.4G sleep); Buttons page callout added (fire, keyboard, multimedia, system, macros, Office keys). `cargo test --workspace` → 164 passed, 0 failed (cli 30, device 25, gui 49, protocol 60), no warnings. `cargo build --workspace --release` → succeeded, no warnings.

Task 5: complete — release + debug screenshots captured under `C:\Users\mayzen\AppData\Local\Temp\opencode\m725-shots\parity\` at 1120x780 and 960x640 (plus empty-profiles and disconnected states; Buttons tall shot capped at 1080 by the screen). Found and fixed the disconnected sidebar hint ("Connect the mouse to save a profile."). Docs updated: `docs/phase6-gui.md` parity section, `PRODUCT.md`, `docs/phase7-capture-plan.md` created. Final `cargo test --workspace` → 164 passed, 0 failed, no warnings; `cargo build --workspace --release` green after the final code change; Cargo.lock untouched; plan checkboxes all ticked.

All tasks complete.
