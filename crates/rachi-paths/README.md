# rachi-paths

Where RachiOS keeps its files. This is one of the few crates allowed to spell system paths as
literals; everything else asks it, which keeps the knowledge of the file system layout in one
place and lets tests point a tool at a temporary root.

## What is inside

| Part | For |
|---|---|
| `SystemPaths::new(root)` | system-wide files under a root: configuration, the install record, module and plugin directories, state and runtime directories, `os-release`, the boot partition, the snapshots directory |
| transactions and rollback | `tx_state_file` (the open transaction), `rollback_record` (what the last rollback did), `snapboot_flag` and `reboot_flag` (while they exist, changes are refused), `top_level_mount` (where the top of the root file system is mounted during a rollback), `lock_file` (held by the one rachi that is changing the system) |
| plugin transaction marker | `SystemPaths::plugin_transaction_marker` (`/run/rachi/plugin-transaction.json`): the id of the last package transaction the system plugin revision was raised for; volatile, a restart forgets it |
| plugin packages | `SystemPaths::plugin_packages_dir` (`/usr/share/rachi/plugin-packages`): where the packages of our repository lay plugins; the only source `rachi plugin install` and `update` accept (ADR-0038) |
| plugin receipts | `plugin_receipts_dir` on both `SystemPaths` (`/var/lib/rachi/plugins`) and `UserPaths` (`~/.local/state/rachi/plugins`): one `<id>.json` per installed plugin (05.3) |
| plugin denials of system daemons | `SystemPaths::plugin_denials_dir` (`/var/lib/rachi/plugin-denials`) and `plugin_denials_file(uid)` (`<uid>.json`): written by root, read by that user (ADR-0066); the journal of the user's own daemons stays `UserPaths::plugin_denials_file` |
| a user seen by a system daemon | `UserPaths::of_home(home)`: the standard places under a home taken from the user database; the environment is not asked |
| the kernel's tables | `kernel_release`, `cpu_table`, `memory_table`, `swap_table`, `efi_interface` |
| how the system starts | `kernel_preset` |
| packages and modules | system: `modules_config` (the modules enabled for the machine), `hooks_dir` (the scripts the package manager's hooks run), `pkg_state_dir` (the privileged package helper's own files), `package_db_dir`, `package_db_lock` (the package manager's database and its lock), `limine_loader` (the boot loader's EFI program the `limine` package installs), `package_hooks_dir`, `package_guard_hook`, `package_guard_script` (the guard hook of the distribution and the script it runs). User: `packages_manifest`, `packages_applied` (what was installed from the manifest), `modules_config` (the modules the user enabled), `pkg_build_dir` (where packages are built from source, under the cache), `pkg_database_dir` (the private databases the list of updates is read from) |
| `UserPaths::from_env()` | a user's files by the XDG rules: configuration and `config_file(name)` in it, `app_config_dir(app)` (another program's directory beside it, `~/.config/niri`), state, data, cache, the defaults link, service sockets, `lock_attempts_file` (the lock screen's record of wrong passwords, in the runtime directory), `shell_theme_file` (the `Theme.json` the QML hosts read; the base of the package is `SystemPaths::theme_dir`), `language_file` (the language of the session; the catalogs of the packages are `SystemPaths::i18n_dir`), the wallpaper files (`wallpaper_repos`, `wallpaper_objects`, `wallpaper_repo_sets`; the package side is `SystemPaths::wallpaper_repos_default`) |
| `UserPaths::from_env_or_home(home)`, `SystemPaths::user_database`, `home_in_database(text, uid)` | the same for a process without `HOME` (a system service): the environment wins, then the home directory the local user database names for the uid. Only that file is read: users of systemd-homed or of a directory service are not in it |

## Use

Production code passes `/` as the root; a test passes a temporary directory and gets the same
layout under it.

## Check

```
cargo test -p rachi-paths
```
