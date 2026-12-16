# D-007. The live island

## Status
Accepted. It replaces the look of `islands` in D-006 (background, radius, border). The order of the modules, quiet modules, hiding by priority and the other two shapes stay as D-006 says.

## Date
2026-12-16

## Question
How the islands of the bar look and behave when they show events and open.

## Options
- **Small islands:** workspaces, agent limits, the clock, notifications and the state of the system stand apart, and each opens in its place.
- **One central island:** all of it in one capsule, with nothing at the sides.

Both were compared on a live mockup with the same pages inside.

## Decision
- **Small islands are the default. One central island is a setting.** The pages inside are the same.
- An island is a **black capsule in both themes**, its ends fully round at rest. Open, its corners are 28 px, and the lower part lets the wallpaper through at full effects.
- **At rest** the centre shows the clock and the date. Music adds the cover and moving bars, a timer adds the time left.
- **Events** are shown by the central island in place for about three seconds: volume, brightness, a notification, headphones, an agent that has finished. There is no separate OSD or notification popup with islands; `fixed` and `floating` have no island and keep them.
- **Opening:** by click; on hover as an option, off by default. An open island lies over the windows and moves nothing. Escape, a click outside or the button closes it. A press on a control inside an open island changes that control only: the island stays open, its content is not rebuilt and no opening motion runs again; another section swaps the content and the size in place.
- **Two activities at once:** hovering the closed island offers one of them or both.
- **Every section has one home island.** End group: controls, volume, system. Agent limits: agents. Notifications: notifications. Centre: music, timer, and later the sections that have no island of their own. While the home island is not on the bar (it is quiet, or there is no room), the centre offers its sections, so a section is in one place at any moment and none is out of reach. A request to open a section opens it in its home.
- **Round buttons** belong to the open island and lead only to the sections of that island. Centre: timer at the start side, music below. End group: controls, volume, system in a column at its start side. An island with one section has none.
- **The grid** of sections, with its round button, exists only when the centre has a section without a round button; the first release has none. The single central island keeps all round buttons and the full grid.
- **Sections of the first release:** controls, volume, music, notifications, timer, system, agents.

| Value | Size |
|---|---|
| closed height | 32 px |
| open width, centre | 560 px, less when the screen is narrower |
| open width, the other islands | 400 px |
| open corner | 28 px |
| round button | 44 px, 12 px from the island, 54 px from centre to centre |
| section tile | 5 in a row, 82 px high, 8 px apart, corner 16 px |
| opening and closing | about 420 ms with a slight overshoot; the content comes out of a blur; none of it with reduced motion |

## Rationale
The owner asked for the construction and the behaviour of the island of Vorssaint. Small islands keep the state of the system in sight and a section one click away.

Vorssaint is GPL-3.0 and this repository is MIT or Apache-2.0, so nothing of its code, texts or pictures is used or translated. Its author also reserves its name, icon and look, so the icons here are Lucide, the texts are ours and its companion figure is not taken.

## Consequences
- The text on an island needs roles of its own: the island is black in the light theme too, and the roles of that theme are dark.
- 560, 400, 82, 54 and 44 px are sizes of one component, not steps of the spacing scale.
- The nine other sections come in later releases.

## Open questions
None.
