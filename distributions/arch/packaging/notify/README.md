# The notification daemon

`rachi-notifyd.service` is the user unit of `rachi-notifyd` (`tools/rachi-notifyd`, spec 05.1). It goes to
`/usr/lib/systemd/user/` with the `rachi` package, and the program to `/usr/bin/`; both are listed in
[files.toml](../files.toml).

The daemon belongs to the base, not to a shell module: the server of `org.freedesktop.Notifications` and the
history stay with it whichever shell is enabled, and with none (01.7, row `shell.notifications_ui`: without a
shell that draws them notifications are not shown, and are still kept). So the unit is the same for every
shell and hangs on `graphical-session.target`.

The package does not enable the unit (as for every unit of `rachi`), and nothing else does yet:
`systemctl --user enable --now rachi-notifyd` starts it for one user. Until the shell draws notifications,
a session that runs it shows none: the daemon owns the name on the bus, so no other notification daemon
(the temporary `mako`) is started for a notification, and the shell has no toast. What it gives today is the
history (`rachi notify list`) and do not disturb (`rachi notify dnd`, the switch in the controls of the
shell, which is there only while the daemon answers).

There is no activation file for the bus: the spec asks for none, and one would start the daemon in
sessions that did not enable it. While another program has the name the daemon ends with a failure and the
unit starts it again every 5 seconds.

Tests: `tools/rachi/tests/session_units.rs` (lint of the unit and of the lists), the VM scenario
`shell_smoke` of `crates/rachi-vmtest` (the unit started in a live session, a notification sent over the bus
found by `rachi notify list`, do not disturb switched).
