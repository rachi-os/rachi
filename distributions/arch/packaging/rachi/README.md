# The `rachi` package

One package (the niri module is [its own](../rachi-mod-wm-niri/README.md): GPL) with every program and file of RachiOS an installed system needs. The live image carries
it in its offline repository and the installer puts it on the disk.

| File | What it is |
|---|---|
| `PKGBUILD` | puts the programs and files of [files.toml](../files.toml) in their places; builds nothing |

`scripts/build-package.sh <programs-dir> <out-dir>` runs it: the programs are built before, so that the
package and the VM scenarios use the same ones. A new program or file is a new table in `files.toml`.
`agentctl` is an own Cargo workspace (`apps/agentctl`): built by its manifest, with `CARGO_TARGET_DIR` the same as the
rest, and it needs `cmake` and a C compiler (see [agentctl](../agentctl/README.md)).

Units are not enabled by the package: the installer does that, for a machine that has the package and
was not set up by it must not start counting its starts.

## Check

```
cargo build --release -p rachi -p rachi-snapboot -p rachi-pkgd -p rachi-inputd -p rachi-lock-auth -p rachi-lock-bridge \
    -p rachi-pkg-backend-flatpak -p rachi-pkg-backend-mise -p rachi-pkg-backend-oci \
    -p rachi-niri-bridge
cargo build --release --locked --manifest-path apps/agentctl/Cargo.toml -p agentctl
scripts/build-package.sh "$CARGO_TARGET_DIR/release" /tmp/packages
pacman -Qlp /tmp/packages/rachi-*.pkg.tar.zst   # rachi and rachi-mod-wm-niri
```

The package is not signed yet and is in no repository on the network.
