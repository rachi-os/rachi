# The `rachi-mod-wm-niri` package

The niri module apart from the `rachi` package: `rachi-niri-bridge` is GPL-3.0-or-later (ADR-0062), the `rachi`
package is MIT and Apache-2.0 with one licence list, so the bridge cannot be in it. The package also ships the
session configuration of niri (spec 08.1), under the same licence.

| Where it goes | What it is |
|---|---|
| `/usr/bin/rachi-niri-bridge` | the bridge program |
| `/usr/share/rachi/modules/wm/niri.toml` | the manifest ([modules](../modules/README.md)) |
| `/usr/share/licenses/rachi-mod-wm-niri/LICENSE` | the GPL text of `tools/rachi-niri-bridge/LICENSE` |
| `/usr/share/rachi/defaults/niri/config.template.kdl`, `meta.toml` | the defaults layer of niri, from [dotfiles/apps/niri](../../../../dotfiles/README.md): the template of the user's `config.kdl` (there is no hand-written base, ADR-0068) |
| `/usr/lib/rachi/rachi-niri-config` | the program that lays the configuration into a home, a few lines of `sh` |
| `/usr/lib/systemd/user/rachi-niri-config.service` | the user unit that runs it, linked into `niri.service.wants/` |
| `/usr/lib/systemd/user/niri.service.wants/rachi-session.target` | the link to the session target of the `rachi` package: only a session of niri pulls our units in (ADR-0069) |

## The session configuration

niri reads `~/.config/niri/config.kdl`. Nobody writes that file but the user unit `rachi-niri-config.service`,
and it writes only what is missing. niri wants the unit (the link in `niri.service.wants/`) and the unit is
ordered before `niri.service`, so in every session of the user manager it has run before niri reads anything;
no installer step, no module command and no first-run program is involved, and a user made later gets the same.
The unit runs `rachi-niri-config`, which makes two things under the configuration directory of the user
(`$XDG_CONFIG_HOME`, else `~/.config`) only where there is nothing, a dangling link counted as something, and then
generates the binds:

| What | Makes | Never |
|---|---|---|
| `rachi/defaults` | the link to `/usr/share/rachi/defaults`, the one absolute path of the layers (`$RACHI_DEFAULTS_DIR` names another, for dev mode and tests) | replaces a link or a file that is there (dev mode turns the link to the repository; it stays turned) |
| `niri/config.kdl` | a copy of `config.template.kdl`, as a new file of the user's own | replaces a file that is there: a configuration of the user's own stays, and then nothing of ours is included until the user includes it |

The copy carries nothing of the packaged file but its content (`cp --no-preserve=all`). The first version ran
`systemd-tmpfiles --user` with a `C` line: that copies the owner too, the packaged template belongs to root, so
for a user it made the file and then failed with "Operation not permitted" (exit 73), and the unit failed in
every first session. `tmpfiles.d` has no way to name "the user who runs it" as the owner, hence the program.

The third step runs at every login: `rachi wm generate` writes `niri/rachi-wm.kdl` from `wm.toml` (the defaults
of the program when the user has none), and where `niri` is installed, `niri validate -c` reads that one file.
If either fails, the program runs `rachi wm generate --defaults` (the user's `wm.toml` is not read) and exits
non-zero: the unit shows the failure and the session still has the default binds. A second run with the same
`wm.toml` rewrites nothing.

The copy only includes: `rachi-wm.kdl` (required: what `rachi-wm` generates from `wm.toml` and `layouts.toml`; without it
niri shows an error and falls back to its own built-in configuration instead of staying silently without binds),
then `../rachi/niri/user.kdl` (the user's escape file, optional, written by no program). The copy never has to
change: the binds are data of `wm.toml`, changed with `rachi keys` and written again at login. The generated file
starts no program: a session without a shell has no bar (spec 01.7), and what a session runs besides the
compositor is a user unit. A home with a copy of the earlier template (which included a base) keeps it and is
left without the base (spec 08.1, open question 4).

Where it is installed: the live image, the installed system (`install-plan` adds `rachi-mod-wm-<compositor>` for each compositor of the answers, from the offline repository that `scripts/iso-build.sh` fills with every own package) and an adopted one (`distributions/arch/adopt/packages.txt`).

`depends=(rachi niri)`. `scripts/build-package.sh` makes it together with `rachi`; `files.toml` does not list the
bridge, so the VM scenarios that place the `rachi` files do not either. `scripts/tests/packaging-test.sh` checks
the files, the licence line and that `rachi` has no bridge; `scripts/tests/niri-config-test.sh` checks the
configuration itself, runs the program on temporary homes (empty, laid already, with a wrong `wm.toml`, with a file and a link of the
user's own, with a dangling link, with `XDG_CONFIG_HOME` set, with a template that belongs to another user,
with no template) and has `niri validate` read the result where niri is at hand.
