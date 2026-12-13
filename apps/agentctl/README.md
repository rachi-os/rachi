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
| [`agentctl`](agentctl/README.md) | the command line |

Nothing works yet: the crates are being filled one step at a time, in the order of the spec
(encryption, store, migration from ccswitch, limits, sessions, policy, daemon, command line).

## Check

```
cargo test --manifest-path apps/agentctl/Cargo.toml
cargo clippy --manifest-path apps/agentctl/Cargo.toml --all-targets -- -D warnings
```
