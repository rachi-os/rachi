# rachi-shell-core

The shell layer (kind `shell`, ADR-0042): the `ShellHost` trait that every implementation of the shell is
written against, the data it shows, the topics it listens to, and the contract cases every implementation
must pass. Nothing here draws or links Qt; the real shell lives in `apps/rachi-shell`.

## What is inside

| Module (`src/`) | For |
|---|---|
| `host.rs` | `ShellHost`: show notifications (all or one), ask the daemon to dismiss one, show launcher results, show an OSD event, take a desktop update, run an action of the registry, `summon`; `id()` and `caps()` |
| `model.rs` | `Notification`, `LauncherResult`, `OsdKind` (topic per indicator), `OsdEvent`, `Desktop`, `DesktopUpdate` |
| `route.rs` | `route_topic`: the one home of the topic names; `notify.state`/`notify.event`, `wm.workspaces`/`wm.windows`/`wm.outputs` and the OSD topics become calls on the host; a missing `shell.*` cap is code 6, a bad payload `input.invalid`, an unknown topic `Routed::Ignored` |
| `mem.rs` | `MemShellHost` (`shell.mem`): all nine `shell.*` caps by default, records every `Call`, keeps what it was shown, `restart()` forgets it all |
| `effects.rs` | what `ui.effects = auto` comes to (05.5): `resolve_effects(setting, &impl EffectsEnvironment) -> Resolved { level, reason }` as pure functions; the environment trait asks `gl_renderer`, `on_battery`, `power_saver`, `blur_layer`. `auto`: llvmpipe/softpipe renderer is `none`; on battery with power-saver is `reduced`; no `blur.layer` cap lowers `full` to `reduced`; otherwise `full`. A named level is kept. `effective_theme_transition` applies the 05.5 rule (`reduced` motion turns `reveal`/`wipe` into `crossfade`; `none` motion or effects into `instant`) |
| `contract/` | `Fixture`, `CASES`, `run_all` (see below) |

The desktop (workspaces, windows, outputs) comes from `wm.*` topics only; the shell never asks a compositor.

## Contract suite

`Fixture` plays the daemons and reads back what the shell shows. Group 1:

| Case | Says |
|---|---|
| `notifications_are_shown_not_owned` | notifications arrive from the daemon; a dismiss is a request, the history stays; after a restart the shell shows what the daemon holds. Without `shell.notifications_ui`: code 6 |
| `osd_follows_ipc_topics` | each OSD topic shows its indicator with the payload untouched; an unknown topic shows nothing. Without `shell.osd`: code 6 |
| `desktop_data_only_from_wm_topics` | the desktop changes on `wm.*` topics and on nothing else; a bad payload is `input.invalid` |

`tests/contract_mem.rs` runs the suite on `MemShellHost` with all caps and with `shell.osd` and
`shell.notifications_ui` removed.

## Check

`cargo nextest run -p rachi-shell-core`
