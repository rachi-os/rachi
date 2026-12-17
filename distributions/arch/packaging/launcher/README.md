# The launcher daemon

`rachi-launcherd.service` is the user unit of `rachi-launcherd` (`tools/rachi-launcherd`, spec 05.1). It goes
to `/usr/lib/systemd/user/` with the `rachi` package, and the program to `/usr/bin/`; both are listed in
[files.toml](../files.toml).

The daemon belongs to the base, not to a shell module: search and ranking stay with it whichever shell is
enabled (01.7, row `shell.launcher_ui`: without that capability the window of the launcher is hidden; the
daemon is not part of it). So the unit is the same for every shell and hangs on `graphical-session.target`.

The package does not enable the unit (as for every unit of `rachi`), and nothing else does yet:
`systemctl --user enable --now rachi-launcherd` starts it for one user. Nothing shows its rows yet: the
shell has no launcher window.

Tests: `tools/rachi/tests/session_units.rs` (lint of the unit and of the lists), the VM scenario
`shell_smoke` of `crates/rachi-vmtest` (the unit started in a live session, its socket there).
