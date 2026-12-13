# rachi-layoutd

The layout daemon of a user (MIT). It feeds the events of one compositor to the pure layout model of
`rachi-wm` (`rachi_wm::layout`: `State`, `on_event`, `Journal`), applies each decision through the
`Compositor` trait, remembers floating positions and serves `layout.*` on
`$XDG_RUNTIME_DIR/rachi/layout.sock` (`UserPaths::socket("layout")`). It never names niri: the
compositor is chosen as `rachi-wmd` does (`rachi_wm_runtime::choice`: the enabled `wm.*` module, or
`--dev-compositor mem` for tests). Spec: 04.2, 04.3, ADR-0033.

## Topics

| Topic | Kind | Data / payload |
|---|---|---|
| `layout.mode` | event, subscribable | state: `[{"workspace": 1, "mode": "floating"}, ...]` for every workspace; event: one `{"workspace", "mode"}` on each change |
| `layout.set` | request | `{"workspace": 1, "mode": "floating"}`; answer: the same. `input.invalid` for an unknown workspace, code 6 for `tiling` (T25) |
| `layout.get` | request | `{"workspace": 1}`; answer `{"workspace", "mode"}` |
| `layout.list` | request | `{}`; answer: the list of `{"workspace", "mode"}` |
| `layout.journal` | request | `{"last": 20}` (optional, default 50); answer: lines `{"sequence", "event", "action", "reason"}`, oldest first; `action` is `{"kind": "set_floating", "window", "floating"}` or `{"kind": "move_floating", "window", "x", "y"}` |

## How an action reaches the compositor

- `SetFloating`: `window_action(Float)`, which toggles, so it is sent only when the window is not
  already in the wanted state (the window is read first).
- `MoveFloating`: **no request in the `Compositor` trait.** niri-ipc has `MoveFloatingWindow`, the
  `wm.*` contract does not, so it is refused with code 6 and reported on stderr; the decision stays in
  the journal. Closing this needs a `WindowAction::MoveFloating` (contract change, bridge mapping).

## What is kept

- Positions: `UserPaths::layout_positions()` (`--positions`), loaded at start, written at most once a
  second when the model says they changed, and once at a clean stop.
- Modes are **not** written to disk: a restarted daemon starts from the default mode of the model
  (the per-workspace rows of `layouts.toml` are T26). Test `layoutd_restart_starts_from_the_default_modes`.

The daemon stops when the compositor has not answered for `--gone-after` seconds (30).
