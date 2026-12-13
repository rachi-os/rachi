# rachi-wmd

The window-manager daemon of a user. It serves the `wm.*` topics of `rachi-ipc` on
`$XDG_RUNTIME_DIR/rachi/wm.sock` (`UserPaths::socket("wm")`) from one compositor behind the
`Compositor` trait of `rachi-wm`. Spec: 04.1, ADR-0033.

## Topics (requests, empty `{}` data)

| Topic | Answer |
|---|---|
| `wm.workspaces` | `Vec<Workspace>`, what `Compositor::workspaces` returns |
| `wm.windows` | `Vec<Window>`, what `Compositor::windows` returns |
| `wm.outputs` | `Vec<Output>`, what `Compositor::outputs` returns |
| `wm.caps` | `WmCaps { module, contract, caps }`: the module `wm.<id>`, its contract version, its capability names |

The reads are the trait's return types; the test `wm_topics_fields_match_trait` compares their
schemas, and a snapshot keeps the `wm.*` schemas stable. Events, `wm.focus` and the window actions
come with T18.

## Which compositor

Only `--dev-compositor mem` (the in-memory one, for tests and development). Without it the daemon
refuses with code 6. The niri adapter is not built in (blocked on a licence question); it joins in
`choice.rs` as a second variant, and the module registry will choose (T19).

## Run

    rachi-wmd --dev-compositor mem [--socket PATH]
