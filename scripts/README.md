# scripts

Shell and Python helpers of the repository: the push gate (`push.sh`), the VM test runners
(`vmtest*.sh`, `vm.sh`), fixtures (`*-fixtures.sh`), the release and image builders, and the
public bootstrap `adopt.sh`. Each script starts with a comment that says what it does.

## adopt.sh

The one-line bootstrap of `rachi adopt` (turn an installed Arch system, or CachyOS later, into
RachiOS in place). POSIX `sh`, meant to be piped:

    curl -fsSL <address>/adopt.sh | sh -s -- --repo <url> --fingerprint <fingerprint>

The repository address is not fixed yet, so it is an argument; without `--repo` the script exits
with a usage message. It does four things in order and nothing else:

1. adds the signed repository and its key, after the fingerprint of the downloaded key equals
   `--fingerprint` and the person confirms it;
2. installs the package `rachi` (`pacman -Syu --needed rachi`);
3. runs `rachi adopt --dry-run`;
4. asks whether to continue and on yes runs `rachi adopt`.

Flags: `--yes` asks nothing (VMs, agents; the fingerprint must still match), `--dry-run-only`
stops after step 3, `--key-url <url>` (default: `<repo without a trailing /$arch>/rachi.gpg`).
Questions are read from `/dev/tty`, also through a pipe; without a terminal and without `--yes`
it refuses. It checks, before changing anything, that `/etc/os-release` is Arch (the refusals for
other systems use the words of `rachi adopt`) and that `pacman` exists. It runs `pacman`,
`pacman-key` and the writes to `/etc` through `sudo` when not root and says so.

| Exit | Meaning |
|---|---|
| 0 | done |
| 1 | refused or declined |
| 2 | usage |
| 3 | unsupported system |
| 4 | network, or the key does not match the fingerprint |

The same path by hand (as root, or with `sudo`):

1. Download the key and compare its fingerprint with the published one:
   `curl -fsSL <repo>/rachi.gpg -o rachi.gpg && gpg --show-keys --fingerprint rachi.gpg`.
2. Write `/etc/pacman.d/rachi-repository.conf`:

       [rachi]
       SigLevel = Required DatabaseOptional
       Server = <repo>

   and add the line `Include = /etc/pacman.d/rachi-repository.conf` to `/etc/pacman.conf`.
3. `pacman-key --add rachi.gpg` and `pacman-key --lsign-key <fingerprint>`.
4. `pacman -Syu --needed rachi`.
5. `rachi adopt --dry-run`, read the plan, then `rachi adopt`. `rachi adopt --undo` goes back.

The repository file and the include line stay after an undo: they are the system's package
source, not part of the adoption record.

## lib/isolate.sh

Sourced by every script here that starts a Qt program or a compositor (`qmltest.sh`, `design-export.sh`,
`qt-versions.sh`, the two bar tests): `isolated_env <dir>` fills the array `isolated`, an `env -i` with a home
and a runtime directory under `<dir>`, both D-Bus addresses and the accessibility bus pointing at nothing,
`NO_AT_BRIDGE` and no portal, and only the variables that say where programs, libraries, fonts and QML
modules are. So a run cannot start or reach a service of the machine's session, whatever environment it was
called from. The Rust side is [tests/support](../tests/support/README.md); the guard that reads both is
`cargo test -p rachi-dev --test host_isolation`.

## Tests

`scripts/tests/run.sh` (also `mise run scripts`, part of `mise run check` and `push.sh`) runs
`shellcheck` when it is installed and `scripts/tests/adopt-sh-test.sh`. The test runs `adopt.sh`
against a fake root with fake `pacman`, `pacman-key`, `sudo`, `curl`, `gpg`, `id` and `rachi`: it
touches nothing on the machine. It covers the refusals, the fingerprint mismatch (no change made),
`--yes` without a terminal, the refusal without a terminal, the questions answered from a file
and the order of the calls. The VM scenarios do not run `adopt.sh`: the repository image of the
adopt fixtures is unsigned and has no key.

`run.sh` also runs `scripts/tests/niri-config-test.sh`: the session configuration of niri in
`dotfiles/apps/niri` (spec 08.1, ADR-0068). It builds `rachi` once (`cargo build -p rachi`) and puts it first on
the `PATH` of everything it runs, with a temporary `HOME` and `XDG_CONFIG_HOME`. The template holds the two
includes in order by relative paths; the file `rachi wm generate` makes in an empty home carries the touchpad and
hotkey-overlay settings of the old base, starts no program, runs no shell line, binds no key twice, binds the
keys of the session and the four layout chords, and runs only programs the list of the live image brings. The
program of the user unit (`rachi-niri-config`) is run for real on temporary homes: an empty home gets the link,
the copy and the generated file, a second run writes nothing, a broken `wm.toml` gives the file of the defaults
and a non-zero exit, a home that has a configuration keeps its own, a dangling link is not written through,
`XDG_CONFIG_HOME` is honoured, a template that belongs to another user becomes a file of the user's own, and
without a template the program fails and leaves nothing. With niri at hand (`$RACHI_NIRI`, else `niri` on the
`PATH`) the configuration is laid out as in a home and `niri validate` reads it: with the generated file, with a
user file that binds a key again, refused with a wrong user file or without the generated file. Without niri
that part is skipped and says so; the VM scenario `session_binds` validates on the image.

`run.sh` also runs `scripts/tests/bar-surface-test.sh`: the bar surface of the shell
(`Rachi.Ui.Surfaces.bar` through the adapter of `apps/rachi-shell`) on a real layer-shell, in a
headless sway the test starts itself with its own `HOME` and `XDG_RUNTIME_DIR` in a temporary
directory. Without sway or quickshell it prints a skip.

And `scripts/tests/bar-shell-test.sh`, in a compositor of the same kind: the bar of the shell itself
(`Rachi.Shell.Bar`) on two outputs over fixed data, an output plugged in and unplugged, the three
shapes, both edges and the sizes, the modules in the order `rachi bar module` arranged with two taken off
(small islands, the strip, the one island; and through `shell.qml` with the override of one monitor),
sources taken away one by one, an island of the bar opened and
closed on its own surface with the reserved zone unchanged (D-007), and then
`apps/rachi-shell/shell.qml` with a stand-in `rachi`. A headless compositor has no pointer and no
keyboard, so `scripts/tests/virtual-input.py` gives it one of each (the Wayland wire protocol in
plain python3, no library) and the test presses the islands, the window of a program beside an open
island, and Escape, on the real surfaces: the end island with its sections over fixed data (a
switch and a level ask their source and the island stays, a round button swaps the section; with the end island taken
away, the round buttons of the centre lead to its sections, then to its own timer, with music under the island;
with the setting "one central island" the bar is one capsule, the zone is the same, a press where a side
island stood opens nothing and every section is reached from the one island, in place;
the notifications (T63) over a stand-in list: through the centre one on the face for its time, three in a row
in order, a low one that does not pop, one with actions and a critical one under do not disturb opening the
centre into their card (an action and the close button pressed there), the history of the bell island in both
schemes, the bell island opening into the stack, the cards under the bar; the zone never changes;
the section "system" runs its command only while it is open: the test counts the processes of a stand-in
`rachi sys watch` before, while and after; the
button in the middle of the music section asks the player, Start starts the timer, and the closed centre then shows
the time left, which goes on), and
`shell.qml` itself, where no service is in reach, the end island is not on the bar and the central
island opens its own music section (counted in the shell's own requests to the compositor,
`WAYLAND_DEBUG`, since sway lists no layer surfaces). Both D-Bus addresses and the PipeWire socket point into its temporary
directory, so no service of the machine is asked. `RACHI_BAR_PICTURES=<dir>` writes a picture of
each case there when `grim` is installed. Without sway, quickshell or python3 it prints a skip.

## design-export.sh

`scripts/design-export.sh` (`mise run design:export`) writes the review snapshots of the gallery
pages to `design/exports/<Component>/<id>.png`, offscreen with the software renderer. The pictures are
not kept by the repository. `scripts/qmltest.sh` draws the same list and writes nothing.
