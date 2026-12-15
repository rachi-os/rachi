# Files of the lock screen

| File | Goes to | Does |
|---|---|---|
| `rachi-lock` | `/etc/pam.d/` | the PAM service `rachi-lock`: the stack that `rachi-lock-auth` runs for the user of the lock |
| `rachi-lock.service` | `/usr/lib/systemd/user/` | the lock: `quickshell -p /usr/share/rachi/lock`, `Restart=always`; started by `rachi lock`, **not enabled** by the package |
| `rachi-idle.service` | `/usr/lib/systemd/user/` | `swayidle -w`: idle 300 s → `rachi lock`, 330 s → `niri msg action power-off-monitors` (`resume` → `power-on-monitors`), `before-sleep` and logind `Lock` → `rachi lock`; `Restart=on-failure`, `PartOf`/`After` `graphical-session.target` |
| `shell.qml`, `LockHost.qml` (from `apps/rachi-lock`) | `/usr/share/rachi/lock/` | the placeholder screen |

The programs `rachi-lock-auth` and `rachi-lock-bridge` go to `/usr/bin`; `quickshell` is an optional dependency of the package.
The unit has `RestrictAddressFamilies=AF_UNIX` and no `NoNewPrivileges`: `pam_unix` runs the setuid helper `unix_chkpwd` for a user who is not root. The unit needs `WAYLAND_DISPLAY` in the environment of the user manager. The file is a configuration file of the package (the owner
may edit it; a package update keeps the edit). Why the auth stack is not `include system-auth`, and which values
are still only proposed (owner 9), is in `tools/rachi-lock-auth/README.md`.

## The idle unit

`rachi-idle.service` is part of `rachi-desktop` (22.1) and **not enabled** by the package (as for every user unit
of `rachi`): `systemctl --user enable --now rachi-idle` or `systemctl --global enable rachi-idle` does; the session
setup of `rachi-desktop` is to do it once it exists. `swayidle` is an optional dependency of the `rachi` package.
The utility is named in this one unit file (owner 7, recommendation: `swayidle` now, `rachi-idled` after v1.0); swapping it
changes `ExecStart` only, because every event ends in `rachi lock`. `-w` makes `swayidle` wait for the command, so
`before-sleep` holds the sleep until the lock says `locked`. The numbers 300 and 330 are defaults: the power settings
(14) do not exist yet; they will come from the key `idle.lock_seconds` of `/etc/rachi/power.toml` (to be named there).
`niri msg` needs `NIRI_SOCKET` in the environment of the user manager. Tests: `tools/rachi/tests/idle_unit.rs` (lint),
`tools/rachi/tests/idle.rs` (the before-sleep command against the fake lock and fake logind).
