# agentctl

Keeps the accounts of AI agents, shows their limits and switches between them, by hand or when a
limit is near. It follows ccswitch, which knew Claude Code only; the store and the data model are
not bound to one provider.

A workspace of its own: it can leave the monorepo as a folder. It depends on `crates/*` only by a
path with a version.

| Crate | Holds |
|---|---|
| [`agentctl-core`](agentctl-core/README.md) | what every provider shares |
| [`agentctl-providers`](agentctl-providers/README.md) | the adapters, one feature per provider |
| [`agentctl`](agentctl/README.md) | the command line and the daemon |

Works now: the command line (accounts, status with limits, config, migration from ccswitch)
over the encrypted store and the Claude Code adapter, and the daemon (`agentctl daemon`, socket,
`status.json` for the bar, the auto switch; its user unit is
`distributions/arch/packaging/agentctl/agentctld.service`, packaged with `rachi`). Not yet: windows of the compositor (`wm.focus`). Building needs `cmake`
and a C compiler: the TLS library behind the HTTP client (aws-lc) is built from source.

## Check

```
cargo test --manifest-path apps/agentctl/Cargo.toml
cargo clippy --manifest-path apps/agentctl/Cargo.toml --all-targets -- -D warnings
```
