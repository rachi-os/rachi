# The `rachi-mod-shell-rachi` package

The module `shell.rachi`: the desktop shell of RachiOS as an implementation of the kind `shell` (ADR-0042). It carries
the Quickshell configuration of [apps/rachi-shell](../../../../apps/rachi-shell/README.md) (a placeholder until the
design is made) and the manifest; it has no program.

| Where it goes | What it is |
|---|---|
| `/usr/share/rachi/modules/shell/rachi.toml` | the manifest ([modules](../modules/README.md)) |
| `/usr/lib/systemd/user/rachi-shell.service` | the unit that runs the shell in the user's session (`rachi-shell.service` here) |
| `/usr/share/rachi/shell/shell.qml` | the entry of the configuration: `quickshell -p /usr/share/rachi/shell` |
| `/usr/share/rachi/shell/Rachi/Shell/Ipc/` | the QML module `Rachi.Shell.Ipc` (`qmldir`, `IpcClient.qml`) |
| `/usr/share/rachi/shell/Rachi/Shell/Plugins/` | the QML module `Rachi.Shell.Plugins` (`qmldir`, `PluginHost.qml`) |
| `/usr/share/rachi/shell/Rachi/Shell/Theme/` | the QML module `Rachi.Shell.Theme` (`qmldir`, `ThemeHost.qml`, the generated `ThemeFill.qml`) |
| `/usr/share/rachi/shell/Rachi/Shell/I18n/` | the QML module `Rachi.Shell.I18n` (`qmldir`, `I18nHost.qml`) |
| `/usr/share/rachi/shell/Rachi/Shell/Surfaces/` | the QML module `Rachi.Shell.Surfaces` (`qmldir`, `SurfaceHost.qml`, `BarSurface.qml`): layer-shell surfaces for `Rachi.Ui.Surfaces`; nothing in `shell.qml` uses it yet |
| `/usr/share/rachi/i18n/<locale>/shell.ftl` | the translation catalogs of the shell (`en`, `ru`) from `apps/rachi-shell/i18n`, checked at packaging time by `rachi i18n check` of the same build; `rachi i18n show` reads them |
| `/usr/share/rachi/shell/Rachi/Ui/` | the library `Rachi.Ui` of [qml/Rachi/Ui](../../../../qml/Rachi/Ui): `qmldir` and the QML files beside it, without `testing/` |
| `/usr/share/licenses/rachi-mod-shell-rachi/LICENSE.lucide` | the licence of the icons inside `Rachi/Ui/IconSet.qml` (Lucide: ISC, parts MIT), from [design/icons/lucide](../../../../design/icons/lucide/LICENSE) |
| `/usr/share/rachi/theme/Theme-dark.json`, `Theme-light.json` | the base theme of both schemes, built at packaging time by `rachi theme build` of the same build from [design/tokens](../../../../design/README.md) |

Every file under `shell.qml` and `Rachi/` of `apps/rachi-shell` goes in, at the same relative path, so the modules
sit beside the entry that imports them; `tests/` and the README do not. The shell imports `Rachi.Ui` and fills its
`Theme` from the base theme (`rachi theme show`), so both are in this package: without either the shell does not
start. It then ends with the exit code 78 after naming the missing key, and the unit does not start it again
(`RestartPreventExitStatus=78`). The texts are different: the shell asks `rachi i18n show` for
them, and a missing or broken catalog never stops it (a text is then shown as its id). `Rachi.Ui` lies under the shell's own import path until a second program needs it;
it then moves to a package of its own. `depends=(rachi quickshell)`: `quickshell`
brings Qt 6 (`qt6-declarative`, `qt6-wayland`, `qt6-svg`).

`scripts/build-package.sh` makes it together with `rachi` and `rachi-mod-wm-niri`. Installing it starts nothing: the
package neither enables the module nor the unit. The state without a shell (`none`) is just that: `shell.rachi` never
enabled and `rachi-shell.service` never started; the live image and an adopted system are in it.

## Turning the shell on

Two steps. The installer takes both for the system it installs (its `services` step: the first as
`rachi module enable shell.rachi` in the new system, the second as `systemctl --global enable rachi-shell.service`
for every user); on the live image and an adopted system a user takes them:

1. `rachi module enable shell.rachi` as root puts the module into the system's list. It starts no service
   (no `rachi module` command does).
2. `systemctl --user enable --now rachi-shell.service` as the user starts the shell in the running session and with
   every next one (`WantedBy=rachi-session.target`, which the compositor of the session pulls in).

Whether `rachi module enable` itself should bring the second step with it is not decided: the specification says
only that the module is enabled by `rachi module enable`. The unit runs `quickshell --no-duplicate -p /usr/share/rachi/shell` with
`QML_IMPORT_PATH=/usr/share/rachi/shell` (the modules `Rachi.Shell.*` lie beside the entry, and Qt looks for a module
in its import path), restarts after a failure and stops with the session (`PartOf=graphical-session.target`). It
needs `WAYLAND_DISPLAY` in the environment of the user manager; `niri-session` puts it there.

The manifest declares one capability, `shell.lock`: a shell module without it is refused (ADR-0042 p. 4; finding
`module.manifest_missing_required_cap`). The lock screen itself (`apps/rachi-lock`, `rachi-lock.service`) is in the
`rachi` package and works without the module; what the capability says was seen in a VM (`lock_client_crash`,
`lock_shell_crash`). Every other capability is declared with the code that provides it, proven on a real session.

`scripts/tests/packaging-test.sh` checks the package's lines and what `apps/rachi-shell` would put in it; the VM
scenario `shell_packages_present` checks the installed files on the live image, `shell_none_boots_to_session` the
state without a shell, `shell_rachi_boots_to_session` the two steps above and `install_first_login` the shell of an
installed system coming up at the first login.

## Where it is installed

The live image, the installed system (`install-plan` adds `rachi-mod-shell-rachi` to every desktop installation, since the installer has no shell question and this is the one implementation of the `shell` kind; the package comes from the offline repository that `scripts/iso-build.sh` fills with every own package) and an adopted one (`distributions/arch/adopt/packages.txt`).
