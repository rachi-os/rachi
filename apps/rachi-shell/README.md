# rachi-shell

The desktop shell of RachiOS: a Quickshell configuration. **Placeholder** (M9 T36): no styling, the design
comes with the owner. No Rust crate here; the daemons are Rust, this directory is QML.

| File | Does |
|---|---|
| `shell.qml` | the entry: one empty layer-shell surface per output (background layer, transparent, empty input region); draws nothing |
| `Rachi/Shell/Ipc/IpcClient.qml` | the module `Rachi.Shell.Ipc`, a host adapter (in `HOST_ADAPTERS` of `rachi-dev qml-lint`): one Quickshell `Socket` to a `rachi-ipc` daemon |
| `shell.qml` also holds one `PluginHost` | see "The plugin host" |
| `Rachi/Shell/Plugins/PluginHost.qml` | the module `Rachi.Shell.Plugins`, a host adapter (in `HOST_ADAPTERS`): runs `rachi plugin loads`, watches `revision.json`, loads the QML it names |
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

## Tests

`crates/rachi-ipc/tests/shell_adapter.rs` starts a real `rachi-ipc` server in a temporary directory and Quickshell
offscreen (`QT_QPA_PLATFORM=offscreen`, `QML_IMPORT_PATH=apps/rachi-shell`) with `tests/probe.qml`:
`adapter_gets_state_then_events`, `adapter_reconnects_after_daemon_restart`. They run in the `qml` job of CI. The plugin host is tested in `tools/rachi/tests/shell_plugins.rs` (Quickshell offscreen over a sandbox, the real `rachi plugin loads`) and `plugin_loads.rs` (the command alone).
`tests/FrameProbe.qml` is the item of `ui_frame_budget` (an input gets its frame within 50 ms at the effect level
`none`): a click changes its colour, and it reports the wall clock of the handler, of the swap of the frame with the
change and of the swap of the frame after it, with the time the event itself carries. `tests/frame-probe.qml` runs it
headless with clicks of Qt Test, `tests/frame-probe-layer.qml` on a layer of its own in a session;
`crates/rachi-vmtest/tests/frame.rs` reads the lines, has the budget and says what is and is not measured (see the
[README of rachi-vmtest](../../crates/rachi-vmtest/README.md)). The probe is a window of its own Quickshell, not an item
of `shell.qml`: the placeholder takes no input. The half of `ui_frame_budget` about the cold start of `rachi-hub`
(800 ms) is NOT RUN, there is no `rachi-hub`.
`shell.qml` itself needs a compositor (layer-shell), so it is only loaded in the VM: `boots_to_session` (`crates/rachi-vmtest/tests/shell.rs`), and `shell_smoke` and `two_outputs_are_listed_by_wm_outputs` (`tests/surfaces.rs`): one surface on every output, also on one plugged in later, back after the shell is killed, and the session kept when the shell or a plugin service dies.

## Packaging

The package `rachi-mod-shell-rachi` (`distributions/arch/packaging/rachi-mod-shell-rachi`) installs `shell.qml` and
everything under `Rachi/` to `/usr/share/rachi/shell/`, at the same relative paths: a new file there is shipped
without a list to edit, so only QML and `qmldir` files belong under `Rachi/` (`scripts/tests/packaging-test.sh`
checks). `tests/` and this README are not shipped. Run as `quickshell -p /usr/share/rachi/shell` by the
package's unit `rachi-shell.service`, which nothing enables yet (and the module `shell.rachi` is not enabled).
