# Files of the lock screen

| File | Goes to | Does |
|---|---|---|
| `rachi-lock` | `/etc/pam.d/` | the PAM service `rachi-lock`: the stack that `rachi-lock-auth` runs for the user of the lock |
| `rachi-lock.service` | `/usr/lib/systemd/user/` | the lock: `quickshell -p /usr/share/rachi/lock`, `Restart=always`; started by `rachi lock`, **not enabled** by the package |
| `rachi-idle.service` | `/usr/lib/systemd/user/` | `rachi-idled`: idle times from `~/.config/rachi/power.toml` → `rachi lock`, screens off, suspend; the lock before sleep and on the logind `Lock` signal; `Restart=on-failure`, `PartOf`/`After` `graphical-session.target`, `WantedBy=rachi-session.target` |
| `logind-rachi-lock.conf` | `/usr/lib/systemd/logind.conf.d/50-rachi-lock.conf` | `InhibitDelayMaxSec=15`: logind waits for the lock before sleep longer than `rachi lock` waits for the confirmation of a started lock (10 s); with logind's own 5 s a slow lock is overtaken and the machine sleeps open. A lock that needs more than 15 s (a unit that is slow to start) is still overtaken, and then logind and `rachi-idled` say so in the journal. logind reads it when it starts or is told to read its configuration again (`systemctl kill -s HUP systemd-logind`); the package runs nothing at installation, so after an update that first brings the file the value holds from the next boot |
| `shell.qml`, `LockHost.qml` (from `apps/rachi-lock`) | `/usr/share/rachi/lock/` | the placeholder screen |

The programs `rachi-lock-auth` and `rachi-lock-bridge` go to `/usr/bin`; `quickshell` is an optional dependency of the package.
The unit of the lock has no sandbox setting: `pam_unix` runs the setuid helper `unix_chkpwd` for a user who is not root, and in a unit of the user every setting that needs a system call filter (`RestrictAddressFamilies`, `LockPersonality`, `RestrictRealtime`, `SystemCallArchitectures`) turns `NoNewPrivileges` on by itself, under which the helper refuses every password (seen in the VM: the right password did not unlock). The unit needs `WAYLAND_DISPLAY` in the environment of the user manager. The file is a configuration file of the package (the owner
may edit it; a package update keeps the edit). Why the auth stack is not `include system-auth`, and which values
are still only proposed (owner 9), is in `tools/rachi-lock-auth/README.md`.

## The idle unit

`rachi-idle.service` is part of `rachi-desktop` (22.1) and **not enabled** by the package (as for every user unit
of `rachi`). The installer enables it for every user of the system it installs (`systemctl --global enable`, the
step `services` of `crates/install-plan`). The live image does not: its user has no password, so a screen locked by
idle time could not be opened. An adopted system does not either: there the user does it with
`systemctl --user enable --now rachi-idle`. It runs `rachi-idled` (`tools/rachi-idled`); `upower` is an optional dependency of the `rachi` package (the power source; without it mains is assumed).
The daemon needs `WAYLAND_DISPLAY` and `NIRI_SOCKET` in the environment of the user manager (the screens go through
`niri msg action power-off-monitors`/`power-on-monitors`). Tests: `tools/rachi/tests/idle_unit.rs` (lint),
`tools/rachi/tests/idle.rs` (the sleep sequence against the real `rachi lock`, the fake lock and fake logind).
