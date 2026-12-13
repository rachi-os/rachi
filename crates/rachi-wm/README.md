# rachi-wm

The window-manager layer (kind `wm`): the `Compositor` trait that shell, launcher, OSD and settings
are written against, the data model of that trait, and the check of a compositor's capabilities and
contract version. Nothing here knows a compositor by name; the niri implementation and the in-memory
one join this crate in later tasks of M8.

## What is inside

| Part | For |
|---|---|
| `Compositor` | the trait, blocking: reads (`workspaces`, `windows`, `outputs`, `events`), `focus`, `window_action`, `apply_layout`, setup (`set_outputs`, `set_keymap`, `generate_config`, `validate_config`, `reload`), the window session (`save_session`, `restore_session`) and the login session (`start_session`, `stop_session`) |
| `Caps` | the capabilities of a compositor (`rachi_caps::CapSet`); `require(cap, module)` refuses with `module.unsupported`, exit code 6 |
| `CONTRACT_VERSION`, `check_contract` | the version of the `wm.*` contract this system speaks; an unknown version of a module is `module.unsupported`, exit code 6 |
| `Workspace`, `Window`, `Output`, `Mode`, `Rect`, `WmEvent` | what is read and what is announced |
| `FocusTarget`, `WindowAction`, `LayoutMode`, `LayoutOpts` | what is asked; a `LayoutOpts` field the compositor lacks is refused with code 6, never ignored |
| `WindowSession`, `RestoreReport` | the windows saved at logout and what a restore did; a session carries no window titles |

Every type has serde and a JSON schema (`schemars`).

## Check

`cargo nextest run -p rachi-wm`
