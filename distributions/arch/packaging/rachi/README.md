# The `rachi` package

One package (the niri module is [its own](../rachi-mod-wm-niri/README.md): GPL) with every program and file of RachiOS an installed system needs. The live image has
it installed (`scripts/iso-build.sh --packages`, so the lock can be tried on the live session) and carries it in its
offline repository, from which the installer puts it on the disk.

| File | What it is |
|---|---|
| `PKGBUILD` | puts the programs and files of [files.toml](../files.toml) in their places; builds nothing |

`scripts/build-package.sh <programs-dir> <out-dir>` runs it: the programs are built before, so that the
package and the VM scenarios use the same ones. A new program or file is a new table in `files.toml`.
`agentctl` is an own Cargo workspace (`apps/agentctl`): built by its manifest, with `CARGO_TARGET_DIR` the same as the
rest, and it needs `cmake` and a C compiler (see [agentctl](../agentctl/README.md)).

`rachi-session.target` and `rachi-session-env.service` (user units) are the session of RachiOS: the units of ours that belong
to a graphical session (`rachi-shell`, `rachi-notifyd`, `rachi-idle`, `rachi-launcherd`, `agentctld`, `rachi-plugin@`)
hang on that target and not on `graphical-session.target`. The package of a compositor module links the target into
the compositor's service (`rachi-mod-wm-niri`: `niri.service.wants/`), so a session of another desktop starts none of
them. While the target is active `rachi-session-env.service` keeps `RACHI_SESSION=1` in the user manager.

Units are not enabled by the package: the installer does that, for a machine that has the package and
was not set up by it must not start counting its starts.

## Check

```
cargo build --release -p rachi -p rachi-snapboot -p rachi-pkgd -p rachi-inputd -p rachi-lock-auth -p rachi-lock-bridge -p rachi-idled -p rachi-notifyd -p rachi-launcherd \
    -p rachi-pkg-backend-flatpak -p rachi-pkg-backend-mise -p rachi-pkg-backend-oci \
    -p rachi-niri-bridge
cargo build --release --locked --manifest-path apps/agentctl/Cargo.toml -p agentctl
scripts/build-package.sh "$CARGO_TARGET_DIR/release" /tmp/packages
pacman -Qlp /tmp/packages/rachi-*.pkg.tar.zst   # rachi, rachi-mod-wm-niri and rachi-mod-shell-rachi
```

The package is not signed yet and is in no repository on the network.
