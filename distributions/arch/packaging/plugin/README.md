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
and cgroup tunables read-only, `AF_UNIX` only (rachi-ipc and the buses), no namespaces, native syscalls. The
plugin's own data directory is not writable yet: it comes with the data-directory rule of 05.4.

Tests: `crates/rachi-plugin/tests/service_unit.rs` (lint, restart model), `tools/rachi/tests/plugin_service.rs`.
