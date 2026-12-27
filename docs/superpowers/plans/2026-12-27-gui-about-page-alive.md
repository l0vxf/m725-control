# GUI About page - alive iteration implementation plan

**Goal:** make About feel alive and give the developer (`mayzen`) a larger,
premium spotlight while keeping the restrained graphite/silver system and
token rules. Design: `docs/superpowers/specs/2026-12-27-gui-about-page-alive-design.md`.

**Constraints:** product changes only in `crates/m725-gui`; spacing
4/8/12/16/24/32; type 24/14/12; existing palette tokens only; 16 px icons/1.6
stroke unchanged; no new deps/Cargo changes; no `.impeccable`; no commits/worktrees.

## Task 1: motion helpers (TDD)

Files: `crates/m725-gui/src/motion.rs`.

- [x] Add tests for `breathe(time, period)` (bounds, 0 at t=0, 1 at half period,
      periodic, monotonic first half) and `reduced_value` parsing
      (`1/true/yes/on` case-insensitive, anything else false).
- [x] Run `cargo test -p m725-gui --lib motion` and confirm RED.
- [x] Implement `breathe`, cached `reduced()` flag from
      `M725_GUI_REDUCED_MOTION`, `ambient_time(ctx) -> Option<f64>` (None when
      reduced or `animation_time <= 0`, otherwise 40 ms repaint request and
      clock), and make `enter`/`progress` short-circuit under reduced motion.
- [x] Run motion tests; then `cargo test -p m725-gui --lib`; ledger checkpoint.

## Task 2: layout helpers + About cards (TDD)

Files: `crates/m725-gui/src/app.rs` (+ `motion.rs` already done).

- [x] Add tests for `about_layout` (656 -> 408/232, 820 -> 525.2/278.8, sums to
      width - 16), `developer_monogram("mayzen") == "M"` (plus whitespace /
      punctuation / empty fallback), and `ABOUT_DEVELOPER_ROLE == "Developer of
      M725 Control"`; confirm RED.
- [x] Implement constants (`ABOUT_DEVELOPER_ROLE`), pure helpers
      (`about_layout`, `developer_monogram`, `about_app_card_height`,
      `paint_radial_glow`, paint helpers) and replace `page_about` with the
      two-card row: app identity card + developer spotlight card.
- [x] Details:
  - App card: gradient `CARD -> mix(CARD, SURFACE, 0.55)`, 12 radius, 24
    padding, 56 mark + radial glow, name 24, subtitle 14, version chip,
    description 14, hairline, independence note 12; hover border/mark glow via
    `motion::progress` 150 ms.
  - Developer card: same measured height, 16 radius, slightly deeper gradient,
    clipped radial silver halo using `motion::breathe(t, 6.0)` and pointer
    pull on hover; rotating 80° orbit arc (14°/s, fixed angle when reduced);
    88 px silver medallion with monogram; centered tick + `DEVELOPER`, `mayzen`
    24 px, role 14 px; hover border/halo via `motion::progress`; descriptive
    widget labels.
  - About still skips header actions, snapshot gate, error callout, colophon.
- [x] Run lib tests + `cargo check -p m725-gui --all-targets`; build debug; ledger
      checkpoint.

## Task 3: visual iteration, evidence, docs, release

- [x] Build debug GUI and capture with `M725_GUI_SCENARIO=about`:
  - `captures/live-receiver-verification/gui-about.png` (demo, default size)
  - `gui-about-disconnected.png` (`M725_GUI_DEMO=missing`)
  - `gui-about-narrow.png` (`M725_GUI_SIZE=960x640`)
  - light theme check (temp path or committed capture), inspect all images;
    tune glow alpha/size/layout until clean in both themes.
- [x] `cargo test --workspace`, `cargo check --workspace --all-targets`,
      `cargo build --workspace --release`.
- [x] Update `docs/phase6-gui.md` (About visual + ambient motion + reduced env),
      `captures/INDEX.md` rows, `PRODUCT.md` evidence/tests, tick this plan,
      append final ledger checkpoint.
- [x] Verify no Redragon/m725-gui/m725-cli/USBPcap processes; `.impeccable`
      absent.
