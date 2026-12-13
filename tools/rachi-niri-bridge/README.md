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
| `map` | pure functions niri-ipc -> model. Transform is mapped by name, never assumed identity (winit reports `Flipped180`). A disabled output keeps its preferred mode as `current`, `enabled: false`. Window geometry is the tile in the workspace view, rounded; the window's output is that of its workspace. niri-ipc 26.4.0 has no fullscreen flag on a window, so `fullscreen` is always `false` |

`niri-ipc` is pinned `=26.4.0`, the crate of Arch's niri 26.04.

## Protocol

JSON lines, defined in `rachi_wm::bridge::protocol`: `{"id":N,"method":"version"|"workspaces"|"windows"|"outputs","params":{}}`
answered by `{"id":N,"result":...}` or `{"id":N,"error":{code,id,message,details}}`. Lines with an `"event"` key
are reserved for pushed events (M8 T9) and are not sent yet.

## Check

`cargo nextest run -p rachi-niri-bridge`. Tests use fixtures written from the shapes niri-ipc 26.4.0 documents
(the winit output from spec 09.1) and a throwaway unix listener, never the host's niri.
