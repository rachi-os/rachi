# rachi-niri-bridge

The process that reads niri for `rachi-wm`. It links `niri-ipc`, which is **GPL-3.0-or-later**, so this
crate is `GPL-3.0-or-later` (see `LICENSE`) while the rest of the repository is `MIT OR Apache-2.0`
(ADR-0015). It is the repository's **only GPL code**: nothing depends on it (`rachi-dev deps` refuses any
dependency), and `rachi-wm` reaches it only as a child process (ADR-0062). The model types come from
`rachi-wm` (MIT may be linked into GPL).

## Licence boundary

- This crate: `GPL-3.0-or-later` (`Cargo.toml`, own `LICENSE`), because `niri-ipc` is GPL-3.0-or-later. Everything else in the
  repository is `MIT OR Apache-2.0` (ADR-0015). ADR-0062 (accepted 2026-12-14) chose this as variant C: a separate process,
  not a `deny.toml` exception and not our own copy of the IPC types.
- The boundary is the process: `rachi-wm` starts the bridge as a child (`rachi_wm::bridge::BridgeCompositor`) and talks
  JSON lines; no MIT crate links the bridge. `rachi-dev deps` fails the build on `DependsOnGplBridge` (a dependency on
  the bridge crate) and on `NiriIpcOutsideBridge` (`niri-ipc` anywhere else). MIT code may be linked into the bridge
  (the model types and the protocol come from `rachi-wm`), never the other way round.
- The Arch package `rachi-mod-wm-niri` (`distributions/arch/packaging/rachi-mod-wm-niri/PKGBUILD`) carries the bridge, the module manifest
  and the GPL text; the other packages stay MIT/Apache. The workflow `bridge-niri-ipc-latest` builds the bridge weekly and on bridge
  PRs against the newest `niri-ipc`, so a changed type shows before niri is updated.

## What is inside

| Part | For |
|---|---|
| `main` | reads stdin line by line, writes replies to stdout; exits when stdin closes |
| `server::serve` | the loop: one request line in, one reply line out; garbage is answered with `input.invalid` and the loop goes on |
| `NiriSocket` | `$NIRI_SOCKET`, else the first `niri.*.sock` (by name) in `$XDG_RUNTIME_DIR`; one connection per request, so a restarted niri is found again; an error reply of niri is `internal.error` |
| `NiriCompositor` | `version`, `workspaces`, `windows`, `outputs` over the socket; `focus`, `window_action`, `set_outputs` as niri requests answered with `Handled` |
| `actions` | pure functions model -> niri requests (table below); `always_on_top`, `pip`, `scratchpad` are code 6 |
| `events::Translator` | niri events -> `WmEvent`; remembers windows, workspaces and focus, so opened is told from changed (table in the module doc) |
| `feed::run` | opens niri's `EventStream`, feeds the translator, opens it again after 500 ms when the socket is lost; niri resends its state, the translator tells only the difference |
| `map` | pure functions niri-ipc -> model. Transform is mapped by name, never assumed identity (winit reports `Flipped180`). A disabled output keeps its preferred mode as `current`, `enabled: false`. Window geometry is the tile in the workspace view, rounded; a tiled window, for which niri gives no view position, gets its place in the strip instead (columns side by side, each as wide as its widest tile, tiles stacked by row, from the strip's start); the window's output is that of its workspace. niri-ipc 26.4.0 has no fullscreen flag on a window, so `fullscreen` is always `false` |

`niri-ipc` is pinned `=26.4.0`, the crate of Arch's niri 26.04.

## Actions

| Model | niri-ipc request |
|---|---|
| `focus` window / workspace / output | `Action::FocusWindow{id}` / `FocusWorkspace{reference: Id}` / `FocusMonitor{output}` |
| `window_action` close | `Action::CloseWindow{id}` |
| `window_action` move_to_workspace | `Action::MoveWindowToWorkspace{window_id, reference: Id, focus: true}` (niri's default: focus follows a focused window) |
| `window_action` fullscreen | `Action::FullscreenWindow{id}` (a toggle) |
| `window_action` float | `Action::ToggleWindowFloating{id}` (a toggle) |
| `window_action` consume_or_expel_left | `Action::ConsumeOrExpelWindowLeft{id}` (niri-ipc 26.4.0 takes `id`); a floating window is `input.invalid` |
| `window_action` set_column_width | `Action::SetColumnWidth{change: SetProportion(p * 100)}`: no `id` in niri-ipc 26.4.0, so the bridge focuses the window first (unless it is focused); `SetProportion` is a percent (`"10%"` parses to `SetProportion(10.0)`) |
| `window_action` set_window_height | `Action::SetWindowHeight{id, change: SetProportion(p * 100)}` |
| `window_action` move_floating | `Action::MoveFloatingWindow{id, x, y: AdjustFixed}` by the difference from the reported place (`SetFixed` counts from the working area, the report from the output corner); a tiled window is refused first |
| `window_action` always_on_top, pip, scratchpad | none: code 6 (`module.unsupported`) |
| `reload` | `Action::LoadConfigFile { path: None }`: niri reloads its current config file now instead of waiting for its watcher |
| `validate_config` | no niri request: the files of `params` go to a private temp directory and `niri validate -c <entry>` runs on them (`$RACHI_NIRI`, else `niri` on the `PATH`); exit 0 answers `[]`, else one `error` issue with niri's output; a file name with a directory is `input.invalid` |
| `set_outputs` | per output, in this order, what is set: `Output{On}`, `Mode`, `Scale`, `Transform`, `Position`, `Off`. These are niri's temporary changes, not saved in its config |
| `set_keymap` | none: niri sets keyboard layouts only in its config file; code 6, `wm.keymap` not declared |

`Fullscreen` and `Float` toggle in the model too, so they map one to one; no "make it fullscreen" is built on
top, because niri-ipc 26.4.0 has no fullscreen state to compare with (see gaps). A mode wider than 65535 is
`input.invalid` before anything is sent. `set_outputs` is not atomic: a refusal in the middle leaves the earlier
requests applied. A refusal of niri (`Reply::Err`) is `internal.error` with `niri refused: <niri's words>`. niri
answers an action on a window that is not there with `Handled`, not an error, so `focus` and `window_action`
read the windows first and refuse an unknown id with `input.invalid`. An output request is answered by niri with
`OutputConfigChanged`; `OutputWasMissing` is `input.invalid`.

## Fake niri

Feature `testing` adds `fake::FakeNiri`: a niri-ipc socket in a temp directory over an in-memory model (one
output, two workspaces, windows, focus, float, move, close, event stream, reload). `tests/contract_niri_fake.rs`
runs the contract of `rachi-wm` through the client, the bridge loop and this socket.

## Protocol

JSON lines, defined in `rachi_wm::bridge::protocol`: `{"id":N,"method":"version"|"workspaces"|"windows"|"outputs"|"focus"|"window_action"|"set_outputs"|"validate_config"|"reload","params":{}}`
answered by `{"id":N,"result":...}` or `{"id":N,"error":{code,id,message,details}}`. After `{"id":N,"method":"subscribe"}`
(answered with `true`) the bridge pushes one `WmEvent` per line, `{"event":"window_closed","id":3}`; a line with an
`"event"` key is never a reply. The state niri starts with (`WorkspacesChanged`, `WindowsChanged`) is the first
events. Only the first `subscribe` starts the feed; a later one is answered and gets the events from then on.

## IPC gaps found (niri-ipc 26.4.0)

Full list with the evidence: the task notes `ipc-gaps.md` of the M8 task. The spec has no gap file yet (04.3 plans
`04.6-niri-gaps.md`, a name the main session settles).

| Gap | What the bridge does instead |
|---|---|
| A window has no fullscreen flag | `fullscreen` is always `false`; the action only toggles (no "make it fullscreen") |
| `SetColumnWidth` has no window id | the bridge focuses the window first unless it is focused, so acting on another window moves the focus |
| `SetProportion` is a percent, not a share | `p * 100` is sent |
| `MoveFloatingWindow` `SetFixed` counts from the working area, the reported tile position from the output corner | `AdjustFixed` by the difference from the reported place; a tiled window is refused first |
| A tiled window has no position in `windows` (seen in the live image: `tile_pos_in_workspace_view` is null for every tiled window) | the bridge builds a strip place from `pos_in_scrolling_layout` and `tile_size`; the fake niri reports tiled windows the same way |
| An action on an unknown window id is answered `Handled`, not an error | `focus` and `window_action` read the windows first and refuse an unknown id with `input.invalid` |
| No request sets keyboard layouts | `set_keymap` is code 6, `wm.keymap` not declared (config file only) |
| No output event | `OutputsChanged` is never pushed; outputs are read on request |
| No layout mode in niri | the mode is `rachi-layoutd`'s; `apply_layout` is code 6 |
| No event for a deleted workspace | `WorkspacesChanged` replaces the list; the model has no event for it |
| No "window changed" event | any change of a known window (title, workspace, floating, geometry) is `WindowMoved`; focus is `WindowFocused` |
| A window that closes while focused | told as `WindowClosed` only; niri's next `WindowFocusChanged` is told if it names a window |
| A window rule cannot match "opening on workspace X" | a per-workspace `floating` mode is applied after the window opens (a flicker; spec 04.3 open question 1) |
| No always-on-top, picture-in-picture or scratchpad | the three actions are code 6, their caps not declared |

Limits of the bridge itself: a second `subscribe` on a live bridge gets no state replay; `subscribe` is answered
`true` because a null result reads as none; `set_outputs` is not atomic and its changes are niri's temporary ones.

## Check

`cargo nextest run -p rachi-niri-bridge`. Tests use fixtures written from the shapes niri-ipc 26.4.0 documents
(the winit output from spec 09.1) and a throwaway unix listener, never the host's niri.
