# rachi-shell

The desktop shell of RachiOS: a Quickshell configuration. **Placeholder** (M9 T36): no styling, the design
comes with the owner. No Rust crate here; the daemons are Rust, this directory is QML.

| File | Does |
|---|---|
| `shell.qml` | the entry: one empty layer-shell surface per output (background layer, transparent, empty input region); draws nothing |
| `Rachi/Shell/Ipc/IpcClient.qml` | the module `Rachi.Shell.Ipc`, a host adapter (in `HOST_ADAPTERS` of `rachi-dev qml-lint`): one Quickshell `Socket` to a `rachi-ipc` daemon |
| `shell.qml` also holds one `PluginHost` | see "The plugin host" |
| `Rachi/Shell/Plugins/PluginHost.qml` | the module `Rachi.Shell.Plugins`, a host adapter (in `HOST_ADAPTERS`): runs `rachi plugin loads`, watches `revision.json`, loads the QML it names |
| `Rachi/Shell/Theme/ThemeHost.qml` | the module `Rachi.Shell.Theme`, a host adapter (in `HOST_ADAPTERS`): runs `rachi theme show`, fills the `Theme` singleton of `Rachi.Ui`; see "The theme host" |
| `Rachi/Shell/Theme/ThemeFill.qml` | generated from the schema of `crates/rachi-theme`: `fill(flat)`, one assignment per property of `Theme`. Not edited by hand |
| `Rachi/Shell/I18n/I18nHost.qml` | the module `Rachi.Shell.I18n`, a host adapter (in `HOST_ADAPTERS`): runs `rachi i18n show`, fills the `I18n` singleton of `Rachi.Ui`; see "The i18n host" |
| `Rachi/Shell/Surfaces/SurfaceHost.qml`, `BarSurface.qml` | the module `Rachi.Shell.Surfaces`: the shell's side of `Rachi.Ui.Surfaces`. `SurfaceHost` registers itself as the host of window surfaces; `Surfaces.bar(output, edge, reserved, content)` then gives a `BarSurface`: a layer-shell surface (layer `top`, namespace `rachi-bar`) along the top or bottom edge of one output, `reserved` pixels thick with an exclusive zone of that size, `content` created inside it. `shell.qml` does not use it yet: the bar comes with its modules |
| `tests/bar-probe.qml` | a test entry, not the shell: one bar surface per output through `Surfaces.bar`; run by `scripts/tests/bar-surface-test.sh` in a headless sway |
| `i18n/<locale>/shell.ftl` | the translation catalogs of the shell (`en`, `ru`; spec 23.1). Two texts today: `shell-name`, and `badge-over-max`, which `Rachi.Ui.Badge` asks its host for |
| `tests/i18n-probe.qml` | the config of `tools/rachi/tests/shell_i18n.rs`: the i18n host and one line per catalog loaded or refused |
| `tests/theme-probe.qml` | the config of `tools/rachi/tests/shell_theme.rs`: the theme host and one line per theme loaded or refused |
| `tests/plugins-probe.qml` | the config of `tools/rachi/tests/shell_plugins.rs`: the plugin host and one line per generation |
| `tests/probe.qml` | the config the tests run: the adapter and `console.log` of what it reports; opens no window |

## The adapter

`IpcClient { path; topics }` speaks `rachi-ipc` (`crates/rachi-ipc`): waits for the server's `hello` (refuses a
`proto` other than 1), sends `sub` with `topics`, and reports the answer's state once (`stateReceived(state)`,
`ready` becomes true) and then every event (`eventReceived(topic, data)`). When the connection ends or cannot
be made, it retries after `minRetryMs` (250), doubling up to `maxRetryMs` (5000); a `hello` resets the delay,
and every new connection subscribes again, so a restarted daemon gives a fresh `stateReceived`.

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
hook, as root) are not daemons either, so the file is the one signal they all already produce. A file watch does not see
a file appear, so while a `revision.json` is absent (`pending`) the host asks again every `pollMs` (5000): the command is
cheap and makes no generation when nothing moved. Directories without a receipt never reach the host: the command does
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
start it again for that code. While the user's theme does not exist a file watch cannot see it appear, so the host
asks again every `pollMs` (30 s). `Theme.ui.effects` and `Theme.ui.motion` are what `rachi ui` says at the moment of
the load; the host also watches the user's `ui.toml` once it exists.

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
a text is shown as its id. While the user's `locale.toml` does not exist a file watch cannot see it appear, so the host
asks again every `pollMs` (30 s). `rachi locale set <lang> --session` writes the file and `rachi locale reset --session`
takes the language out of it: the first choice is therefore followed within `pollMs`, every later one at once, because the
file is then watched (it is replaced as a whole, and the watch survives that). `rachi doctor` names a catalog, a
`locale.toml` or a theme the shell could not use (`i18n.catalog_unreadable`, `i18n.language_file_unreadable`,
`theme.refused`). See [rachi-i18n](../../crates/rachi-i18n/README.md).

## Tests

`crates/rachi-ipc/tests/shell_adapter.rs` starts a real `rachi-ipc` server in a temporary directory and Quickshell
offscreen (`QT_QPA_PLATFORM=offscreen`, `QML_IMPORT_PATH=apps/rachi-shell`) with `tests/probe.qml`:
`adapter_gets_state_then_events`, `adapter_reconnects_after_daemon_restart`. They run in the `qml` job of CI. The plugin host is tested in `tools/rachi/tests/shell_plugins.rs` (Quickshell offscreen over a sandbox, the real `rachi plugin loads`) and `plugin_loads.rs` (the command alone).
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
The bar surface is checked on a real layer-shell by `scripts/tests/bar-surface-test.sh` (part of `scripts/tests/run.sh`): it starts a
headless sway with its own `HOME` and `XDG_RUNTIME_DIR` in a temporary directory, two outputs, and holds the workspace
area of each against the reserved zone, at the top and at the bottom, and after the bar goes. Where sway or quickshell is
missing it prints a skip. sway is not the compositor of the system: the same on niri is for the VM, with the bar itself.
`shell.qml` itself needs a compositor (layer-shell), so it is only loaded in the VM: `boots_to_session` (`crates/rachi-vmtest/tests/shell.rs`), and `shell_smoke` and `two_outputs_are_listed_by_wm_outputs` (`tests/surfaces.rs`): one surface on every output, also on one plugged in later, back after the shell is killed, and the session kept when the shell or a plugin service dies.

## Packaging

The package `rachi-mod-shell-rachi` (`distributions/arch/packaging/rachi-mod-shell-rachi`) installs `shell.qml` and
everything under `Rachi/` to `/usr/share/rachi/shell/`, at the same relative paths: a new file there is shipped
without a list to edit, so only QML and `qmldir` files belong under `Rachi/` (`scripts/tests/packaging-test.sh`
checks). The same package carries what the shell imports and reads: `Rachi.Ui` (`qml/Rachi/Ui`, to
`/usr/share/rachi/shell/Rachi/Ui/`) and the base theme (`/usr/share/rachi/theme/`, built by `rachi theme build`
while the package is made), and the catalogs of `i18n/` (to `/usr/share/rachi/i18n/`, after `rachi i18n check`). `tests/` and this README are not shipped. Run as `quickshell -p /usr/share/rachi/shell` by the
package's unit `rachi-shell.service`, which nothing enables yet (and the module `shell.rachi` is not enabled).
