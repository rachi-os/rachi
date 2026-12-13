# rachi-layoutd

The layout daemon of a user (MIT). It feeds the events of one compositor to the pure layout model of
`rachi-wm` (`rachi_wm::layout`: `State`, `on_event`, `Journal`), applies each decision through the
`Compositor` trait, remembers floating positions and serves `layout.*` on
`$XDG_RUNTIME_DIR/rachi/layout.sock` (`UserPaths::socket("layout")`). It never names niri: the
compositor is chosen as `rachi-wmd` does (`rachi_wm_runtime::choice`: the enabled `wm.*` module, or
`--dev-compositor mem` for tests). Spec: 04.2, 04.3, ADR-0033.

The topics' types are `rachi_wm::layout::topics` and the service is `rachi_wm_runtime::layout::service` (the `rachi layout` client tests against it; a tool may not depend on a tool); this crate adds the positions on disk and the program.

## Topics

| Topic | Kind | Data / payload |
|---|---|---|
| `layout.mode` | event, subscribable | state: `[{"workspace": 1, "mode": "floating"}, ...]` for every workspace; event: one `{"workspace", "mode"}` on each change |
| `layout.set` | request | `{"workspace": 1, "mode": "floating", "dry_run": false}` (`workspace` absent: the active one; `dry_run`: check and answer, change nothing); answer: `{"workspace", "mode"}`. `input.invalid` for an unknown workspace, code 6 for `tiling` only when the compositor lacks `wm.window_actions` (tiling is made of the column actions). A switch applies its decisions at once (windows float, un-float, tile) |
| `layout.get` | request | `{"workspace": 1}` (absent: the active one); answer `{"workspace", "mode"}` |
| `layout.list` | request | `{}`; answer: the list of `{"workspace", "mode"}` |
| `layout.journal` | request | `{"last": 20}` (optional, default 50); answer: lines `{"sequence", "event", "action", "reason"}`, oldest first; `action` is `{"kind": "set_floating", "window", "floating"}` or `{"kind": "move_floating", "window", "x", "y"}`, `{"kind": "consume_or_expel_left", "window"}`, `{"kind": "set_column_width", "window", "proportion"}` or `{"kind": "set_window_height", "window", "proportion"}` |

## How an action reaches the compositor

- `SetFloating`: `window_action(Float)`, which toggles, so it is sent only when the window is not
  already in the wanted state (the window is read first).
- `MoveFloating`: `window_action(MoveFloating { x, y })`, an absolute position in logical pixels, so
  it is safe to repeat (niri: `MoveFloatingWindow` with `SetFixed`).
- `Tile(..)`: `window_action(ConsumeOrExpelLeft | SetColumnWidth | SetWindowHeight)`, the proportions of the
  output (niri: the bridge focuses the window first for the width, which has no id in niri-ipc 26.4.0).

## What is kept

- Positions: `UserPaths::layout_positions()` (`--positions`), loaded at start, written at most once a
  second when the model says they changed, and once at a clean stop.
- Modes are **not** written to disk: a restarted daemon starts from `layouts.toml` (`--layouts PATH`, else
  `layouts.toml` in the configuration directory; a missing or unreadable file is the defaults, said on stderr) and
  meets the windows already there as if they had just opened. Test `layoutd_restart_starts_from_the_default_modes`.
- Gaps: columns are inferred from window places, not read; a window un-floated by niri may not land at the right end
  of the strip; the viewport of niri is not stopped from scrolling in tiling (03.3 candidate).

The daemon stops when the compositor has not answered for `--gone-after` seconds (30).
