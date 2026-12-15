# Files of the lock screen

| File | Goes to | Does |
|---|---|---|
| `rachi-lock` | `/etc/pam.d/` | the PAM service `rachi-lock`: the stack that `rachi-lock-auth` runs for the user of the lock |
| `rachi-lock.service` | `/usr/lib/systemd/user/` | the lock: `quickshell -p /usr/share/rachi/lock`, `Restart=always`; started by `rachi lock`, **not enabled** by the package |
| `rachi-idle.service` | `/usr/lib/systemd/user/` | `rachi-idled`: idle times from `~/.config/rachi/power.toml` → `rachi lock`, screens off, suspend; the lock before sleep and on the logind `Lock` signal; `Restart=on-failure`, `PartOf`/`After` `graphical-session.target` |
| `shell.qml`, `LockHost.qml` (from `apps/rachi-lock`) | `/usr/share/rachi/lock/` | the placeholder screen |

The programs `rachi-lock-auth` and `rachi-lock-bridge` go to `/usr/bin`; `quickshell` is an optional dependency of the package.
The unit of the lock has no sandbox setting: `pam_unix` runs the setuid helper `unix_chkpwd` for a user who is not root, and in a unit of the user every setting that needs a system call filter (`RestrictAddressFamilies`, `LockPersonality`, `RestrictRealtime`, `SystemCallArchitectures`) turns `NoNewPrivileges` on by itself, under which the helper refuses every password (seen in the VM: the right password did not unlock). The unit needs `WAYLAND_DISPLAY` in the environment of the user manager. The file is a configuration file of the package (the owner
may edit it; a package update keeps the edit). Why the auth stack is not `include system-auth`, and which values
are still only proposed (owner 9), is in `tools/rachi-lock-auth/README.md`.

## The idle unit

`rachi-idle.service` is part of `rachi-desktop` (22.1) and **not enabled** by the package (as for every user unit
of `rachi`): `systemctl --user enable --now rachi-idle` or `systemctl --global enable rachi-idle` does; the session
setup of `rachi-desktop` is to do it once it exists. It runs `rachi-idled` (`tools/rachi-idled`), which replaces
`swayidle`; `upower` is an optional dependency of the `rachi` package (the power source; without it mains is assumed).
The daemon needs `WAYLAND_DISPLAY` and `NIRI_SOCKET` in the environment of the user manager (the screens go through
`niri msg action power-off-monitors`/`power-on-monitors`). Tests: `tools/rachi/tests/idle_unit.rs` (lint),
`tools/rachi/tests/idle.rs` (the sleep sequence against the real `rachi lock`, the fake lock and fake logind).
