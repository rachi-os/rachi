# rachi-wmd

The window-manager daemon of a user. It serves the `wm.*` topics of `rachi-ipc` on
`$XDG_RUNTIME_DIR/rachi/wm.sock` (`UserPaths::socket("wm")`) from one compositor behind the
`Compositor` trait of `rachi-wm`. Spec: 04.1, ADR-0033.

## Read topics (requests, empty `{}` data)

| Topic | Answer |
|---|---|
| `wm.workspaces` | `Vec<Workspace>`, what `Compositor::workspaces` returns; each has `index`, its place on its output from 1 as the compositor counts it, and the niri bridge gives them output by output in the order of the places |
| `wm.windows` | `Vec<Window>`, what `Compositor::windows` returns |
| `wm.outputs` | `Vec<Output>`, what `Compositor::outputs` returns |
| `wm.caps` | `WmCaps { module, contract, caps }`: the module `wm.<id>`, its contract version, its capability names |

`wm.apply_layout` goes straight to the compositor's `apply_layout`; it is **not** forwarded to `rachi-layoutd` (the plan's decision 7 is open). On niri it is therefore code 6, and a layout mode is set with `layout.set` on `layout.sock` (`rachi layout set`). `wm.window_action` carries every action of the contract, including `move_floating` and the column actions `consume_or_expel_left`, `set_column_width`, `set_window_height`.

The reads are the trait's return types; the test `wm_topics_fields_match_trait` compares their
schemas, and a snapshot keeps the `wm.*` schemas stable.

## Events and actions

| Topic | Kind | Data / payload |
|---|---|---|
| `wm.event` | event, subscribable | state: `WmState { workspaces, windows, outputs }`; events: `WmEvent` (tag `event`) from `Compositor::events()` |
| `wm.focus` | request | `FocusTarget` (`{"target": "window", "id": 3}`); answer `null` |
| `wm.window_action` | request | `{"window": 3, "action": "close"}`: `WindowId` plus `WindowAction` (flattened); answer `null` |
| `wm.apply_layout` | request | `{"workspace": 1, "mode": "tiling", "opts": {}}`; answer `null` |

A subscription answers with the state first, then the events (ADR-0033, rule 5): the state is read
at the subscription and `rachi-ipc` holds the events that come meanwhile until it is sent. One
thread reads `Compositor::events()` and publishes to every subscriber. A subscriber that does not
read is closed by `rachi-ipc` once 256 messages wait for it (`Options::queue`): its last message is
the error `ipc.slow_consumer`; the others are not held up. A refusal of the compositor (missing
capability, code 6 `module.unsupported`) goes to the client as the refusal envelope unchanged. Every
request is answered from a thread of its own.

## Plugin services (`rights.rs`, ADR-0041)

The server runs with `rachi_plugin::ipc_gate::PluginIpcGate` in `Options.gate` when a home directory
is known (places: the user's and the system's installed plugins). A peer that is not the process of
a `rachi-plugin@<id>.service` unit is not touched. A plugin needs an `ipc` right of its manifest:
`wm.focus`, `wm.window_action`, `wm.apply_layout` each need their own name; every other request and
every subscription needs `wm.read` (a pattern `wm.*` covers all). Without it: code 3 `auth.required`
with `details.plugin` and `details.right`, journaled for `rachi doctor` (`plugin.permission_denied`).
`--root` points `/proc` under the root as well, so tests with a root see no plugin and gate nothing.

## Which compositor

The module registry chooses (`selection.rs`, `choice.rs` in `crates/rachi-wm-runtime`, shared with `rachi-layoutd`): the daemon reads the system's
`modules.toml` and the installed manifests (`rachi-module`, `Enabled::system_only`, `Registry`) and
serves the one enabled `wm.*` module. `wm.niri` becomes `rachi_wm::bridge::BridgeCompositor::start()`,
which starts the GPL bridge process (`$RACHI_NIRI_BRIDGE`, else beside the daemon; the daemon links
nothing GPL). A module without an adapter here (`wm.hyprland`) is refused.

`--dev-compositor mem` (the in-memory one) stays as the test and development switch and skips the
registry. `--root DIR` reads the module lists under another system root (tests).

Refused with **code 6** (`module.unsupported`), before any socket is made:

- no `wm.*` module enabled, or more than one;
- the module is enabled and not installed, or has no adapter;
- its manifest `contract` differs from `rachi_wm::CONTRACT_VERSION`;
- the built compositor's own `contract()` differs (`Compositor::ensure_contract`).

`rachi doctor` tells the user why: the check `WindowManager` (`rachi-doctor`) reads the same module
lists and reports `wm.contract_mismatch` for a manifest of another contract. The daemon writes no
file for it. A mismatch found only at runtime is the daemon's own refusal and its failed unit
(`units.failed`).

## Restarts and the end of the session (`relay.rs` in `crates/rachi-wm-runtime`)

- niri restarts: the bridge re-opens its link to niri every 500 ms and the translator turns niri's
  fresh state into the difference, so events resume on the same stream; reads fail until niri is
  back (they are errors, not hangs).
- the bridge dies: the event stream ends; the relay asks `Compositor::events()` again (which starts
  the bridge) after 100 ms, doubling up to 2 s while that fails. Events between the end and the new
  stream are not replayed.
- niri gone for good: the compositor is read (`workspaces`) every 2 s; when no read has succeeded for
  30 s (`--gone-after SECONDS`) the daemon stops its server and exits with code 0.
- SIGTERM and SIGINT stop the server and exit with code 0.

Tests: `tests/guard.rs` runs the daemon as a process on a temporary system root with
`rachi-fake-niri` and the bridge as programs (built with cargo when not beside the test binary):
`wmd_refuses_unknown_contract`, `wmd_survives_niri_restart`, SIGTERM and gone-for-good.

## The layout daemon (`supervise.rs`, `layoutd.rs`)

wmd starts `rachi-layoutd` (`$RACHI_LAYOUTD`, else the program beside wmd) with its own `--root` and
`--dev-compositor`, restarts it when it dies or exits non-zero (backoff 100 ms doubling to 5 s, reset after a run
of 10 s), leaves it alone after a clean exit 0, and stops it with SIGTERM, then a kill after 3 s, when wmd stops.
`--no-layoutd` turns this off. A wmd killed with SIGKILL does not stop layoutd (no pipe watcher yet): the orphan stops
only when it has lost the compositor for its own `--gone-after`. Spec: 04.1, 04.3; licence: this daemon is MIT and links
nothing GPL, the bridge is a child process of the compositor client (`tools/rachi-niri-bridge`, ADR-0062).

## Run

    rachi-wmd [--root DIR] [--socket PATH] [--gone-after SECONDS]
    rachi-wmd --dev-compositor mem [--socket PATH]
