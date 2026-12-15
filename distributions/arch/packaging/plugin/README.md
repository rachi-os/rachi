# The unit of plugin services

| File | Goes to | Does |
|---|---|---|
| `rachi-plugin@.service` | `/usr/lib/systemd/user/` | the template: instance `rachi-plugin@<id>.service` runs the service of plugin `<id>` |

The instance name is the plugin id and the unit name is the identity the privileged side reads from
`/proc/<pid>/cgroup` (`rachi_plugin::identity`). **Nothing is started or enabled by the package or by
`rachi plugin install`**: `rachi plugin enable <id>` does `systemctl --user enable --now rachi-plugin@<id>.service`
(after the checks, before the id is recorded), `rachi plugin disable <id>` does `disable --now`. A plugin
without a service (`services` empty) gets no instance. The `[Install]` section only makes the enabled instance
start with `graphical-session.target`; it does not need a shell, so a service-only plugin runs when the kind
`shell` has no implementation (05.3).

`ExecStart` is `rachi plugin run-service %i`, never a path from a manifest. The command finds the plugin by its
receipt (the user's place first, then the system's), requires it enabled, takes the one `services` entry
(`unit: "user"`), places the file under `service/` (a bare name `x` is `service/x`; an absolute path, `..`, a
file the receipt does not list, a symlink out of `service/` or a file without the execute bit is refused) and
replaces itself with it, so the process in the cgroup is the plugin's.

Restart: systemd, `Restart=on-failure`, `RestartSec=2`, at most 5 starts in 60 s (`StartLimit*`), then the unit
stays `failed`. No process of the host supervises it: the host may be absent (`shell` none) and a second
supervisor would race with systemd. Hardening: no new privileges, read-only system and home, private `/tmp`, kernel
and cgroup tunables read-only, `AF_UNIX` only (rachi-ipc and the system bus), no namespaces, native syscalls. The
plugin's own data directory is not writable yet: it comes with the data-directory rule of 05.4; the private
`/tmp` is the one place a service can write.

The runtime directory of the user is replaced by an empty read-only one with `rachi/` (the sockets of our
daemons) bound into it: `TemporaryFileSystem=%t:ro`, `BindReadOnlyPaths=-%t/rachi`. Without that a plugin
service reached the user's service manager and the session bus and had any program run outside its unit
(`systemd-run --user`), where no gate takes it for a plugin and the home directory is writable, and it reached
the socket of the compositor, which asks nobody. So a plugin service has no session bus, no Wayland display and
no PipeWire: it talks to our daemons over rachi-ipc and to the system bus (05.3). `rachi/` must exist when the
service starts (a daemon of the session makes it); a service started before it sees no socket until it is
restarted. All of this needs user namespaces for the user's manager; the VM scenario `plugin_permission_denied`
reads the profile in the running process.

Tests: `crates/rachi-plugin/tests/service_unit.rs` (lint, restart model), `tools/rachi/tests/plugin_service.rs`.
