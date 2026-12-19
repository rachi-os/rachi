# The notification daemon

`rachi-notifyd.service` is the user unit of `rachi-notifyd` (`tools/rachi-notifyd`, spec 05.1). It goes to
`/usr/lib/systemd/user/` with the `rachi` package, and the program to `/usr/bin/`; both are listed in
[files.toml](../files.toml).

The daemon belongs to the base, not to a shell module: the server of `org.freedesktop.Notifications` and the
history stay with it whichever shell is enabled, and with none (01.7, row `shell.notifications_ui`: without a
shell that draws them notifications are not shown, and are still kept). So the unit is the same for every
shell and hangs on `rachi-session.target` (wanted by it, `PartOf`/`After` `graphical-session.target`), so only a session of our compositor starts it.

The package does not enable the unit (as for every unit of `rachi`). The shell draws notifications (M9 T63),
so the installer enables it for every user of the system it installs (`systemctl --global enable`, the step
`Services` of `crates/install-plan`), and the live image has it wanted by the session target
(`iso/rachios/airootfs/etc/systemd/user/rachi-session.target.wants`). A session that runs it owns the name
on the bus, so no other notification daemon is started for a notification (the image and the installer ship none). The shell
shows the toasts, the history and do not disturb; `rachi notify list` and `rachi notify dnd` read and switch
the same state.

There is no activation file for the bus: the spec asks for none, and one would start the daemon in
sessions that did not enable it. While another program has the name the daemon ends with a failure and the
unit starts it again every 5 seconds.

Tests: `tools/rachi/tests/session_units.rs` (lint of the unit and of the lists), the VM scenario
`shell_smoke` of `crates/rachi-vmtest` (the unit started in a live session, a notification sent over the bus
found by `rachi notify list`, do not disturb switched).
