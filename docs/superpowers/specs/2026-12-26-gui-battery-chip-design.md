# GUI battery chip on Overview — design

**Date:** 2026-12-26
**Scope:** `crates/m725-gui` product code. No protocol, device, CLI, model or
storage semantics change; the GUI only starts using the existing read-only
`op1A` battery poll (`Link::read_battery_once`).

## Intent

The GUI never showed battery level or charging state, even though
`m725-cli battery` already reads both over wired and 2.4 GHz receiver links.
Add a compact read-only battery chip to the Overview hero header so the
landing page shows the same status as the original app and the CLI.

## What the user sees

In the Overview hero card top row, immediately left of the connected pill
(8 px gap), a chip of the same 24 px height and chip radius as the pill:

```
BUTTON MAP          [🔋 98%]  [● Connected · 2.4 GHz receiver]
```

- Content: a 16 px `Icon::Battery` glyph (1.6 px stroke, hand-drawn in the
  same 16-grid style as the other icons; outline with an inset fill bar
  proportional to the percentage, kept clear of the outline so a nearly full
  battery still reads as an outlined glyph) followed by the percentage in
  strong 12 px caption text.
- Charging states append a text suffix: `98% · charging` for `Charging`,
  `100% · fully charged` for `FullyCharged`; `NotCharging` shows just `98%`.
- Neutral styling only: existing `SURFACE()`/`BORDER()`/`TEXT()`/
  `TEXT_SECONDARY()` tokens, no new colours and no success/warning tint
  (battery level is not connection state).
- Non-clickable (`Sense::hover()`); no new control. The chip's hover tooltip
  (shown only while the pointer is over the painted chip) and the hero card's
  accessible label include `Battery 98%, charging` / `Battery 98%, not
  charging` / `Battery 100%, fully charged`.
- Narrow-window fallback: if the full chip (with a charging suffix) would
  overlap the `BUTTON MAP` eyebrow, the chip drops to the percent-only text
  (`98%`); when that compact fallback is charging, the battery glyph is
  replaced by a 16 px `Icon::Bolt` so the charging state stays visible without
  widening the chip. If even the compact chip does not fit, it is not drawn.
  The hero's accessible text always carries the full state; the tooltip
  carries it whenever the chip is drawn.
- When the settings read succeeds but the battery poll fails, the chip shows
  the battery icon and `—` in muted text; the hover/accessible text is
  `Battery level unavailable: <reason>`. The page still loads normally.
- When no snapshot is loaded (loading / error screen) the chip is not drawn.
- Updates whenever the GUI reads from the mouse (startup, `Read from mouse`,
  after a successful Apply). There is no timer or background polling.

## Approaches considered

1. **Hero chip (chosen):** fits the existing hero header row, no layout
   shift, visible immediately on the landing page, matches the connected
   pill's compact status language.
2. **Third stat card in the right column:** consistent with ACTIVE STAGE /
   POLLING and shows state in large type, but the Overview must grow ~80 px
   taller and shifts the bottom row and footer down.
3. **Sidebar status line:** `2.4 GHz receiver · 98%` visible on every page,
   but easy to miss and lengthens the sidebar footer.

## Data flow (calls made)

- `DeviceSession` gains `fn read_battery(&mut self) -> Result<BatteryReading,
  SessionError>`; `HidSession` delegates to
  `Link::read_battery_once(kind)` (receiver: `opAA` handshake then `op1A`;
  wired: `op1A` only — existing captured shapes). `DemoSession` returns a
  fixed demo reading (97%, not charging — the captured baseline value).
- `Command::Refresh`: the wake-retried `read_all` result is emitted first as
  `Event::Refreshed(..)`; only on success does one `read_battery` attempt run
  and emit a new `Event::Battery(Result<BatteryReading, String>)` after it
  (final-review amendment: emitting the poll first let a failing poll hold
  back the snapshot for up to the 3 × 5 s receiver timeout). A battery failure
  is reported via `Event::Battery(Err(..))` and never fails the refresh. If
  `read_all` fails, no battery event is emitted and the app clears its stored
  battery.
- `Command::Apply`: after the writes and final `read_all` attempt, the worker
  emits `Event::Applied(..)` when it produced a report, then makes one
  `read_battery` attempt and emits `Event::Battery(..)` (final-review
  amendment: the `Applied` toast/snapshot is never delayed by a failing
  poll). A failed battery poll only changes what the chip shows.
- `App` stores `battery: Option<BatteryUi>` (reading or unavailable reason);
  `Event::Battery` sets it, `Event::Refreshed(Err(..))` clears it. A `Link`
  event for a different connection clears the previous link's battery
  (`adopt_link`) so a failed command or a poll still in flight can never show
  the old link's percent under the new pill; `battery_pending` keeps the UI
  repainting until the trailing battery event lands.
- Pure display helpers (`battery_chip_text`, `battery_tooltip`) are unit
  tested for percent, charging, fully charged, unavailable and the demo
  reading, alongside worker tests for wired (no handshake), receiver (after
  wake) and battery-failure-does-not-block-refresh, and demo tests.

## Goals / non-goals

- **Goals:** show battery percent + charging state on Overview; keep reads
  read-only and wire-confirmed; never let a battery poll failure hide the
  settings; demo mode shows the chip.
- **Non-goals / anti-goals:** no background battery timer, low-battery toast
  or warning colour, history graph, battery page, or writes; no invented
  opcodes; no change to CLI/device/protocol behaviour; no new crates.

## Constraints preserved

- Product changes in `crates/m725-gui` only (existing `m725-protocol`
  `BatteryReading`/`PowerState` reused).
- Spacing 4/8/12/16/24/32; type 24/14/12; 16 px icons at 1.6 px stroke;
  pinned graphite/silver palette; 40 px controls unchanged; no `.impeccable`.
- Only existing captured read polls (`opAA`, `op1A`); no writes, firmware or
  bootloader traffic.
- No Redragon/m725-gui/m725-cli/USBPcap processes left running.

## Verification

- `cargo test --workspace` and `cargo check --workspace --all-targets`.
- Demo screenshot via `M725_GUI_DEMO=1` capture hook shows the chip
  (`97%`, not charging) without overlapping the connected pill.
- Live read-only check over the receiver: GUI chip matches a fresh
  `m725-cli battery` reading; original Redragon app closed; GUI closed after.
- Update `docs/phase6-gui.md`, `captures/INDEX.md`, `PRODUCT.md` evidence and
  the ledger with the new chip evidence.
- Polish follow-up (2026-12-26): unit tests for the inset fill geometry, the
  chip-only tooltip hit test, and the compact charging bolt selection; demo
  captures refreshed; a temporary demo charging render (reverted, not
  committed) checked the bolt at 960x640 and `98% · charging` at default size.
