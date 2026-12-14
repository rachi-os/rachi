# The `rachi-mod-shell-rachi` package

The module `shell.rachi`: the desktop shell of RachiOS as an implementation of the kind `shell` (ADR-0042). A skeleton
today: it carries the manifest and no program.

| Where it goes | What it is |
|---|---|
| `/usr/share/rachi/modules/shell/rachi.toml` | the manifest ([modules](../modules/README.md)) |

The manifest declares **no capabilities yet**: a capability is declared with the code that provides it, and the
shell has none. `rachi module enable shell.rachi` refuses it (`module.has_findings`, finding
`module.manifest_missing_required_cap`, `shell.lock`) until the lock screen is declared. `scripts/build-package.sh`
does not make this package yet. `depends=(rachi)`; the shell programs and `quickshell` join with their code.
