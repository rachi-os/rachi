# rachi-summon

The decision behind `rachi summon <id>` (05.1): focus the window of an application if it has one, else
start it. The crate knows desktop entries, `Exec` lines, the windows of a session and a launcher; the socket
to `rachi-wmd` and the command line are in `tools/rachi`.

| Module (`src/`) | For |
|---|---|
| `entry.rs` | `DesktopEntry`: `find(application_dirs, id)` (id with or without `.desktop`; a `-` of the id may be a subdirectory, the first directory wins), `parse`, `owns_app_id`, `launch` |
| `exec.rs` | `argv(exec, fields)`: the `Exec` line as an argument list, no shell |
| `launch.rs` | `Launcher` (trait), `Launch {argv, working_dir}`, `SystemLauncher` |
| `summon.rs` | `Desk` (windows + focus; every `Compositor` is one), `plan`, `perform`, `Action`, `Started` |

## Rules

- **Which window.** A window belongs to the entry when its `app_id` equals the desktop id without `.desktop` or
  `StartupWMClass`, ignoring ASCII case. Of several, the lowest window id is focused.
- **Multi-window.** `X-Rachi-MultiWindow=true` or `SingleMainWindow=false` (Desktop Entry 1.5) in the entry.
  Such an app is started again by every summon (05.1: «для многооконного приложения — второе окно»). Any other
  app is started again only when asked (`new_window`). Absent keys mean one window.
- **`Exec`.** The value is unescaped as a string (`\s \n \t \r \\`), split on white space outside double quotes
  (inside: `\"`, `` \` ``, `\$`, `\\`). Dropped codes: `%f %F %u %U %d %D %n %N %v %m` (summon opens nothing);
  `%i` is `--icon <Icon>` or nothing; `%c` the name; `%k` the entry's path; `%%` a percent. An unbalanced quote,
  an unknown code, an empty line or a line that leaves no program is refused (`input.invalid`).
- **Refused entries.** `Hidden=true`, a `Type` other than `Application`, `Terminal=true` (which terminal is
  not summon's to know), no `Exec`. `NoDisplay` entries may be summoned (hotkeys do).
- **Launch.** `SystemLauncher` runs the program without a shell, in its own process group
  (`process_group(0)`, no `unsafe`), with standard streams on `/dev/null`, in `Path=` when it is a directory;
  it does not wait. `TryExec` and `DBusActivatable` are not read.

The launcher apps provider (`tools/rachi-launcherd`) has its own small reader of the same files for listing and
never reads `Exec`; a tool cannot be a dependency of `tools/rachi`, so the two stay apart.

## Tests

`tests/summon.rs` on `MemCompositor` with a launcher that opens a window instead of a process:
`summon_twice_gives_one_process_and_focused_window`, `summon_multiwindow_app_starts_second`, plus
`new_window` and `StartupWMClass`. `exec.rs` and `entry.rs` carry the parsing tests.
