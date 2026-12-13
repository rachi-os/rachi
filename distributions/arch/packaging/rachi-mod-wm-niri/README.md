# The `rachi-mod-wm-niri` package

The niri module apart from the `rachi` package: `rachi-niri-bridge` is GPL-3.0-or-later (ADR-0062), the `rachi`
package is MIT and Apache-2.0 with one licence list, so the bridge cannot be in it.

| Where it goes | What it is |
|---|---|
| `/usr/bin/rachi-niri-bridge` | the bridge program |
| `/usr/share/rachi/modules/wm/niri.toml` | the manifest ([modules](../modules/README.md)) |
| `/usr/share/licenses/rachi-mod-wm-niri/LICENSE` | the GPL text of `tools/rachi-niri-bridge/LICENSE` |

`depends=(rachi niri)`. `scripts/build-package.sh` makes it together with `rachi`; `files.toml` does not list the
bridge, so the VM scenarios that place the `rachi` files do not either. `scripts/tests/packaging-test.sh` checks
the files, the licence line and that `rachi` has no bridge.
