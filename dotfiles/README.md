# dotfiles — the defaults layer

The `apps/` directory is the source of the defaults layer. The package of each application (today `rachi-mod-wm-niri` for `apps/niri`) lays its contents out into the system defaults directory, while dev mode points the `~/.config/rachi/defaults` symlink straight at it. The tree under the symlink is the same either way, so relative includes in configuration files work both in an installed system and in the repository.

```
dotfiles/
  README.md        housekeeping; not shipped in the package
  apps/<app>/      the application's configuration and meta.toml
```

Rules:

- Only what the package ships goes into `apps/`. Housekeeping files live alongside it, outside `apps/`.
- `<app>` is the application identifier; where the application has its own directory under `~/.config/`, the names match.
- Every application directory contains a `meta.toml`: the identifier and the format version of the user layer.
- Links between files are always relative, resolved from the file that refers to them: includes, imports, `require`, schema references. Absolute paths are forbidden.
- Defaults are never edited on a user's machine. Edits live in `~/.config/rachi/<app>/` and survive a package update.

## What is here

| Directory | Shipped by | What |
|---|---|---|
| `apps/niri/` | `rachi-mod-wm-niri` | the session configuration of niri (spec 08.1). `base.kdl` is the lowest layer: touchpad defaults, no program started, the binds of the session (launcher, terminal, lock, windows, workspaces 1 to 10, monitors, screenshots, sound keys). `config.template.kdl` is what `~/.config/niri/config.kdl` is a copy of: it includes `../rachi/defaults/niri/base.kdl`, then the generated `rachi-wm.kdl`, then the user's `../rachi/niri/user.kdl` (both optional), so what comes later wins. Both are GPL-3.0-or-later like the package that ships them. `scripts/tests/niri-config-test.sh` checks them and, where niri is at hand, has `niri validate` read them |

A bind runs only a program the image has (`fuzzel`, `alacritty`, `wpctl` of `wireplumber`, our `rachi`); the test above holds the base to that.
