# The daemon of agentctl

`agentctld.service` is the user unit of `agentctl daemon` (`apps/agentctl`). It goes to `/usr/lib/systemd/user/` with the
`rachi` package, and `agentctl` to `/usr/bin/`; both are listed in [files.toml](../files.toml).

The package does not enable the unit (as for every unit of `rachi`): `systemctl --user enable --now agentctld` or
`systemctl --global enable agentctld` does. The daemon needs a Secret Service for the master key (`gnome-keyring`, a
login session starts it) and `notify-send` (`libnotify`) for its notices: both are optional dependencies of the package.

`agentctl` is its own Cargo workspace, so it is built by its own manifest and `--locked`
(`cargo build --release --locked --manifest-path apps/agentctl/Cargo.toml -p agentctl`); the TLS library
(`aws-lc-sys`) is built from source and needs `cmake` and a C compiler.
