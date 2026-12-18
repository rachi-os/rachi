# rachi-wm

The window-manager layer (kind `wm`): the `Compositor` trait that shell, launcher, OSD and settings
are written against, the data model of that trait, and the check of a compositor's capabilities and
contract version. Nothing in the trait layer knows a compositor by name; niri is reached through the bridge process
(module `bridge`), built in M8.

## What is inside

| Module (`src/`) | For |
|---|---|
| `compositor.rs` | `Compositor`, the trait, blocking: reads (`workspaces`, `windows`, `outputs`, `events`), `focus`, `window_action`, `apply_layout`, setup (`set_outputs`, `set_keymap`, `generate_config`, `validate_config`, `reload`), the window session (`save_session`, `restore_session`) and the login session (`start_session`, `stop_session`); `Caps` (`rachi_caps::CapSet`, `require(cap, module)` refuses with `module.unsupported`, exit code 6); `CONTRACT_VERSION`, `check_contract` (an unknown contract version of a module is code 6) |
| `model.rs` | `Workspace`, `Window`, `Output`, `Mode`, `Rect`, `Point`, `WmEvent`, `FocusTarget`, `WindowAction`, `LayoutMode`, `LayoutOpts`, `TilingVariant`; a `LayoutOpts` field the compositor lacks is refused with code 6, never ignored |
| `session.rs`, `setup.rs` | `WindowSession`, `RestoreReport` (a session carries no window titles); `WmToml`, `GeneratedConfig`, `Issue`, `OutputsConfig`, `KeymapConfig`, `SessionOpts`, `SessionHandle` |
| `mem/` | `MemCompositor`, the compositor in memory, for tests of the layers above and for the contract suite |
| `contract/` | `CASES`, `Fixture`, `run_all`: the cases every compositor must pass (see "Contract suite") |
| `bridge/` | the niri client (MIT): `protocol`, `BridgeCompositor`, `CAPS`, `bridge_program()`, `config` (see "niri through the bridge") |
| `layout/` | the pure layout model for `rachi-layoutd`: `file` (`LayoutsToml`), `floating`, `tiling`, `tiled`, `switch`, `journal`, `positions`, `topics` (see "The layout model") |
| `columns/` | `Columns`, `check_proportion`: the pure strip of columns that `MemCompositor` and the fake niri use to model the column actions |

Every type has serde and a JSON schema (`schemars`). Nothing in this crate knows a compositor by name or links
`niri-ipc`; the word niri appears only in `bridge/`.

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

`rachi_wm::contract` holds the cases every compositor must pass: `Fixture` (the compositor, `spawn_window(app_id, title)`,
`close_window`, `reload_state`, `has(cap)`), `CASES` and `run_all`. A case looks only at the windows it made
and closes them; it takes the branch of a capability from `Fixture::has`, expects code 6 without it and the
effect with it. Events are read through a subscription opened before the state is read (ADR-0033, rule 5: state
first, then events), with a time limit, so a compositor whose `events()` carries only the changes after the
subscription passes as well as one that replays its state.

`CASES`, in the order `run_all` runs them (names are what `rachi-wm-contract --list` prints):

| Group | Case | Caps it branches on |
|---|---|---|
| reads and events | `workspaces_and_windows_are_listed`, `a_spawned_window_is_listed_and_opens_an_event`, `closing_a_window_sends_closed`, `subscribe_gives_state_then_events`, `focus_moves_focus_and_sends_event`, `window_action_close_and_move_to_workspace` | none |
| capabilities | `apply_layout_without_cap_is_code_6_with_cap_applies`, `unsupported_layout_opts_are_code_6` | `layout.scrolling`, `layout.tiling`, `layout.floating`, `layout.dwindle` |
| window actions | `window_action_without_cap_is_code_6_or_applies` (also the actions behind `wm.always_on_top`, `wm.pip`, `wm.scratchpad`), `move_floating_moves_a_floating_window`, `column_actions_arrange_tiled_windows` | `wm.window_actions` and the three above |
| session and version | `session_save_restore_without_titles`, `contract_version_is_stable` | `wm.session_restore` |

`move_floating` and the three column actions (`consume_or_expel_left`, `set_column_width`, `set_window_height`)
are part of `wm.window_actions`; there is no separate cap for them. `column_actions_arrange_tiled_windows` polls
for up to 5 s and, because niri reports no tile position for a tile out of view, focuses a window once and reads
again; its failure message lists every window it saw.

### Caps and what they mean here

| Cap | In this layer |
|---|---|
| `wm.window_actions` | `Compositor::window_action` works: close, move to workspace, fullscreen and float toggles, `move_floating`, the three column actions. Also what `rachi-layoutd` needs to build `tiling` |
| `wm.outputs_config` | `set_outputs` works |
| `wm.keymap`, `wm.session_restore` | `set_keymap`, `save_session`/`restore_session` work (`MemCompositor` only so far) |
| `layout.tiling`, `layout.floating`, `layout.scrolling`, `layout.dwindle` | the compositor's own `apply_layout(mode)` works. A compositor that leaves `tiling` and `floating` to `rachi-layoutd` (niri) does not declare them: `apply_layout` is code 6 there, and the layout daemon puts windows in the mode through window actions |
| `wm.always_on_top`, `wm.pip`, `wm.scratchpad` | not claimed by niri; the actions are code 6 |

`wm.niri` through the bridge claims exactly `bridge::CAPS`: `wm.window_actions` and `wm.outputs_config` (the
manifest `distributions/arch/packaging/modules/wm/niri.toml` lists the same two; the test
`niri_manifest_equals_caps` keeps them equal).

### How a second compositor passes the contract

1. Implement `Compositor` for it and declare its caps honestly: a cap not declared must answer code 6
   (`Caps::require`), a cap declared must work. Report `contract()` = `CONTRACT_VERSION`.
2. Give the suite a `Fixture`: how a client window opens and closes on that compositor (`spawn_window` returns once
   the compositor lists the window) and `has(cap)`. `tests/contract_mem.rs` is the smallest example;
   `tools/rachi-niri-bridge/tests/contract_niri_fake.rs` runs the suite against a fake socket.
3. Call `contract::run_all(&fixture)` in a test (CI), and run the same `CASES` against the real compositor in a VM
   with `rachi-wm-contract` (`tools/rachi-wm-contract`; its `RealNiriFixture` is the niri one, a second
   compositor adds its own fixture there). The VM scenario is `wm_contract_niri` for niri.
4. Ship a manifest `modules/wm/<id>.toml` with `contract = 1` and the same caps; `rachi-wmd` refuses a manifest of
   another contract with code 6 and `rachi doctor` reports `wm.contract_mismatch`.

`tests/contract_mem.rs` runs the suite on `MemCompositor` with all its caps and with reduced cap sets, so both
branches of every capability run.

## niri through the bridge (`rachi_wm::bridge`)

niri is read by a separate process, `rachi-niri-bridge` (`tools/rachi-niri-bridge`), because `niri-ipc` is
GPL-3.0-or-later and this crate is `MIT OR Apache-2.0` (ADR-0062). This crate has no dependency on
`niri-ipc` or on the bridge (`cargo tree -p rachi-wm` shows no `niri-ipc`; `rachi-dev deps` refuses any
dependency on the bridge); the two meet only in the protocol.

- `bridge::protocol`: the protocol, JSON lines on the bridge's stdin and stdout. `Request` is
  `{"id":N,"method":"version"|"workspaces"|"windows"|"outputs"|"subscribe"|"focus"|"window_action"|"set_outputs"|"validate_config"|"reload","params":{}}`
  (params of `focus`, `window_action`, `set_outputs`: a `FocusTarget`, `WindowActionParams` (window and action flat), an `OutputsConfig`; the protocol also has `validate_config` and `reload`); `Response` is
  `{"id":N,"result":...}` or `{"id":N,"error":{code,id,message,details}}` (the error body of rachi-agent).
  Lines with an `"event"` key are events the bridge pushes after `subscribe`; `is_event_line` tells them from replies.
- `BridgeCompositor`: `spawn(program)` starts the bridge and talks over its pipes (`over(reader, writer)` takes
  any pipe pair, which is how the tests use a fake bridge). `workspaces`, `windows`, `outputs` and `version`
  are reads through the protocol; `focus`, `window_action` and `set_outputs` are requests the bridge turns into
  niri actions. `caps()` is the fixed list `bridge::CAPS` (`wm.window_actions`, `wm.outputs_config`), not asked of the bridge: the two ship
  together and a question would be one more way to fail. `always_on_top`, `pip`, `scratchpad` are refused in the client with code 6
  (their caps are not claimed); `set_keymap`, `apply_layout`, sessions are `module.unsupported`, code 6 (layouts are `rachi-layoutd`'s); `generate_config`, `validate_config` and `reload` work (below).
  A bridge found dead is started again before an action, but an action that dies halfway is not repeated (a toggle twice is undone).
  A reply to another question, a garbled line or a bridge that ended is `internal.error`, never a panic.
- `bridge_program()`: `$RACHI_NIRI_BRIDGE`, else `rachi-niri-bridge` beside the running program.
- Tests: `tests/bridge.rs` against a fake bridge on a socket pair; the real mapping is tested in the bridge.

### niri config (`bridge::config`, `adapter`)

`generate_config` makes `rachi-wm.kdl` in the client from `WmToml { text, layouts, input, effects }`. `text` is
read as `rachi_config::Wm::layered`: the shipped default binds under the user's `wm.toml` (ADR-0068), so the
generator holds no key data of its own. The file, in order: the "made by" line; one `input { }` block (the keyboard
layouts of `input` from `bridge::xkb`, and `touchpad { tap / natural-scroll }` by `[input.touchpad]`, a false
flag leaves its word out); `hotkey-overlay { skip-at-startup }`; `layout { gaps / border }` (`borders = 0` is
`border { off }`); a `floating` default adds `window-rule { open-floating true }` (`scrolling` is niri's own,
`tiling` is `rachi-layoutd`'s, nothing to write); the blur `layer-rule` at full effects; `binds`, one line per bind
that is on, in canonical-chord order (`bridge::binds`: `Super` is `Mod`, `WheelUp|Down` is `WheelScrollUp|Down`,
the action by the table of spec 04.3, strings escaped and a control character refused as `input.invalid`).
The layout chords `Mod+Alt+S/T/F/L` are default binds of the model, not code here.
`adapter("niri")` is the `Adapter` record (`id`, `config_dir`, `entry`, `caps`, `generate`) that callers use
without naming niri; an unknown id gives `None`.
An option whose cap the compositor lacks (`blur = true` needs `blur.layer`, niri declares none) is code 6;
bad toml, a bad bind or an unknown default mode is `input.invalid`. The file is a fragment: the session configuration of
`rachi-mod-wm-niri` includes it by this name between its base and the user's own `user.kdl`
([dotfiles](../../dotfiles/README.md)), and `rachi wm generate` writes it into `~/.config/niri` (with the default keyboard and effects of `WmToml`: the user's layouts are not fed in yet); outputs are not generated.

The keyboard layouts come as a typed value, `WmToml.input: UserLayouts { layouts: [{name, variant}], options }`
(where the user's list is kept waits for owner decision 8, so the caller gives it). A non-empty list makes
`input { keyboard { xkb { layout "us,ru"  variant ",phonetic"  options "caps:escape" } } }` (`bridge/xkb.rs`;
`variant` only when some layout has one, `options` only when set; an empty list writes no block). Names are
checked (letters, digits, `_ - :`) so none can break the kdl. An option of the group `grp:` is `input.invalid`:
switching is done by `rachi-inputd` (19.2), and niri switching on the same `Alt+Shift` would switch twice.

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
and/or `output`, the first fit wins, `master_ratio` per row; `index` is `Workspace.index`, the place the
compositor gives the workspace on its output, from 1: the number the bar prints, so a reorder in the compositor
moves the row with the number), `learn_workspaces` tells it which exist, a mode set
by `LayoutChanged` beats the row. A tiling workspace puts new windows through its `MasterStack` (`Action::Tile`, each
decision with its reason in the journal). A switch (`switch.rs`) brings every window of the workspace to the new
mode and loses none: to `floating` every tiled window floats (remembered place or cascade), to `scrolling` every
floating window is un-floated and widths stay, to `tiling` every floating window is un-floated, windows that share
a column are expelled (columns are inferred from the places of the tiled windows, one left edge = one column) and
the stack tiles all of them. Not done: the viewport of niri is not guarded in tiling (03.3 candidate, only a note).

`columns` is the pure strip of columns (`Columns`, `check_proportion`) that the in-memory compositor and the fake
niri both use to model the three column actions.

## Check

`cargo nextest run -p rachi-wm`

The effect level comes as a typed value too, `WmToml.effects: ShellEffects` (`none|reduced|full`, default `reduced`),
resolved by the caller (`resolve_effects` in `rachi-shell-core`, which this crate cannot depend on). Only `full`
writes `layer-rule { match namespace="^rachi-shell$"  background-effect { blur true } }` (niri 26.04 layer rules);
`SHELL_NAMESPACE` is the namespace of `apps/rachi-shell/shell.qml`, and a test keeps the two equal.
