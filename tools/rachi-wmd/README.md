# rachi-wmd

The window-manager daemon of a user. It serves the `wm.*` topics of `rachi-ipc` on
`$XDG_RUNTIME_DIR/rachi/wm.sock` (`UserPaths::socket("wm")`) from one compositor behind the
`Compositor` trait of `rachi-wm`. Spec: 04.1, ADR-0033.

## Read topics (requests, empty `{}` data)

| Topic | Answer |
|---|---|
| `wm.workspaces` | `Vec<Workspace>`, what `Compositor::workspaces` returns |
| `wm.windows` | `Vec<Window>`, what `Compositor::windows` returns |
| `wm.outputs` | `Vec<Output>`, what `Compositor::outputs` returns |
| `wm.caps` | `WmCaps { module, contract, caps }`: the module `wm.<id>`, its contract version, its capability names |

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

## Which compositor

Only `--dev-compositor mem` (the in-memory one, for tests and development). Without it the daemon
refuses with code 6. The niri adapter is not built in (blocked on a licence question); it joins in
`choice.rs` as a second variant, and the module registry will choose (T19).

## Run

    rachi-wmd --dev-compositor mem [--socket PATH]
