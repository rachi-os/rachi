# Manifests of the modules

What tells `rachi module` that a backend is installed. A manifest goes to `/usr/share/rachi/modules/<kind>/<id>.toml`;
the format is described in [rachi-module](../../../../crates/rachi-module/README.md).

| File | Module | Its program |
|---|---|---|
| `pkg/flatpak.toml` | Flatpak applications of the user | `/usr/bin/rachi-pkg-backend-flatpak` |
| `pkg/mise.toml` | tools of the user, managed by `mise` | `/usr/bin/rachi-pkg-backend-mise` |
| `pkg/oci.toml` | containers as services of the user | `/usr/bin/rachi-pkg-backend-oci` |
| `wm/niri.toml` | the niri window manager, through the bridge | `/usr/bin/rachi-niri-bridge` (GPL, see below) |
| `shell/rachi.toml` | the desktop shell; declares `shell.lock`, the capability a shell must have to be enabled ([package](../rachi-mod-shell-rachi/README.md)) | none: QML in `/usr/share/rachi/shell`, run by `quickshell` from the unit `rachi-shell.service` of the same package |

None of them is enabled by being installed: `rachi module enable pkg.flatpak` does that, for one user. `pacman` is no
module: the package daemon always has it. The backends for `distrobox` and the AUR have no manifest until they work.

`wm/niri.toml` and `shell/rachi.toml` are in packages of their own, the `pkg/` ones in `rachi`; the VM scenarios of the packages (`crates/rachi-vmtest/tests/pkg.rs`) also copy
those into the guest. `cargo test -p rachi-module --test shipped` checks that each one is sound and lies under its own name.

`wm/niri.toml` is in the package `rachi-mod-wm-niri` ([README](../rachi-mod-wm-niri/README.md)), not in `rachi`: its
program `rachi-niri-bridge` is GPL-3.0-or-later (ADR-0062) and the `rachi` package is MIT and Apache-2.0 with one
licence list. Its caps are tested equal to `rachi_wm::bridge::CAPS` (`cargo test -p rachi-wm --test niri_manifest`).
