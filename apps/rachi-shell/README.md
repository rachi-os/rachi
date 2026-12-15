# rachi-shell

The desktop shell of RachiOS: a Quickshell configuration. **Placeholder** (M9 T36): no styling, the design
comes with the owner. No Rust crate here; the daemons are Rust, this directory is QML.

| File | Does |
|---|---|
| `shell.qml` | the entry: one empty layer-shell surface per output (background layer, transparent, empty input region); draws nothing |
| `Rachi/Shell/Ipc/IpcClient.qml` | the module `Rachi.Shell.Ipc`, a host adapter (in `HOST_ADAPTERS` of `rachi-dev qml-lint`): one Quickshell `Socket` to a `rachi-ipc` daemon |
| `tests/probe.qml` | the config the tests run: the adapter and `console.log` of what it reports; opens no window |

## The adapter

`IpcClient { path; topics }` speaks `rachi-ipc` (`crates/rachi-ipc`): waits for the server's `hello` (refuses a
`proto` other than 1), sends `sub` with `topics`, and reports the answer's state once (`stateReceived(state)`,
`ready` becomes true) and then every event (`eventReceived(topic, data)`). When the connection ends or cannot
be made, it retries after `minRetryMs` (250), doubling up to `maxRetryMs` (5000); a `hello` resets the delay,
and every new connection subscribes again, so a restarted daemon gives a fresh `stateReceived`.

## Tests

`crates/rachi-ipc/tests/shell_adapter.rs` starts a real `rachi-ipc` server in a temporary directory and Quickshell
offscreen (`QT_QPA_PLATFORM=offscreen`, `QML_IMPORT_PATH=apps/rachi-shell`) with `tests/probe.qml`:
`adapter_gets_state_then_events`, `adapter_reconnects_after_daemon_restart`. They run in the `qml` job of CI.
`shell.qml` itself needs a compositor (layer-shell), so it is only loaded in the VM (T45, T51).

## Packaging

Not shipped yet: the shell goes in `rachi-mod-shell-rachi` (T43), which will install `apps/rachi-shell`.
