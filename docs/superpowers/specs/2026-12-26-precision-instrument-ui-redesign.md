# Precision Instrument UI redesign design (approved and implemented 2026-12-26)

Status: **implemented and verified 2026-12-26. User-approved Precision Instrument
direction, briefly revised to "make it dark and bold", then given a final
user-directed premium polish pass: pinned dark graphite (`#101113` ground,
`#181A1D` panels, `#202327` cards, `#34383D` borders), `#E5E7EB` ink,
`#BFC4CC` accent / `#D4D8DE` highlight, restrained brushed-silver action
gradients, cool satin Light, 24/14/12px type in two weights, 16px/1.6px icons,
4/8/12/16/24/32 spacing, radius 8/10/12/16 and barely-visible grain. The
sections below describe the earlier bold/ember pass; the "Final polish pass"
section at the end is the authoritative current state.**

Scope: `crates/m725-gui` visual system and layout only. `m725-protocol`,
`m725-cli`, `m725-device` and `crates/m725-gui/src/model.rs` behaviour stay
unchanged. No new crates, no `Cargo.toml` changes, no hardware writes in
automated verification, original Redragon app stays closed.

## Intent and why

The GUI is functionally complete, but it read as a soft, generic grey settings
panel: every surface was a rounded shadowed card, slate blue carried no
hardware identity, the two page actions stacked awkwardly, the orange demo
badge competed with the reset button, and values, labels and descriptions sat
at nearly the same weight. The goal is a dramatic visual and hierarchy upgrade
that makes the app feel like a precise desktop instrument for the M725-LIT
while keeping every page, control, label, flow and accessibility guarantee
intact.

After the first Precision Instrument pass, the user asked to **make it dark
and bold**. Dark became the app's default appearance, the palette moved to
near-black graphite with a hot ember accent, page and modal titles switched to
Segoe UI Bold, and active edges, rails and state marks grew chunkier.

## Goals

- Give the app a distinct, coherent identity, dark-first in both appearance
  modes.
- Make values (DPI, Hz, hex, counts, sizes) scan instantly.
- Reduce visual noise: no grain, flat crisp borders, restrained shadows, calmer
  badges and callouts.
- Make every page header, sidebar rail, stage card and action bar feel
  composed and confident.
- Keep all existing controls, copy meaning, AccessKit names, focus rings and
  contrast guarantees.

## Non-goals / anti-goals

- No workflow or navigation rewrite; no page removed or merged.
- No new dependencies, bundled fonts or webview.
- No neon esports/violet theme; no removal of Light or System appearance; no
  low-contrast grey-on-grey.
- No loss of keyboard access, visible focus, reduced motion or confirmation
  dialogs.

## Constraints

- Rust + `eframe`/`egui` 0.38.1, system fonts only (Segoe UI family and
  Cascadia Mono / Consolas / DejaVu Sans Mono on fallback).
- Minimum window 960x640; default 1120x780.
- WCAG AA text contrast (4.5:1 body/quiet text, 7:1 primary on surfaces where
  already tested) and 3:1 non-text/focus contrast in both themes.
- `.impeccable` stays absent. No new crates.

## Approaches considered

1. **Precision Instrument (chosen).** In-place visual and hierarchy redesign:
   warm porcelain light + true graphite dark, one ember accent, true monospace
   data, sharper surfaces, refined page headers/sidebar/cards. Keeps the
   established flows and accessibility structure; highest polish-to-risk ratio.
2. **Dark Studio, bolder.** Near-black studio identity first, light mode
   adapted afterwards. More dramatic; its dark-first, bolder character was
   folded into Precision Instrument in the final pass at the user's request
   ("make it dark and bold"), without changing flows or dropping Light/System.
3. **Workbench rewrite.** Top toolbar + device rail + restructured pages.
   Highest ceiling but changes established navigation and accessibility
   structure, and carries the most regression risk.

The ui-ux-pro-max generic gaming palette (neon purple, display gaming faces) was
rejected: violet violates the project's taste guard and the dark utility
findings point to minimal Swiss structure, not neon. taste-skill's web gate and
Node scripts do not apply to a native egui binary; its transferable rules are
used: one system, equal edges, restrained copy, no violet, real UI, intentional
hierarchy.

## Visual system

### Palette

Near-black graphite dark is the default; warm porcelain light and System stay
available from the sidebar switch. One hot ember signal accent carries primary
actions, active navigation, selection and data emphasis. Exact token values:

**Dark (default)**: `bg_top #111317`, `bg_bottom #08090B`, `bg #0B0C0F`,
`panel #14171C`, `sidebar #0E1014`, `card #1C2027`, `surface #16191E`,
`surface_hover #272C36`, `surface_active #0B0C10`,
`surface_selected #3A1F12`, `code_bg #090A0D`, `track_bg #0F1115`,
`border #2D333E`, `border_strong #7C8696`, `text #FAF7F1`,
`text_secondary #C4C1B9`, `text_muted #9E9C95`, `text_disabled #767A83`,
`accent #FF6A2E`, `accent_hover #FF8452`, `accent_ink #FF8A55`,
`accent_fill #FF6A2E`, `accent_fill_hover #FF824D`,
`accent_fill_active #E5541C`, `on_accent #140A06`,
`accent_soft #35190E`, `accent_border #8A4726`, `success #8BE0AE`,
`success_soft #10261B`, `warning #FFC15C`, `warning_soft #33260F`,
`error #FF9B8A`, `error_soft #3D1B18`, `steel #8FD0F0`,
`steel_soft #0F2833`. The 1px top edge highlight is white at 9% opacity.

**Light**: `bg_top #F3F0E9`, `bg_bottom #E8E4DC`, `bg #EEEAE2`, `panel #F8F5EF`,
`sidebar #F3F0E9`, `card #FDFBF7`, `surface #F2EEE6`,
`surface_hover #EAE4D9`, `surface_active #DFD8CA`,
`surface_selected #FBECE0`, `code_bg #EFEAE1`, `track_bg #D8D1C4`,
`border #DAD3C6`, `border_strong #7E7669`, `text #1A1917`,
`text_secondary #555049`, `text_muted #625C53`, `text_disabled #7E766A`,
`accent #C24D19`, `accent_hover #B04112`, `accent_ink #A13A10`,
`accent_fill #B54110`, `accent_fill_hover #9F360B`,
`accent_fill_active #8A2D08`, `on_accent #FFFFFF`,
`accent_soft #F9E6D8`, `accent_border #DFA789`, `success #2F6B49`,
`success_soft #E1EFE5`, `warning #83530D`, `warning_soft #F6E8CE`,
`error #A63424`, `error_soft #F7E1DC`, `steel #2C5F7A`, `steel_soft #E2ECF2`.

The pairs were checked: light primary text 13.9–17:1, secondary 7.7:1+,
muted 5.2:1+, accent ink 5.5:1+, button labels 5.6:1+; dark primary text
13.1–18.6:1, secondary 7.8:1+, muted 5.1:1+, accent ink 6.0:1+, button labels
5.5:1+; borders and focus rings clear 3:1 in both themes.

Depth is carried by surface lightness and crisp 1px borders; shadows stay
modest, with dark cards and primary buttons using heavier offsets/alphas than
light ones while blur stays at or below the light values. The grain overlay is
disabled (`grain_tint` alpha 0) for a clean instrument surface.

### Typography

- **Display (bold)**: static Segoe UI Bold (`segoeuib.ttf`, `seguibl.ttf`, then
  Segoe UI Semibold, then regular; Linux Bold fallbacks). Page titles 32px,
  modal titles 26px, disconnected-state title 30px, sidebar wordmark 21px,
  card headings 18–19px, heading text style 28px.
- **Strong (semibold)**: static Segoe UI Semibold (`seguisb.ttf`). Button
  captions 14px with 38px button height, nav items 13.5px, callout titles 14px,
  pending-change summary 14.5px, labels throughout.
- **Body**: static Segoe UI regular (`segoeui.ttf`), 13–14px running copy,
  11.5px captions and helper text (no body text below 11px). Page subtitles
  14px.
- **Mono**: true monospace (`CascadiaMono.ttf`, `consola.ttf`,
  `DejaVuSansMono.ttf`, `LiberationMono-Regular.ttf` fallbacks), used for:
  DPI readouts and DPI field values, hex codes, section eyebrows, backup/profile
  indices and counts, file paths, modal file names, version/status microcopy.
  Fallback stays the regular sans if no mono font is readable. Stage-card
  values are 26px mono and drop to 22px for six-character readouts (`10,000`)
  so the unit still fits the narrowest card at 960x640.
- Section headers use uppercase mono 11px text with a 4x13px ember tick and
  muted 11.5px captions; the right caption sits inside a padded right boundary
  so it never touches the content edge.

### Shape, weight and motion

- Radii tighten: `RADIUS_SM 6`, `RADIUS_MD 8`, `RADIUS_LG 10`,
  `RADIUS_CARD 10`, `RADIUS_BUTTON 8`, `RADIUS_CHIP 6`.
- Bold markers: selected/focused stage cards and select rows use 2px borders;
  the sidebar active item carries a 3px ember rail; selected rows carry a 4px
  ember left rule; stage cards, stage rows and callouts carry 4px rails/rules;
  modal revision panels carry a 4px rule and 3px top tick; radio rings are 2px
  with a 4.6px ember dot; stage LED/active dots are 4.5px.
- Spacing keeps the 4/8/12/16/24/32 scale; the centered content column max is
  820px with equal left/right edges; motion timings stay 150–200ms ease-out.

## Layout and component treatment

### Shell and sidebar

- Sidebar 240px wide, `sidebar` fill with a remainder hairline; brand block
  keeps the mouse mark (with an ember accent ring) and wordmark (21px bold).
- Demo indicator moves out of the footer into a slim mono `DEMO · NO HARDWARE`
  warning stamp under the brand, so the footer is calm and the reset button
  sits directly above the theme switch as requested previously. The full
  sentence remains in a tooltip; existing capture scenarios still show demo
  mode.
- Navigation items: 40px tall, 3px ember indicator bar on the active item,
  accent-soft fill, mono count badges. Hover is a quiet surface shift.
- Profile selector: mono uppercase `PROFILE` label, compact combo, square plus
  icon button.
- Footer order (bottom-up): status row (mono, success/error dot, version right)
  → segmented `Light | Dark | System` theme switch with an accent-soft active
  segment → `Restore app defaults` quiet secondary/ghost button directly above.
  Default appearance is `Dark`; the switch still persists the choice.
- Action bar: 60px panel with top hairline; left mono/strong pending status with
  ember dot or "No pending changes" in muted; right `Discard` secondary and
  `Apply` primary in ember. No review dialog or behaviour change.

### Page header (all pages)

- Row 1: page title (32px bold) on the left; `Restore defaults` (ghost) and
  `Read from mouse` (secondary) inline on the right in that visual order.
  With actions on the title row, both fit at 960x640 with room beside the
  longest title; subtitles sit on their own full-width row below and never
  collide.
- Row 2: subtitle 14px secondary. Hover copy for reset stays unchanged.
- 20px gap before page content.

### DPI presets

- Active stage cards (`stage_station`): 104px tall, 4px LED-colour rail on the
  left using each preset's actual RGB (muted when disabled), mono `DPI 1`
  11px eyebrow, 26px mono value + 10.5px `DPI`, muted mono 10.5px
  `Default N` footer, and a 2px ember active border with ember active dot.
  Six-character readouts (`10,000`) use 22px so the unit stays inside the card
  at 960x640. Disabled stages sink in lightness without losing contrast.
- Stage rows: card surface with 1px border and modest shadow; header row
  keeps toggle, `DpiN`, `Modified` chip, `Default N DPI`, `was` hint and right
  DPI stepper. DPI field is a recessed 16px mono well; minus/plus are quiet
  icon buttons with ember hover. Slider uses a slim track, ember fill and crisp
  thumb; LED row has a bordered 24px swatch and mono hex.
- Preserve every existing label, focus target and `DpiN` RadioButton role.

### Performance

- Polling/debounce rows: 72px selectable rows with a 2px radio ring, 17px mono
  numeric title, 13px muted description, right-side mono 10px
  `ON MOUSE`/`PENDING` stamp and previous-setting note. Selected row uses
  `surface_selected` with a 4px ember left rule, 2px border and ember radio
  dot.
- Sleep timers keep grouped cards with compact mono rows and matching ComboBox
  styling. Captions stay inside the right edge.

### Buttons

- Warning callout becomes a flat tinted panel with a 4px amber left rule,
  17px icon, 14px strong title and 13px body.
- Assignment rows: 76px cards with mono index column and rail, strong action
  name, mono hex line, right select control; modified state uses a restrained
  amber chip. All group menus and inline editors keep their labels and
  behaviour.

### Backups

- Backups "manual" callout uses the calm steel tint with a 4px left rule.
- Folder label mono uppercase, path field mono in a recessed well, `Save backup
  now` secondary; `PROFILES` / `SAVED BACKUPS` section headers in mono; rows use
  mono index, stamp chips, strong name/summary and compact Load/Restore/Delete
  buttons.

### Modals, toasts, callouts

- Modals: `card` fill, 10px radius, accent-mixed crisp border and deep overlay;
  eyebrow in mono 10.5px accent, title 26px bold, file name in a mono well,
  revision rule 4px with a 56x3px top tick, actions right-aligned.
- Toasts: `card` fill overlay with 10px radius, 4px accent/status left rule and
  compact mono eyebrow; 56x3px top tick; no behavior or timing change.
- Callouts: flat soft tint, 4px left status rule, 1px matching border, 17px
  icon, 14px strong title, 13px body.

## Verification

Recorded at completion:

- `tests/theme.rs` has 15 passing tests: pinned dark bold graphite tokens,
  pinned light porcelain tokens, full contrast matrix for both themes, radius
  values 6/8/10/10/8/6, zero grain in both themes, true-mono family, bold
  display vs semibold strong family, Dark default and round-trip persistence,
  live apply-mode switching, and the contrast math anchor.
- `cargo test --workspace`: **219 passed, 0 failed**, no warnings
  (`m725-gui` 84: lib unit 20, bin unit 1, model 22, backup_store 7,
  profile_store 8, worker 9, demo 2, theme 15; `m725-protocol` 73;
  `m725-device` 25; `m725-cli` 37). `cargo check --workspace --all-targets`
  and `cargo build -p m725-gui` are clean.
- Rebuilt `target/debug/m725-gui.exe`; regenerated all 34 light/dark demo
  captures and 13 composites, and inspected every page/state at 1120x780 and
  key states at 960x640 for clipping, overlap, contrast and hierarchy. The
  `presets-extended` capture now shows `10,000` DPI on Dpi1 and was checked at
  960x640 in both themes: the 5-digit value and `DPI` unit fit inside the card.
- No `m725-gui` process remains, no `.impeccable` directory exists, no hardware
  writes were performed by verification.
- `PRODUCT.md`, `docs/phase6-gui.md`, `captures/INDEX.md` and this spec/plan
  pair were updated to the final dark-first, bold state.

## Implementation record

- `crates/m725-gui/src/theme.rs`: palettes, fonts (bold/semibold/regular/mono),
  radii, grain and shadow tokens, Dark default and theme persistence.
- `crates/m725-gui/src/widgets.rs`: buttons, theme switch, chips/stamps,
  callouts (4px rule), section headers (4x13 tick, uppercase mono 11px), select
  rows (72px, 2px edges, 4px rule), step slider, card/row frames.
- `crates/m725-gui/src/app.rs`: dark-first shell, bolder page header (32px bold
  title, inline actions), sidebar (40px nav, 3px rail, demo stamp, Dark
  default), action bar, pages, `stage_station` (4px LED rail, 2px active edge,
  dynamic 26/22px value), modals, toasts, and `PresetsExtended` scenario using
  the 10,000 DPI maximum.
- `crates/m725-gui/tests/theme.rs`: updated pinned tokens, contrast, radii,
  grain, font-family and Dark-default tests.


## Final polish pass (dark graphite & brushed silver)

After the bold/ember pass the user supplied a fixed palette and a full
before/after polish brief; this section supersedes the palette, typography,
shape and verification values above.

- **Palette**: Dark `bg_top #131518`, `bg #101113`, `bg_bottom #0D0E10`,
  `panel`/sidebar `#181A1D`, `card #202327`, `surface #1B1D21`, hover
  `#282B30`, active `#141619`, selected `#22272D`, code/track `#141619`,
  `border #34383D`, `border_strong #7A818C`, white 8% highlight,
  `text #E5E7EB`, `text_secondary #92979F`, `text_muted #8C929B`,
  `text_disabled #6B727C`, `accent #BFC4CC`, `accent_hover`/`accent_ink
  #D4D8DE`, `accent_soft #242930`, `accent_border #7E8590`, `on_accent
  #141518`, `success #8FD0AC`/`#1A2A22`, `warning #DCB36C`/`#2D2618`,
  `error #E79A93`/`#331E1E`, `steel #91BED3`/`#1A2A32`, grain white alpha 8
  (~3%). Light `bg_top #F4F5F7`, `bg #EDEFF2`, `bg_bottom #E6E8EC`,
  `panel`/sidebar `#F2F3F6`, `card #FFFFFF`, `surface #ECEEF1`, hover
  `#E3E6EA`, active `#D8DCE2`, selected `#DDE2E8`, code `#E9EBEF`, track
  `#D2D6DC`, `border #CDD1D8`, `border_strong #6B727D`, white 92% highlight,
  `text #181A1D`, `text_secondary #4D535C`, `text_muted #555C66`,
  `text_disabled #737A86`, `accent #5C6470`, `accent_hover #4A525D`,
  `accent_ink #3F4650`, `accent_soft #DDE2E8`, `accent_border #9AA1AC`,
  `on_accent #141518`, grain black alpha 7 (~2%).
- **Metal ramp** (both themes): `#D4D8DE → #BFC4CC`, ink `#141518`, hover
  `#DEE1E6 → #CDD2D9`, active `#C6CBD2 → #A9AFB8`, borders `#7A818D` /
  `#B3B9C2` / `#6B727E`.
- **Tokens**: `CONTROL_HEIGHT 40`, `MENU_ROW_HEIGHT 32`, `CARD_PADDING 16`,
  type 24/14/12, radii 8/10/12/16 (card 12, button 10, chip 8), sidebar 256,
  content column 820 with 24px gutters, icons 16px at 1.6px stroke, spacing
  4/8/12/16/24/32 only.
- **Typography**: two weights only (Segoe UI Semibold for display/strong,
  regular for body) plus true mono; the separate bold face was removed.
- **Components**: primary/secondary/ghost/icon buttons, theme switch active
  segment, toggle on-state, slider thumb, active sidebar item and the backups
  profile pill use the brushed-silver ramp; controls share 40px height and
  consistent radii; stage cards use one 24px mono readout (unit named in the
  eyebrow) with the factory default beneath; active edges were replaced by
  1px borders and low-alpha focus rings; cards/entries/modals/toasts share
  16/24px padding; empty states are 48px icon tiles at card radius; popups use
  the recessed `MENU_ROW_HEIGHT` row style; the backups folder field and Save
  button share a bottom edge and 40px height; validation text/inline errors
  keep the 12/14px scale.
- **Verification**: `tests/theme.rs` expanded to 17 tests (pinned palettes,
  metal ramp contrast, 3-size type scale, control height, radii, low-alpha
  grain, semibold display/strong and regular body, shadow bounds).
  `cargo test --workspace`: **222 passed, 0 failed** (`m725-gui` 87:
  lib unit 20, bin unit 2, model 22, backup_store 7, profile_store 8, worker
  9, demo 2, theme 17; `m725-protocol` 73; `m725-device` 25; `m725-cli` 37);
  `cargo check --workspace --all-targets` and `cargo build -p m725-gui` are
  clean. 30 baseline PNGs were captured before edits, every screen was
  reviewed for flaws, and after fixes the full 30-image matrix (15 scenarios
  x dark/light at 960x640, 100% scaling) was recaptured and inspected; 10
  before/after pairs and 14 refreshed light/dark composites live under
  `captures/silver/polish/` and `captures/silver/`. A follow-up at the user's
  request removed the blue `Backups are manual` info callout, the warm stale
  button-map warning callout, the coloured LED rails on the DPI stage cards
  (dots remain as the LED colour cue) and the blue/amber rails on profile and
  manual-backup entries; `CalloutKind::Info`/`Warning` now use the neutral
  silver treatment, and the matrix was recaptured again. No behavior, copy
  meaning or workflow changed; `model.rs`, protocol, CLI and device crates are
  untouched; no new crates; no hardware writes; no `.impeccable` directory;
  no `m725-gui` process left running.
