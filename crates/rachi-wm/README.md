# rachi-wm

The window-manager layer (kind `wm`): the `Compositor` trait that shell, launcher, OSD and settings
are written against, the data model of that trait, and the check of a compositor's capabilities and
contract version. Nothing in the trait layer knows a compositor by name; niri is reached through the bridge process
(module `bridge`), built task by task in M8.

## What is inside

| Part | For |
|---|---|
| `Compositor` | the trait, blocking: reads (`workspaces`, `windows`, `outputs`, `events`), `focus`, `window_action`, `apply_layout`, setup (`set_outputs`, `set_keymap`, `generate_config`, `validate_config`, `reload`), the window session (`save_session`, `restore_session`) and the login session (`start_session`, `stop_session`) |
| `Caps` | the capabilities of a compositor (`rachi_caps::CapSet`); `require(cap, module)` refuses with `module.unsupported`, exit code 6 |
| `CONTRACT_VERSION`, `check_contract` | the version of the `wm.*` contract this system speaks; an unknown version of a module is `module.unsupported`, exit code 6 |
| `Workspace`, `Window`, `Output`, `Mode`, `Rect`, `WmEvent` | what is read and what is announced |
| `FocusTarget`, `WindowAction`, `LayoutMode`, `LayoutOpts` | what is asked; a `LayoutOpts` field the compositor lacks is refused with code 6, never ignored |
| `WindowSession`, `RestoreReport` | the windows saved at logout and what a restore did; a session carries no window titles |

| `MemCompositor` | the compositor in memory, for tests of the layers above and for the contract suite; see below |

Every type has serde and a JSON schema (`schemars`).

## MemCompositor

`wm.mem`, blocking and without an async runtime. It differs from niri on purpose: caps are
`layout.tiling`, `layout.floating`, `layout.dwindle`, `wm.window_actions`, `wm.outputs_config`, `wm.keymap`,
`wm.session_restore` (no scrolling, blur, always-on-top, pip or scratchpad). `MemCompositor::with_caps` claims
fewer, so the contract suite can run both branches of a capability.

- State: workspaces `main` (active) and `second`, output `MEM-1`, windows opened by the test with
  `spawn_window` / `spawn_window_on` / `close_window` (a new window takes the focus).
- `events()` is a blocking iterator per subscriber; it carries the changes after the subscription, a
  dropped subscriber is forgotten.
- `apply_layout`: scrolling is code 6; `columns` is code 6 in every mode (it belongs to scrolling);
  `gaps`, `borders`, `ratio` (strictly between 0 and 1), `master_count` are kept; `variant` only for
  tiling, and `dwindle` only because `layout.dwindle` is declared. `always_on_top`, `pip`, `scratchpad`
  actions are code 6.
- Config: `key = value` lines of its own (`mem.conf`), no compositor's format. A session saves no title.
- An unknown window, workspace, output or session is `input.invalid`.

## Contract suite

`rachi_wm::contract` holds the cases every compositor must pass: `Fixture` (the compositor, `spawn_window`,
`close_window`, `reload_state`, `has(cap)`), `CASES` and `run_all`. A case looks only at the windows it made
and closes them; it takes the branch of a capability from `Fixture::has`, expects code 6 without it and the
effect with it. Group 1 is reads and events; group 2 is capabilities, the unsupported `LayoutOpts` fields,
window actions, the session without titles and `contract_version_is_stable`. Events are read through a
subscription opened before the state is read (ADR-0033, rule 5: state first, then events), with a time
limit, so a compositor whose `events()` carries only the changes after the subscription passes as well as
one that replays its state. `tests/contract_mem.rs` runs the suite on `MemCompositor` with all its caps and
with few of them.

## niri through the bridge (`rachi_wm::bridge`)

niri is read by a separate process, `rachi-niri-bridge` (`tools/rachi-niri-bridge`), because `niri-ipc` is
GPL-3.0-or-later and this crate is `MIT OR Apache-2.0` (ADR-0062). This crate has no dependency on
`niri-ipc` or on the bridge (`cargo tree -p rachi-wm` shows no `niri-ipc`; `rachi-dev deps` refuses any
dependency on the bridge); the two meet only in the protocol.

- `bridge::protocol`: the protocol, JSON lines on the bridge's stdin and stdout. `Request` is
  `{"id":N,"method":"version"|"workspaces"|"windows"|"outputs"|"subscribe"|"focus"|"window_action"|"set_outputs","params":{}}`
  (params of the last three: a `FocusTarget`, `WindowActionParams` (window and action flat), an `OutputsConfig`); `Response` is
  `{"id":N,"result":...}` or `{"id":N,"error":{code,id,message,details}}` (the error body of rachi-agent).
  Lines with an `"event"` key are reserved for pushed events (T9); `is_event_line` lets a reader skip them.
- `BridgeCompositor`: `spawn(program)` starts the bridge and talks over its pipes (`over(reader, writer)` takes
  any pipe pair, which is how the tests use a fake bridge). `workspaces`, `windows`, `outputs` and `version`
  are reads through the protocol; `focus`, `window_action` and `set_outputs` are requests the bridge turns into
  niri actions. `caps()` is the fixed list `bridge::CAPS` (`wm.window_actions`, `wm.outputs_config`), not asked of the bridge: the two ship
  together and a question would be one more way to fail. `always_on_top`, `pip`, `scratchpad` are refused in the client with code 6
  (their caps are not claimed); `set_keymap`, layouts, config, sessions are `module.unsupported`, code 6, for now.
  A bridge found dead is started again before an action, but an action that dies halfway is not repeated (a toggle twice is undone).
  A reply to another question, a garbled line or a bridge that ended is `internal.error`, never a panic.
- `bridge_program()`: `$RACHI_NIRI_BRIDGE`, else `rachi-niri-bridge` beside the running program.
- Tests: `tests/bridge.rs` against a fake bridge on a socket pair; the real mapping is tested in the bridge.

## Check

`cargo nextest run -p rachi-wm`

### niri config (`bridge::config`)

`generate_config` makes `rachi-wm.kdl` in the client from `WmToml { text, layouts }` (`wm.toml` and
`layouts.toml` as raw text): `gaps`, `borders` (0 = `border { off }`), `blur` and `layouts.toml`'s `default`
mode. `layout { gaps / border }` for the first two; a `floating` default adds
`window-rule { open-floating true }` (`scrolling` is niri's own, `tiling` is `rachi-layoutd`'s, nothing to
write); `binds` holds the three mode chords `Mod+Alt+S/T/F` running `rachi layout set <mode>` and `Mod+Alt+L`
running `rachi layout next`. The chords are `MODE_CHORDS` and `NEXT_CHORD`, the spec 04.2 defaults (approved).
An option whose cap the compositor lacks (`blur = true` needs `blur.layer`, niri declares none) is code 6;
bad toml or an unknown default mode is `input.invalid`. The file is a fragment: outputs, input and the user's
own `user.kdl` are not written and not included yet.

`validate_config` sends the files to the bridge (`validate_config` request), which writes them to a private
directory and runs `niri validate -c <file>` (program `$RACHI_NIRI`, else `niri` on the `PATH`): exit 0 is no
issues, any other exit is one `error` issue with niri's words. `reload` is niri's `LoadConfigFile` action
through the bridge (`reload` request). Neither writes to the host's configuration.

## The layout model (`rachi_wm::layout`)

`layouts.toml` (`LayoutsToml`, one parser, also used by the bridge's config generator) and the pure state
`State` + `on_event(&mut State, WmEvent) -> Vec<Action>` for `rachi-layoutd`. `floating` makes every new window
floating and cascades it (the step is a placeholder, M8 owner question 4), remembering the position by `app_id`;
`scrolling` never acts. No compositor type here; the runtime maps `Action` to its compositor.

`tiling` is the master-stack model, pure like the rest: `MasterStack::open` / `close(WindowId) -> Vec<TilingAction>`.
One master column of `master_ratio` (placeholder 0.6, owner question 3; a bad ratio falls back to it), every other
window in one stack column with equal heights; the master alone takes the full width (04.3 is silent, this is the
choice); a new window joins the stack, closing the master promotes the first of the stack, closing a stack window
only removes it. `TilingAction` is niri-level (`ConsumeOrExpelLeft`, `SetColumnWidth`, `SetWindowHeight`, proportions
of the output); the contract carries them as `WindowAction::ConsumeOrExpelLeft`, `SetColumnWidth { proportion }`,
`SetWindowHeight { proportion }` (behind `wm.window_actions`, like `move_floating`; a floating window or a share
outside `(0, 1]` is `input.invalid`). The model assumes a new window opens in its own column at the right end; a
column simulator with `proptest` checks the invariants (all windows on the strip, widths sum <= 1, one master,
equal stack heights).

`State` now holds the modes per workspace: `with_rows` takes the `[[workspace]]` rows (selected by `name`, `index`
and/or `output`, the first fit wins, `master_ratio` per row; `index` is the place among the workspaces of the same
output by id, from 1, since the model has no index of its own), `learn_workspaces` tells it which exist, a mode set
by `LayoutChanged` beats the row. A tiling workspace puts new windows through its `MasterStack` (`Action::Tile`, each
decision with its reason in the journal). A switch (`switch.rs`) brings every window of the workspace to the new
mode and loses none: to `floating` every tiled window floats (remembered place or cascade), to `scrolling` every
floating window is un-floated and widths stay, to `tiling` every floating window is un-floated, windows that share
a column are expelled (columns are inferred from the places of the tiled windows, one left edge = one column) and
the stack tiles all of them. Not done: the viewport of niri is not guarded in tiling (03.3 candidate, only a note).

`columns` is the pure strip of columns (`Columns`, `check_proportion`) that the in-memory compositor and the fake
niri both use to model the three column actions.
