# D-006. Bar shape and contents

## Status
Accepted. The look of `islands` (background, radius, border, shadow) is replaced by [D-007](D-007-live-island.md).

## Date
2026-12-16

## Question
Which shape the bar has out of the box, what is on it, and how it behaves when there is nothing to say.

## Options

**Shape.** `fixed`: a band against the edge. `floating`: one rounded band with a margin. `islands`: separate rounded groups with the wallpaper between them.

**Contents.** The base modules only, or the base modules and the limits of AI agents. Two decorations: a strip that draws the sound under the bar, and corner brackets at the ends of the bar.

They were compared on a live mockup at true size, over windows, at rest and active, with and without effects, in both themes.

## Decision
- The default shape is **`islands`**. `fixed` and `floating` are in the first release too, and the user picks one.
- **A module with nothing to show is hidden.** At rest the bar shows workspaces, the limits of AI agents, the clock with the date, the keyboard layout, network, volume and battery. Notifications, media and the microphone in use appear when there is something to show.
- The limits of AI agents are on the bar when an agent account is set up; without one the module has nothing to show.
- The sound strip is not in the first release. The corner brackets are dropped: they carry no information.

Order, from the start edge: workspaces; notifications; agent limits. Centre: clock and date. End: media; then microphone, layout, network, volume, battery.

Geometry, on the 4 px grid:

| Value | Size |
|---|---|
| height | 32 px (D-005) |
| margin of `floating` and `islands` from the screen edges | 8 px, equal to the gap between windows |
| gap between islands | 8 px |
| inner padding of an island or of the band | 12 px; 4 px around the workspaces, which have their own squares |
| gap between modules in one island | 12 px |
| least gap between zones | 16 px |
| radius of an island and of the floating band | 12 px |
| border of an island and of the floating band | 1 px, `border.subtle` |

`islands` and `floating` have shadow level 2 at full effects. At `reduced` and `none` the geometry is the same and the background is opaque, without a shadow.

## Rationale
Islands are the owner's reference, and they separate groups without dividers, which follows D-001: spacing and tone instead of borders. The cost is 8 px of height against `fixed`, which stays one setting away.

Quiet modules are the second principle of D-001. A red microphone means something only if it is absent the rest of the time.

The sound strip redraws all the time music plays and takes height from windows; it can be added later without changing anything decided here. The brackets carry no information.

## Consequences
- The mockup had 10 px of padding and module gap in some places; the grid has no such step, so the decision rounds it to 12.
- When there is not enough width, modules hide by priority. Workspaces, the clock and the microphone in use are the last to go.
- Weather and a timer are on the reference but not here: weather needs the network, and the timer comes with a later wave of utilities.

## Open questions
1. Whether the system has a mark of its own at the start of the bar (D-003, open question 3).
