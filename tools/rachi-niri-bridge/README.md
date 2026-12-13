# rachi-niri-bridge

The process that reads niri for `rachi-wm`. It links `niri-ipc`, which is **GPL-3.0-or-later**, so this
crate is `GPL-3.0-or-later` (see `LICENSE`) while the rest of the repository is `MIT OR Apache-2.0`
(ADR-0015). It is the repository's **only GPL code**: nothing depends on it (`rachi-dev deps` refuses any
dependency), and `rachi-wm` reaches it only as a child process (ADR-0062). The model types come from
`rachi-wm` (MIT may be linked into GPL).

## What is inside

| Part | For |
|---|---|
| `main` | reads stdin line by line, writes replies to stdout; exits when stdin closes |
| `server::serve` | the loop: one request line in, one reply line out; garbage is answered with `input.invalid` and the loop goes on |
| `NiriSocket` | `$NIRI_SOCKET`, else the first `niri.*.sock` (by name) in `$XDG_RUNTIME_DIR`; one connection per request, so a restarted niri is found again; an error reply of niri is `internal.error` |
| `NiriCompositor` | `version`, `workspaces`, `windows`, `outputs` over the socket |
| `events::Translator` | niri events -> `WmEvent`; remembers windows, workspaces and focus, so opened is told from changed (table in the module doc) |
| `feed::run` | opens niri's `EventStream`, feeds the translator, opens it again after 500 ms when the socket is lost; niri resends its state, the translator tells only the difference |
| `map` | pure functions niri-ipc -> model. Transform is mapped by name, never assumed identity (winit reports `Flipped180`). A disabled output keeps its preferred mode as `current`, `enabled: false`. Window geometry is the tile in the workspace view, rounded; the window's output is that of its workspace. niri-ipc 26.4.0 has no fullscreen flag on a window, so `fullscreen` is always `false` |

`niri-ipc` is pinned `=26.4.0`, the crate of Arch's niri 26.04.

## Protocol

JSON lines, defined in `rachi_wm::bridge::protocol`: `{"id":N,"method":"version"|"workspaces"|"windows"|"outputs","params":{}}`
answered by `{"id":N,"result":...}` or `{"id":N,"error":{code,id,message,details}}`. After `{"id":N,"method":"subscribe"}`
(answered with `true`) the bridge pushes one `WmEvent` per line, `{"event":"window_closed","id":3}`; a line with an
`"event"` key is never a reply. The state niri starts with (`WorkspacesChanged`, `WindowsChanged`) is the first
events. Only the first `subscribe` starts the feed; a later one is answered and gets the events from then on.

## IPC gaps found (niri-ipc 26.4.0)

- A window has no fullscreen flag: `fullscreen` is always `false`.
- No output event: `OutputsChanged` is never pushed; outputs are read on request only.
- No layout mode in niri: `LayoutChanged` is not niri's to report (layoutd's, M8 T21+).
- No event for a deleted workspace (`WorkspacesChanged` replaces the list); the model has no event for it either.
- The model has no "window changed" event: any change of a known window (title, workspace, floating, geometry) is `WindowMoved`; focus is `WindowFocused`.
- A window that closes while focused is told as `WindowClosed` only; niri's next `WindowFocusChanged` is told if it names a window.

## Check

`cargo nextest run -p rachi-niri-bridge`. Tests use fixtures written from the shapes niri-ipc 26.4.0 documents
(the winit output from spec 09.1) and a throwaway unix listener, never the host's niri.
