# Files of `rachi-inputd`

| File | Goes to | Does |
|---|---|---|
| `dev.rachios.Input1.conf` | `/usr/share/dbus-1/system.d/` | only root may own the name, anybody may call it |
| `org.rachi.input.policy` | `/usr/share/polkit-1/actions/` | the action `org.rachi.input.configure` (`auth_admin`, never kept) for changing `input.toml` and the consent |

| `rachi-inputd.service` | `/usr/lib/systemd/system/` | the daemon as root, hardened: no network, the one capability `CAP_DAC_READ_SEARCH` and `ProtectHome=read-only` (the gate of plugin rights reads the manifest of a calling plugin in the home of its user, ADR-0066), `ProtectSystem=strict` with `/etc/rachi`, `/var/lib/rachi`, `/run/rachi` writable, only `char-input` and `/dev/uinput` devices |

The binary goes to `/usr/bin/rachi-inputd`. The unit is **not enabled** by the package (no preset): the hub runs
`systemctl enable --now rachi-inputd.service` when the user gives the consent; until `SetConsent(true)` the daemon
opens no device. `input.layout` is served to any local user (read-only), so the unit needs no uid.
