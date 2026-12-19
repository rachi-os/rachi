# rachi-shell

The desktop shell of RachiOS: a Quickshell configuration. Today it draws the bar (05.10, D-005, D-006) on
every output; the rest of the shell comes with the next tasks of M9. No Rust crate here; the daemons are Rust,
this directory is QML.

| File | Does |
|---|---|
| `shell.qml` | the entry: the hosts, the sources of the bar, one bar per output (see "The bar"), and one empty layer-shell surface per output (background layer, transparent, empty input region) |
| `Rachi/Shell/Bar/` | the module `Rachi.Shell.Bar`: the bar and its modules, plain QtQuick over `Rachi.Ui`; see "The bar" |
| `Rachi/Shell/Sources/` | the module `Rachi.Shell.Sources`: where the modules get their data; `BarSettings.qml` is a host adapter (in `HOST_ADAPTERS`): runs `rachi bar show`; `SystemSource.qml` is another: runs `rachi sys watch` while the section "system" is open; see "The sources" |
| `Rachi/Shell/Ipc/IpcClient.qml` | the module `Rachi.Shell.Ipc`, a host adapter (in `HOST_ADAPTERS` of `rachi-dev qml-lint`): one Quickshell `Socket` to a `rachi-ipc` daemon |
| `shell.qml` also holds one `PluginHost` | see "The plugin host" |
| `Rachi/Shell/Plugins/PluginHost.qml` | the module `Rachi.Shell.Plugins`, a host adapter (in `HOST_ADAPTERS`): runs `rachi plugin loads`, watches `revision.json`, loads the QML it names |
| `Rachi/Shell/Theme/ThemeHost.qml` | the module `Rachi.Shell.Theme`, a host adapter (in `HOST_ADAPTERS`): runs `rachi theme show`, fills the `Theme` singleton of `Rachi.Ui`; see "The theme host" |
| `Rachi/Shell/Theme/ThemeFill.qml` | generated from the schema of `crates/rachi-theme`: `fill(flat)`, one assignment per property of `Theme`. Not edited by hand |
| `Rachi/Shell/I18n/I18nHost.qml` | the module `Rachi.Shell.I18n`, a host adapter (in `HOST_ADAPTERS`): runs `rachi i18n show`, fills the `I18n` singleton of `Rachi.Ui`; see "The i18n host" |
| `Rachi/Shell/Surfaces/SurfaceHost.qml`, `BarSurface.qml` | the module `Rachi.Shell.Surfaces`: the shell's side of `Rachi.Ui.Surfaces`. `SurfaceHost` registers itself as the host of window surfaces; `Surfaces.bar(output, edge, reserved, content)` then gives a `BarSurface`: a layer-shell surface (layer `top`, namespace `rachi-bar`) along the top or bottom edge of one output, `reserved` pixels thick with an exclusive zone of that size, `content` created inside it. `shell.qml` asks it for the bar of every output. `Surfaces.island(output, edge, content)` gives an `IslandSurface` (D-007): a layer-shell surface over the whole output (layer `top`, namespace `rachi-island`), above the windows, with nothing reserved, keyboard on demand, and input only inside the `shapes` of its content; a press anywhere else reaches what is below |
| `tests/bar-shell-probe.qml` | a test entry, not the shell: the bar as `shell.qml` places it, over fixed data, one line per bar with what it shows; with `RACHI_PROBE_OPEN` its bars have the sections of the shell over the fixed data (which do what is asked of them and say it; the timer is the real one), and it says when an island opens and closes; run by `scripts/tests/bar-shell-test.sh` in a headless sway |
| `tests/sources-probe.qml` | the config of the source tests in `crates/rachi-ipc/tests/shell_adapter.rs`: the sources that listen to a daemon, one line per change |
| `tests/bluetooth-probe.qml` | the config of `tools/rachi/tests/shell_bluetooth.rs`: the Bluetooth source over the system bus the test gives, where a fake bluez stands; one line per change and per device that was connected |
| `tests/media-probe.qml` | the config of `tools/rachi/tests/shell_media.rs`: the media source over the session bus the test gives, where a fake MPRIS player stands; one line per change |
| `tests/bar-probe.qml` | a test entry, not the shell: one bar surface per output through `Surfaces.bar`; run by `scripts/tests/bar-surface-test.sh` in a headless sway |
| `i18n/<locale>/shell.ftl` | the translation catalogs of the shell (`en`, `ru`; spec 23.1). `shell-name`; `badge-over-max`, which `Rachi.Ui.Badge` asks its host for; and the `bar-*` texts: the accessible names of the bar and of its modules, the formats of the clock and the date, the percent and the agent limits; and the `island-*` texts: the close button of an open island, the names of its sections and of their controls |
| `tests/i18n-probe.qml` | the config of `tools/rachi/tests/shell_i18n.rs`: the i18n host and one line per catalog loaded or refused |
| `tests/theme-probe.qml` | the config of `tools/rachi/tests/shell_theme.rs`: the theme host and one line per theme loaded or refused |
| `tests/plugins-probe.qml` | the config of `tools/rachi/tests/shell_plugins.rs`: the plugin host and one line per generation |
| `tests/probe.qml` | the config the tests run: the adapter and `console.log` of what it reports; opens no window |

## The adapter

`IpcClient { path; topics }` speaks `rachi-ipc` (`crates/rachi-ipc`): waits for the server's `hello` (refuses a
`proto` other than 1), sends `sub` with `topics`, and reports the answer's state once (`stateReceived(state)`,
`ready` becomes true) and then every event (`eventReceived(topic, data)`). When the connection ends or cannot
be made, it tries again after `minRetryMs` (250), doubling up to `maxRetryMs` (2000): five tries in under four
seconds, which covers a daemon that is being restarted or has bound its socket and does not listen yet. A
`hello` resets the delay, and every new connection subscribes again, so a restarted daemon gives a fresh
`stateReceived`.

A daemon that is not there costs nothing: after those tries the client rests (`resting`) and no timer runs.
`agentctl` is optional and `rachi-notifyd` may not be enabled, so this is the usual state of some sources. While
it rests the client watches the path of its socket (`FileView` with `watchChanges`, made anew at each rest): a
watch of a path that does not exist is silent until the path appears, and hears nothing of the other sockets of
the directory, so the daemon binding its socket is what starts the tries again, within a second. While the
directory of the socket does not exist either, that directory is watched for, then the socket. The directory
above that must exist (the session's runtime directory always does); a socket two missing directories deep
would not be seen. No bounded backoff is kept as a fallback: a watch is possible for every socket `rachi bar
show` names. `attempts` counts the tries.
`send(topic, data)` asks the daemon something; its answer comes as `responseReceived(topic, data)`. Without a
`path` nothing is opened and nothing is retried; a `path` set or changed later is connected to at once.

## The bar (05.10, D-006)

`shell.qml` holds one `BarOnOutput` per screen of `Quickshell.screens`, so a bar appears with an output and goes
with it. `BarOnOutput` asks `Rachi.Ui.Surfaces.bar` for a surface on its output, at the edge and with the
thickness the look gives, once the host of surfaces exists, the theme is filled and the settings are answered;
a changed look is a new surface. Into it goes a `ShellBar`: a `Rachi.Ui.BarPanel` with the modules in the order
and the islands of D-006.

| Zone | Island | Modules |
|---|---|---|
| start | workspaces | `WorkspacesModule`: the workspaces of this output, numbered from 1 in the order the desktop gives; the one in use is marked; a click asks the desktop for it |
| start | notifications | `NotifyModule`: a bell (a moon under do not disturb) with the count of what came since the history was last opened, in the colour of danger while an urgent one is among them; a quiet module (D-006): there only while something is unread, do not disturb is on, the history is open or the stack of `island` is up. While it is away, the history is a round button of the centre |
| start | agent limits | `AgentsModule` twice: the account and the share used, then the time to the reset |
| centre | clock, and what goes on | `MediaModule` (the cover of what plays, or a note while the player gives no local picture), `ClockModule` twice (the time, then the date, in the language of the session), `TimerModule` (what the timer of the shell has left, while it runs and until it is stopped), `MediaModule` again as the bars, which move while music plays and step aside for the timer. Nothing plays and no timer runs: the time and the date only. A press opens `timer` when only the timer goes on, else `music` |
| end | state | `MicrophoneModule` (only while something records), `LayoutModule`, `NetworkModule`, `VolumeModule`, `BatteryModule` |

Rules every module follows (`BarEntry` is their base):

- A module shows only a source that is an object with `available === true` and values that make sense; anything
  else (no source, a source that failed, a number that is not one) and the module has no width. An island
  without a module with width is not drawn. So one failing source hides its own module and never the bar.
- One central island (D-007, the setting `bar.islands = "one"`; `rachi bar set islands one`, back with
  `rachi bar reset islands`). `BarSettings` reads it with the rest of the look, once at start, so it takes
  effect when the shell starts again; `ShellBar.islands` itself is followed at once. The shell says it in its
  log, once per bar (`bar: a single central island on <output>`). The bar is then one
  capsule in the middle with nothing at the sides and the same reserved zone: the workspaces, a line, the face
  of the centre, a line, the state of the system (microphone, layout, network, volume, battery), the same
  module objects as with small islands. A part with nothing to show has no line. The limits of the agent are
  not on the face: they are in their section. An event stands in the capsule alone. Open, the island is the
  only one (`LiveIsland.sole`) and offers every section: its own timer in a column at its start side, music
  under it, and the sections at home elsewhere in a second column at its end side (controls, sound of
  programs, agents, system). Under the open island the face is not drawn (`BarPanel.Group.veiled`): the two
  are about as wide, and its ends would show beside the round corners. Not as the mockup: no grid of sections
  (so "system" has a round button, which the mockup reaches through the grid), and the columns start under
  the bar as with small islands. Only the `islands` look can be one; the others ignore the setting (`rachi bar`
  warns).
- An island that opens (D-007: agent limits, centre, end) is a button with an accessible name
  (`bar-island-*-name`); a press or Return/Space on it is reported by `BarPanel.islandPressed`, and
  `BarOnOutput` opens the section it names in a `Rachi.Ui.LiveIsland` on an island surface of that output, in
  the island's place. One island is open per output; it closes by its close button (a section the shell opens itself,
  `hidden`, has none: its cards carry their own close), Escape, a second press
  on its island, a press on the bar beside it, a press on a window (its surface loses the keyboard), a
  change of the look, and with its output. Escape and the press on a window work once the island has the
  keyboard, which the compositor gives at the first press inside it, not when it opens. The sections come from an `IslandSections` registry
  (`register(id, name, icon, home, content)`; `home` is the island a section belongs to). `ShellSections` is
  the registry of `shell.qml`: `controls`, `volume` and `system`, at home in the end island, `agents`, at home in the agents island, and `music` and `timer`,
  at home in the centre, all over the sources of the bar. An island opens the section its press names, or the first one at home in it; while the home island
  of a section is not on the bar (it has nothing to show), the central island opens it instead. An open side
  island with several sections has their round buttons in a column beside it, and the centre has them at its
  start side for what it offers at that moment (the sections of the islands that are away, then its own); a section
  registered with `below` (music) has its button under the middle of the open centre instead. A press on one swaps the
  section in place. The shell writes to its log one line when its sections are registered, one per bar surface it asks
  for (`bar: on <output> at the <edge> edge, <n> thick`; where the compositor then puts it is not the shell's to
  say: another layer surface that keeps a zone at that edge moves it), one per press that reaches a bar, on an
  island or beside one (`island: a press on the bar of <output>`), and one per press on an island
  (`island: a press on island ...`: which island, and the section it has for it, or why the press is not taken).
- The sections of the centre (D-007). `MusicSection`: the cover, the title and the artist, the bars, the
  position and the length when the player gives a length, and shuffle, previous, play or pause, next, each
  only when the player can do it. The cover is shown only when the player names a file of this machine;
  nothing is fetched from a network. The position is read once a second, and only while the section is
  there and the player plays. There is no queue button: the source has no track list. `TimerSection`: the
  timer of the shell (`Countdown`, one for every output): a countdown of 1 to 30 minutes set on a ruler, a
  pomodoro of 25 minutes, or a stopwatch; start, stop. It lives in the shell process, so it goes on while the
  island is closed and is lost when the shell ends. When the time is up it stops at `0:00` and says so, in
  the section and on the resting face, until it is stopped, and the island shows it as an event (below): no sound, no notification. It ticks once a second and only while it runs.
  The bars are animated only while music plays, the motion of the theme is on and they are on screen.
- The events of the island (D-007, ADR-0067 p. 3): on islands the central one shows what happened in place of
  its resting face for a short time and gives the face back; the fixed and the floating bar show none.
  `IslandEvents` is the queue, one per bar: one event at a time in the order they came, the next one in place
  at once; an event of a kind that is shown or waits takes the place of the earlier one of that kind, so a
  level that goes on changing is one event. An open island of the output is not interrupted (`ShellBar.islandOpen`,
  said by `BarOnOutput`): nothing is shown, an event that only passes (a level) is dropped, the others wait
  until it is closed, and an island that opens takes the event on the face away. An event stays for twice
  `motion.delay.hold` and twice `motion.duration.island` (3.24 s; 3.2 s in the mockup), with reduced motion
  too: only its short fade is left out then. `EventModule` is its face: the icon, then a level 110 px long
  with its value in a column of one width, or a name and what happened to it. A press on the island during
  an event opens the section the event is about, when it has one. `ShellEvents` raises the events of the
  sources that exist today:

  | Event | Raised when | Face | A press opens |
  |---|---|---|---|
  | `timer` | the countdown of the shell ended | "Timer, time is up" | `timer` |
  | `volume` | the volume of the output in use changed or was muted, whoever did it (a key, a program, the level of the island on another output) | the level and its value; passes | the usual section |
  | `charging` | the charger was plugged in | "Battery, charging, N%" | the usual section |
  | `battery-low` | the battery fell to 20 % while not charging; once, when the level is crossed | "Battery, N% left", in the colour of danger | the usual section |
  | `device` | a Bluetooth device became connected (`joined` of `BluetoothSource`); not the ones connected when the shell started | its name and the charge it tells ("Buds 80%", the mockup), or "connected"; the icon of headphones, a keyboard, a mouse, or Bluetooth | the usual section |

  A source that appears raises nothing: its first reading is not a change. The shell writes one line to its
  log per event shown (`island: the event <kind> is shown`). Not raised yet, for want of a source: a change
  of brightness (the shell reads no brightness), an agent that finished (the agents source has the limits only). Notifications are not events
  have a face event of their own (below).
- Notifications (T63, D-008). `NotifySource` (a `NotifyList` over `rachi-notifyd`) takes the daemon's view
  (`notify.view`), whole after every change: the history (the active notifications and those that expired
  unanswered, newest first), its groups by program, the count, `unread` (since the history was last opened) and
  `urgent`, `toasts` (what pops now) and do not disturb; and its events (`notify.event`) say what came and what
  went. The daemon works all of it out: the shell does no work over the list. Low urgency never pops and only
  counts; normal pops unless do not disturb held it (the daemon's `toast`); critical always pops and stays until
  it is answered. Where a notification pops is `bar.notifications` (`rachi bar set notifications
  center|island|cards`), read at start:
  - `center` (the default): one without actions is an event of the central island, `notification-<id>`, its
    summary and the first line of its text for 4 s, one at a time and never dropped (one that expires at the
    daemon meanwhile keeps its turn); a press opens the history. One with actions, or a critical one, opens the
    centre into its card (`NotifyStage`, the hidden section `alert`): only the latest, 6 s paused under the
    pointer, a critical one until answered; an island the user opened is not taken over, the card waits for it
    to close. A button answers and closes the centre, the close button dismisses. The log gets one line once
    a card is shown and the island had the time to open (`island: notification <id> is a card at x,y, its action
    <key> at x,y`: a place on the card that answers nothing and the first action, on the island's surface, which
    covers its output, so a pointer outside the shell finds them) and one per answer (`island: notification
    <id> answered with <key>`, `island: notification <id> is closed`).
  - `island`: the notifications island opens into the stack (`NotifyToasts`, the hidden section `toasts`): the
    last three of the daemon's `toasts` and how many more, then back to the bell.
  - `cards`: black cards under the bar at the end side (`NotifyCardsLayer`, on a surface of its own that takes
    input on the cards only): the first three and how many wait. A bar without islands always uses the cards
    (`rachi bar show` says so).
  The stack is put away 5 s after the last one popped, unless a critical one is in it (the daemon's `pinned`);
  put away, it stays in the history, and one with actions waits there for its answer (the daemon does not
  expire it). A stack the user closed, or put away by opening the history, stays away until the next one pops.
  `NotificationsSection` (`notifications`, at home in the notifications island) is the history: do not disturb,
  the groups as cards (`NotifyCard`: a bell in a circle of the program's colour, the daemon's `tone`; the
  summary, the program and the time; the text; the actions, the first one stressed; a red tint when critical),
  the count and "clear all". An action asks `notify.invoke_action`, close asks `notify.dismiss` for an active one
  and `notify.forget` for a closed one, "clear all" asks `notify.clear` with the active ones, and opening it asks
  `notify.seen` while something is unread.
- The section of the agents island (D-007). `AgentsSection` (`agents`, at home in the agents island, opened by a
  press on it, in its place): the account in use by name with a card per limit window, two in a row (the
  session, the week, or a limit of a model under the name `agentctl` gives it; the share used, a level, and
  "resets in" counted from the clock source), and a row per other account with the share of its week. It reads
  `accounts` of the agents source, which is the status of `agentctl daemon` as it came, and has no control.
  Left out, because the status does not have it or the mockup does not show it: the running sessions of the
  mockup ("Claude works, 4 min": `agentctl.status` has no list of running sessions, only the queue of sessions
  to continue and what the daemon waits for, which are something else), an action to switch the account (the
  mockup has none here), the e-mail, the plan and the state of the login of an account. A share that is not a
  number, and a reset nobody knows or that has passed, are not shown.
- The sections of the end island (D-007). `ControlsSection`: the Wi-Fi switch with the name of the network in use, the Bluetooth
  switch, do not disturb, the general volume. `SoundSection` (`volume`): one level per program that plays sound. A control is
  there only while its source has the thing (a Wi-Fi device, an adapter, a notification daemon that answers, an output, a playing stream); with
  none, one line says so. A press asks the source and the control follows the source, so nothing else of the
  island changes. Do not disturb is switched by `rachi-notifyd`, whose unit (`rachi-notifyd.service` of the
  package `rachi`) the installer and the live image enable: while it does not answer, that switch is not there. Not there, because the shell has no source or no program for
  them yet: the night light (`rachi nightlight` is not written), a screenshot (`rachi-capture` is not
  written), the settings (`rachi-hub` is not written), the brightness (nothing reads or sets a backlight).
- The section "system" of the end island (D-007, spec 05.12), its third round button. `SystemSection`: four
  cards, two in a row, each a label and a value: the load of the processors in percent, the memory in use of
  the total, the temperature, and the rate of the network (received and sent together) in the unit of its
  size; the numbers are written as the language writes them. A reading that is not known is a dash, and so is
  every one before the first line came, so the island keeps its size. The readings are lines of
  [`rachi sys watch --json`](../../tools/rachi/README.md), which `SystemSource` runs only while a section
  "system" is there (it counts itself in `watchers`); with the last one gone the command is stopped and the
  readings are forgotten. No daemon counts them and at rest the shell runs nothing and keeps no timer for
  them. `SystemReadings` (in `Rachi.Shell.Bar`) is the part without the process: it takes a line and holds
  the readings. The section shows and has no control. Left out: a card opens nothing (the mockup gives the
  cards no action), nothing of it is on the bar itself (that would need the command running at rest), and the
  memory is the kernel's total, which is a little less than what is installed.
  The workspaces keep their own presses.
- Colours are roles of `BarInks`, which `ShellBar` holds once and hands to every module; no module names a
  colour of the theme.
- Every module has an accessible name from the catalogs (`bar-*-name`).
- When the width is short, `BarPanel` hides modules by `barPriority`; workspaces, the clock and the microphone
  in use go last.
- Only the workspaces take a click.

The settings are `bar.preset`, `bar.position`, `bar.size`, `bar.background` and `bar.opacity` of `bar.toml`
(`rachi bar preset|position|set`) and the lanes of `rachi bar module`, read once at start through
`rachi bar show --json`. `islands`, size `m`, at the top is the default. A preset or a position this bar does
not draw (`minimal`, `left`, ...) falls back to `fixed` and to the top. Not followed yet: a change of the
settings while the shell runs (it shows after a restart of the shell, M9 T60).

What `rachi bar module` arranged is drawn (M9 T85). `rachi bar show` gives the lanes (`start`, `center`, `end`:
names of modules, which are the `objectName`s here) and, for a monitor with an override of its own, its lanes
under `monitors`; `BarSettings.lanesFor(output)` is the one a bar takes. A `BarPanel.Group` has `order`: the
modules of an island stand in the order of their lane, and a module its lane does not name is not on the bar
(it takes no place, and an island left without modules is not drawn). An island keeps its modules, as D-007
makes each island one thing to press: the command refuses to carry a module to another island or lane, and
refuses a module the bar does not have, so nothing it accepts is ignored here. The event of the centre and the
two lines of the one central island are not modules and are never in a lane. `shownNames` is what the panel
says it shows (`BarPanel.shown()`), in the order on the screen.

`bar.background` and `bar.opacity` are drawn by the strip and the floating bar (`BarPanel.surfaceOpacity`):
`clear` is the base surface at `opacity`, `opaque` the whole surface whatever the opacity; without effects
(`reduced`, `none`) every background is opaque (D-005). The islands are black capsules (D-007) and read
neither: `rachi bar` warns that the key is ignored there. `glass` is `clear` with a warning on every bar,
because blur under the bar is the compositor's rule and is not made yet.

The number of a workspace is its place on its output as the compositor counts it (`index` of the `wm`
contract, niri's `idx`), not a count of the bar's; `rachi-wmd` gives the workspaces in the order of the places.
A record without a place is not drawn.

## The sources

`BarSources` makes one source per kind of data and hands them to every bar; a source that cannot be made is
left out with one line in the log, and the others work. Each has `available` and its values.

| Source | Reads | How it learns of a change |
|---|---|---|
| `Clock` (in `Rachi.Shell.Bar`) | the wall clock | one timer, set to the next whole minute after every tick |
| `DesktopSource` | `rachi-wmd`, topic `wm.event` on `$XDG_RUNTIME_DIR/rachi/wm.sock` | pushed: the state at connection, then on every event but a focused window or a layout it asks `wm.workspaces` once; `focus(id)` sends `wm.focus` |
| `LayoutSource` | `rachi-inputd`, topic `input.layout` on the system socket | pushed |
| `AgentsSource` | `agentctl daemon`, topic `agentctl.status` on `$XDG_RUNTIME_DIR/rachi/agentctl.sock`: the weekly window of the account in use for the bar, and `accounts`, the accounts of the status as they came, for the section "agents" | pushed |
| `NotifySource` | `rachi-notifyd`, topics `notify.view` and `notify.event` on `$XDG_RUNTIME_DIR/rachi/notify.sock`: the notifications as the daemon works them out (`NotifyList`), do not disturb; `set(on)`, `dismiss(id)`, `invoke(id, key)`, `seen()`, `forget(id)`, `clear()` ask the daemon and nothing changes before its next view | pushed: the view at connection and after every change; the events `posted`, `closed` |
| `BatterySource` | Quickshell `UPower`, the display device when it is a battery | signals of UPower |
| `VolumeSource` | Quickshell `Pipewire`, the default output; `set(percent)` asks it for a volume, at most 100 | events of PipeWire |
| `MicrophoneSource` | Quickshell `Pipewire`: whether a stream records | events of PipeWire |
| `MediaSource` | Quickshell `Mpris`: the player that started playing last (what the bar shows while it plays; the section keeps it after a pause), its track, cover (a local file only), length, shuffle and what it can do; `toggle()`, `next()`, `previous()`, `setShuffle(on)` ask it | signals of MPRIS; the position, which MPRIS does not announce, is read once a second while a section watches and the player plays |
| `Countdown` (in `Rachi.Shell.Bar`) | nothing outside the shell: the timer, pomodoro and stopwatch of the section "timer" | one timer, once a second, only while it runs |
| `NetworkSource` | Quickshell `Networking` (NetworkManager): the connection, the Wi-Fi devices, whether Wi-Fi is on; `setWifi(on)` switches it | signals of NetworkManager |
| `BluetoothSource` | Quickshell `Bluetooth` (bluez), the default adapter; `set(on)` switches it. `connected` counts its connected devices and `joined(name, kind, charge)` says each one that becomes connected (a watcher per device, armed once the device's first reading has settled, so nothing is said at start). Read by the sections and by the events of the island | signals of bluez |
| `ProgramsSource` | Quickshell `Pipewire`: the playback streams, by program; `set(percent)` on a stream. Read by the sections only | events of PipeWire |
| `SystemSource` | the command `rachi sys watch --json` (a host adapter, `Process` of Quickshell): the load, the memory, the temperature and the network rate of the machine. Read by the section "system" only | a line a second from the command, which runs only while the section is open; nothing at rest |

Nothing is polled but the position of a playing track while its section is open, and the readings of the
machine, by their command, while the section "system" is open. A daemon that is not there is waited for by a
watch of its socket, not by asking for it (see "The adapter"), and the hosts of the theme, the language and
the plugins watch for a file that does not exist yet in the same way: at rest no timer of the shell runs for
any of them. The paths of the four sockets come from `rachi bar show` (`sources`), so no path is written in QML;
a socket it does not name (no session, no such daemon) leaves that source unavailable.

## The plugin host (05.3)

`PluginHost { command }` runs `command` (`rachi plugin loads --json`) at start and again when a `revision.json` it was told
of changes. That command is the logic and it is Rust: it reads the receipts and `revision.json` of both places, keeps
only enabled plugins the enabled shell can host (`rachi_plugin::host`), makes the generation `g<N>` under
`$XDG_RUNTIME_DIR/rachi/plugin-loads` when a revision moved, and prints the QML files by their path inside `g<N>` and
the `revision.json` files to watch. The host creates one `Loader` per file; a new generation means new URLs, so an
updated plugin is compiled again without a restart. A moment after the switch (`releaseDelayMs`, 500) it runs the command
with `--release <old N>` and the old directory goes.

How the host learns of a change: Quickshell `FileView` with `watchChanges` on the two `revision.json` files, not a
`rachi-ipc` topic. No daemon owns plugins (decision 5 of M9), and the writers of the revision (`rachi plugin`, the pacman
hook, as root) are not daemons either, so the file is the one signal they all already produce. While a `revision.json`
does not exist (`pending`) the command names in `watch` the first path on the way to it that is missing; a watch of such
a path is silent until it appears, the host then asks again and is told the next path, down to the file. Nothing is asked
from time to time. The watchers are made again only when the list moved, and the host then asks once more, because the
command looked before the new watchers stood; `asked` counts the runs. Directories without a receipt never reach the host: the command does
not list them. Slots (placing the loaded items in the bar) come with the bar; today a loaded file is just created.

## The theme host (05.2, 05.6)

`ThemeHost { command }` runs `command` (`rachi theme show --json`) at start and again when a file that answer names
changes (`FileView`, as the plugin host does). The command is the logic and it is Rust (`crates/rachi-theme`): it
reads the theme in force (the user's `Theme.json`, or the base of the package while no theme was applied), checks
the whole of it against the schema and prints it by property path. The host reads no file; it hands the answer to
`ThemeFill.fill`, which writes every property of `Theme` in one call. An answer equal to the one shown writes nothing.

A refused theme (a missing key, a value of the wrong type) writes nothing: the previous theme stays, `error` holds the
message and `refused(message)` is emitted. With no previous theme the shell has nothing to draw with: the host prints
the message, which names the key, and ends Quickshell with the exit code 78 (`refusedExitCode`); the unit does not
start it again for that code. While the user's theme does not exist the answer names, in place of it, the first
path on the way to it that is missing (the plugin host above says how that works), so the first theme applied is
followed at once and nothing is asked from time to time. `Theme.ui.effects` and `Theme.ui.motion` are what
`rachi ui` says at the moment of the load; the user's `ui.toml` is watched the same way, also before it exists.

`shell.qml` only holds the host: the placeholder draws nothing, so nothing reads `Theme` yet.

## The i18n host (05.2, 23.2)

`I18nHost { command }` runs `command` (`rachi i18n show --json`) at start and again when a file that answer names
changes: the user's `locale.toml` and the `.ftl` files of the languages of the chain. The command is the logic and it
is Rust (`crates/rachi-i18n`): it chooses the language, reads the catalogs, walks the fallback chain (locale, language,
`en`) and gives every text ready to show, with the plural tables of the languages. The host reads no file and knows no
rule of a language; it sets `I18n.plurals`, `I18n.catalog` and `I18n.language`, and whatever is bound to
`I18n.t(id, args)` is drawn again: a change of language needs no restart. An answer equal to the one shown writes nothing.

Nothing here stops the shell. A message that cannot be read comes from the next language of the chain and is listed in
`problems`; an answer that is not a catalog keeps the previous one (`refused(message)`, `error`); with no catalog at all
a text is shown as its id. While the user's `locale.toml` does not exist the answer names, in place of it, the first
path on the way to it that is missing, and the host watches that appear; nothing is asked from time to time.
`rachi locale set <lang> --session` writes the file and `rachi locale reset --session` takes the language out of it:
the first choice is followed at once, and so is every later one (the file is replaced as a whole, and the watch
survives that). `rachi doctor` names a catalog, a
`locale.toml` or a theme the shell could not use (`i18n.catalog_unreadable`, `i18n.language_file_unreadable`,
`theme.refused`). See [rachi-i18n](../../crates/rachi-i18n/README.md).

## Tests

`crates/rachi-ipc/tests/shell_adapter.rs` starts a real `rachi-ipc` server in a temporary directory and Quickshell
offscreen (`QT_QPA_PLATFORM=offscreen`, `QML_IMPORT_PATH=apps/rachi-shell`) with `tests/probe.qml`:
`adapter_gets_state_then_events`, `adapter_reconnects_after_daemon_restart`, and for a daemon that is not there
`adapter_rests_without_a_daemon_and_joins_one_that_appears` (after the first tries: no try and no wakeup of any
thread of Quickshell in 30 s, by the kernel's count of the process; a daemon that starts then is joined within a
second), `adapter_does_not_try_when_another_socket_appears_beside_its_own` and
`adapter_joins_a_daemon_that_comes_back_after_the_tries_ended`. They run in the `qml` job of CI. Each host has the
same proof (`shell_asks_for_no_…` in `shell_theme.rs`, `shell_i18n.rs`, `shell_plugins.rs`: no run of the command and
no wakeup in 32 s, the first theme, language or plugin followed within a second), and `scripts/tests/bar-shell-test.sh`
counts the calls of `rachi` by `shell.qml` itself over 32 s at rest. The plugin host is tested in `tools/rachi/tests/shell_plugins.rs` (Quickshell offscreen over a sandbox, the real `rachi plugin loads`) and `plugin_loads.rs` (the command alone).
The theme host is tested in `tools/rachi/tests/shell_theme.rs` (Quickshell offscreen over a sandbox, the real
`rachi theme show` and the base built from `design/tokens`): the singleton is filled, a theme applied later is
loaded, a theme that lost a key is refused and the previous one stays, and with no whole theme at start the shell
ends with 78 after naming the key.
The i18n host is tested in `tools/rachi/tests/shell_i18n.rs` the same way, on the catalogs of
`tools/rachi/tests/fixtures/i18n`: the texts of the language in force with plural forms, equal to what
`rachi_i18n::Catalog::format` says; Russian after `locale.toml` appears, without a restart; one broken Russian message
from English and the rest still Russian; a command that gives no catalog leaves the shell running with ids; and the real `rachi locale set --session` and
`rachi locale reset --session` are followed by the running shell, the watched file replaced twice.
`tests/FrameProbe.qml` is the item of `ui_frame_budget` (an input gets its frame within 50 ms at the effect level
`none`): a click changes its colour, and it reports the wall clock of the handler, of the swap of the frame with the
change and of the swap of the frame after it, with the time the event itself carries. `tests/frame-probe.qml` runs it
headless with clicks of Qt Test, `tests/frame-probe-layer.qml` on a layer of its own in a session;
`crates/rachi-vmtest/tests/frame.rs` reads the lines, has the budget and says what is and is not measured (see the
[README of rachi-vmtest](../../crates/rachi-vmtest/README.md)). The probe is a window of its own Quickshell, not an item
of `shell.qml`: the placeholder takes no input. The half of `ui_frame_budget` about the cold start of `rachi-hub`
(800 ms) is NOT RUN, there is no `rachi-hub`.
`tests/press-probe-layer.qml` is a strip on the layer of the bar that writes a line for everything the pointer does to
it; the VM scenario of the island (`crates/rachi-vmtest/tests/surfaces.rs`) starts it when a press on the bar opened
nothing, to see how far a press of the machine's pointer gets. Not run anywhere else.
The bar surface is checked on a real layer-shell by `scripts/tests/bar-surface-test.sh` (part of `scripts/tests/run.sh`): it starts a
headless sway with its own `HOME` and `XDG_RUNTIME_DIR` in a temporary directory, two outputs, and holds the workspace
area of each against the reserved zone, at the top and at the bottom, and after the bar goes. Where sway or quickshell is
missing it prints a skip. sway is not the compositor of the system: the same on niri is for the VM, with the bar itself.
The section "agents" is in `qml/tests/tst_shell_agents.qml` (cards, rows, the time left, nonsense) over a fake
source; `crates/rachi-ipc/tests/shell_adapter.rs` checks that the real source keeps every account and limit a
`rachi-ipc` server gives as `agentctl.status`; `bar-shell-test.sh` opens it by a press on the agents island, over the
dark and the light theme.

The section "system" is in `qml/tests/tst_shell_system.qml` (a line taken, nonsense, the cards in two languages,
the dashes, the count of watchers, the readings forgotten) over `SystemReadings`, without a process;
`tools/rachi/tests/sys.rs` proves the command over a tree of fixtures; `bar-shell-test.sh` runs the real
`SystemSource` with a stand-in `rachi` and counts its processes: none before the island opens, none while another
section shows, one while "system" shows, none after a swap, after the island closes and after the shell ends,
over the dark and the light theme and from the central island.

The events of the island are in `qml/tests/tst_shell_events.qml` (the queue, what each source raises, the face) and,
on the bar, in `tst_shell_bar.qml`; `bar-shell-test.sh` shows two that happen at the same moment one after the other
on every output, over the dark and the light theme (`RACHI_PROBE_EVENT`).

The bar is checked at three levels. `qml/tests/tst_shell_bar.qml` (every module over fake sources: data, absent and
failing sources, the clock at a minute, a date and a year boundary in both languages, the roles of the colours, the
priorities) and `qml/tests/tst_shell_bar_outputs.qml` (a bar per output over a fake host of surfaces), both run by
`scripts/qmltest.sh`. `crates/rachi-ipc/tests/shell_adapter.rs` runs the sources that listen to a daemon under Quickshell
against real `rachi-ipc` servers. `scripts/tests/bar-shell-test.sh` (part of `scripts/tests/run.sh`) puts the bar and then
`shell.qml` itself on two outputs of a headless sway, with nothing of the machine's session in reach; it also opens
and closes an island there, by timer and by a virtual pointer and keyboard: the end island with the real sections over
fixed data, and in `shell.qml` the central island, which holds the controls while no service gives the end island anything to show. The sources over
UPower, PipeWire, MPRIS and NetworkManager are loaded there with those services out of reach; against the services
themselves they are NOT RUN outside the VM.
`shell.qml` on the compositor of the system is loaded in the VM: `boots_to_session` (`crates/rachi-vmtest/tests/shell.rs`), and `shell_smoke` and `two_outputs_are_listed_by_wm_outputs` (`tests/surfaces.rs`): one surface on every output, also on one plugged in later, back after the shell is killed, and the session kept when the shell or a plugin service dies.

## Packaging

The package `rachi-mod-shell-rachi` (`distributions/arch/packaging/rachi-mod-shell-rachi`) installs `shell.qml` and
everything under `Rachi/` to `/usr/share/rachi/shell/`, at the same relative paths: a new file there is shipped
without a list to edit, so only QML and `qmldir` files belong under `Rachi/` (`scripts/tests/packaging-test.sh`
checks). The same package carries what the shell imports and reads: `Rachi.Ui` (`qml/Rachi/Ui`, to
`/usr/share/rachi/shell/Rachi/Ui/`) and the base theme (`/usr/share/rachi/theme/`, built by `rachi theme build`
while the package is made), and the catalogs of `i18n/` (to `/usr/share/rachi/i18n/`, after `rachi i18n check`). `tests/` and this README are not shipped. Run as `quickshell -p /usr/share/rachi/shell` by the
package's unit `rachi-shell.service`. The installer turns the shell on in the system it installs: its `services`
step runs `rachi module enable shell.rachi` there and enables the unit for every user (`systemctl --global enable`),
so the first session starts it ([install-plan](../../crates/install-plan/README.md), VM scenario `install_first_login`).
The live image and `rachi adopt` enable neither: the live session is the state without a shell until a user
turns it on.
