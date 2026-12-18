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
| `apps/niri/` | `rachi-mod-wm-niri` | the session configuration of niri (spec 08.1, ADR-0068). `config.template.kdl` is what `~/.config/niri/config.kdl` is a copy of: it includes the generated `rachi-wm.kdl` (what `rachi wm generate` makes from `wm.toml` and `layouts.toml`: the binds, the touchpad, gaps and borders; required), then the user's `../rachi/niri/user.kdl` (optional, the escape file), so what comes later wins. There is no hand-written base: the default binds are data of the `rachi` program. `meta.toml` is the layer's meta. Both files are GPL-3.0-or-later like the package that ships them. `scripts/tests/niri-config-test.sh` checks the template and a file generated in a temporary home and, where niri is at hand, has `niri validate` read them |

A bind runs only a program the image has (`fuzzel`, `alacritty`, `wpctl` of `wireplumber`, our `rachi`); the test above holds the base to that.
