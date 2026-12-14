# Files of `rachi-inputd`

| File | Goes to | Does |
|---|---|---|
| `dev.rachios.Input1.conf` | `/usr/share/dbus-1/system.d/` | only root may own the name, anybody may call it |
| `org.rachi.input.policy` | `/usr/share/polkit-1/actions/` | the action `org.rachi.input.configure` (`auth_admin`, never kept) for changing `input.toml` and the consent |

The binary goes to `/usr/bin/rachi-inputd`. **No systemd unit yet**: the daemon serves `input.layout` to one session
user (`--user <uid>`, `rachi-ipc` serves one user per socket), and how a system unit learns that uid is open (see the
README of `tools/rachi-inputd`).
