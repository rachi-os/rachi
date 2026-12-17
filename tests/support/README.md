# tests/support

Code shared by the tests of several packages, included by path (`#[path = ".../tests/support/<file>.rs"]`):
the workspaces of this repository share the file, not a crate.

| File | What it is |
|---|---|
| `isolation.rs` | What every test that starts a D-Bus daemon or a Qt program uses, so that no test can start or reach a service of the machine it runs on. `Bus`: a `dbus-daemon` whose configuration names no service directory (it can start nothing by name), with its socket in a directory of its own and an empty environment; `Bus::with_services(dir)` for a test that needs activation from its own service files. `isolate(command, home)`: nothing inherited but a short list (`KEPT`), a home and a runtime directory of the test, both buses and the accessibility bus at an address where nothing listens, `NO_AT_BRIDGE`, no portal, the offscreen platform. `quickshell_present()`: whether Quickshell answers, asked the same way. `Scratch`: a temporary directory that goes with its owner |

The same for scripts is `scripts/lib/isolate.sh` (`isolated_env <dir>` fills the array `isolated`, an `env -i`
with the same list).

Why: a private bus started with the system's session configuration starts the machine's desktop services
(portals, the accessibility bus) when a client asks for one by name, and a Qt program asks; with the user's
own environment those services then work on the user's real session.

## Check

`cargo test -p rachi-dev --test host_isolation` reads every test and script and fails when one starts
`dbus-daemon`, Quickshell, `qmltestrunner` or a compositor any other way. It starts nothing itself.
