# Files of the lock screen

| File | Goes to | Does |
|---|---|---|
| `rachi-lock` | `/etc/pam.d/` | the PAM service `rachi-lock`: the stack that `rachi-lock-auth` runs for the user of the lock |
| `rachi-lock.service` | `/usr/lib/systemd/user/` | the lock: `quickshell -p /usr/share/rachi/lock`, `Restart=always`; started by `rachi lock`, **not enabled** by the package |
| `shell.qml`, `LockHost.qml` (from `apps/rachi-lock`) | `/usr/share/rachi/lock/` | the placeholder screen |

The programs `rachi-lock-auth` and `rachi-lock-bridge` go to `/usr/bin`; `quickshell` is an optional dependency of the package.
The unit has `RestrictAddressFamilies=AF_UNIX` and no `NoNewPrivileges`: `pam_unix` runs the setuid helper `unix_chkpwd` for a user who is not root. The unit needs `WAYLAND_DISPLAY` in the environment of the user manager. The file is a configuration file of the package (the owner
may edit it; a package update keeps the edit). Why the auth stack is not `include system-auth`, and which values
are still only proposed (owner 9), is in `tools/rachi-lock-auth/README.md`.
