# The `rachi-mod-shell-rachi` package

The module `shell.rachi`: the desktop shell of RachiOS as an implementation of the kind `shell` (ADR-0042). It carries
the Quickshell configuration of [apps/rachi-shell](../../../../apps/rachi-shell/README.md) (a placeholder until the
design is made) and the manifest; it has no program.

| Where it goes | What it is |
|---|---|
| `/usr/share/rachi/modules/shell/rachi.toml` | the manifest ([modules](../modules/README.md)) |
| `/usr/share/rachi/shell/shell.qml` | the entry of the configuration: `quickshell -p /usr/share/rachi/shell` |
| `/usr/share/rachi/shell/Rachi/Shell/Ipc/` | the QML module `Rachi.Shell.Ipc` (`qmldir`, `IpcClient.qml`) |
| `/usr/share/rachi/shell/Rachi/Shell/Plugins/` | the QML module `Rachi.Shell.Plugins` (`qmldir`, `PluginHost.qml`) |

Every file under `shell.qml` and `Rachi/` of `apps/rachi-shell` goes in, at the same relative path, so the modules
sit beside the entry that imports them; `tests/` and the README do not. `depends=(rachi quickshell)`: `quickshell`
brings Qt 6 (`qt6-declarative`, `qt6-wayland`, `qt6-svg`).

`scripts/build-package.sh` makes it together with `rachi` and `rachi-mod-wm-niri`. The live image installs it; the
installer does not put it on a disk yet, and nothing starts the shell: there is no unit for it, and the module is
**not enabled** anywhere. The state without a shell (`none`) is just that: `shell.rachi` never enabled.

The manifest declares **no capabilities yet**: a capability is declared with the code that provides it, proven on a
real session. `rachi module enable shell.rachi` refuses it (`module.has_findings`, finding
`module.manifest_missing_required_cap`, `shell.lock`) until the lock screen is declared; the lock itself
(`apps/rachi-lock`, in the `rachi` package) does not need the module.

`scripts/tests/packaging-test.sh` checks the package's lines and what `apps/rachi-shell` would put in it; the VM
scenario `shell_packages_present` checks the installed files on the live image.
