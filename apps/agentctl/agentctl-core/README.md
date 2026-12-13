# agentctl-core

What every provider shares; see [the workspace](../README.md).

## `crypto`

AES-256-GCM blobs for the account store.

- `Key`: the 32-byte master key. `Key::generate()` reads the OS random source;
  the bytes are wiped on drop and `Debug` prints `Key(..)`.
- `seal(key, plaintext, aad)` writes an agentctl blob; `unseal(key, blob, aad)`
  opens a blob of agentctl or of ccswitch (read-only compatibility for
  `migrate ccswitch`).
- `make_check(key)` / `verify_key(key, blob)`: a check blob, the text
  `agentctl key check v1` sealed under the AAD `check`. `verify_key` also
  accepts ccswitch's `check.enc` (text `ccswitch key check v1`), so migration
  can test a ccswitch key before it re-encrypts anything.

Blob format: `magic (4) | nonce (12, random per seal) | ciphertext + 16-byte tag`.
Magic is `AGC1` for agentctl and `CCS1` for ccswitch. The AAD is not stored;
the caller supplies it (`<provider>/<name>`), so a blob moved to another
account does not open.

Errors: `CryptoError::BadKey` (wrong key, wrong AAD or a changed byte; AES-GCM
cannot tell these apart) and `CryptoError::Corrupt` (too short or unknown
magic). They convert to `AgentError` with ids `store.bad_key` and
`store.corrupt` (`crypto::errors::ALL` for the catalog), both exit code 1.

## `paths`

`Paths::from_env(&env, home)` is a pure function of an environment map and the
home directory (tests never read the real ones). `AGENTCTL_HOME` puts
`data/`, `config/` and `run/` under one folder; otherwise `XDG_DATA_HOME` and
`XDG_CONFIG_HOME` (fallbacks `<home>/.local/share`, `<home>/.config`) and
`XDG_RUNTIME_DIR`, each with `agentctl` below. `AGENTCTL_RUNTIME_DIR`
overrides the runtime directory. The runtime directory has no fallback: when
`XDG_RUNTIME_DIR` is missing the error is `paths.no_runtime_dir`.

## `store`

The encrypted account store in one data directory:

```text
check.enc                       key check
accounts/<provider>/<name>.enc  AES-256-GCM, AAD <provider>/<name>
meta.json                       per-account facts: {"accounts": {provider: {name: {...}}}}
state.json                      {"active": {provider: name|null}, "history", "handled", "resumeQueue"}
```

- `Store::new(data_dir)`, `initialize(key)`, `verify(key)`, `names(provider)`,
  `save_login` (adds `savedAt`, ms), `load_login`, `remove` (also drops the
  meta entry and clears `active`), `rename` (within a provider; refuses a
  taken name; re-seals under the new AAD).
- `meta`, `save_meta`, `update_account_meta`, `state`, `save_state` (history
  trimmed to 300), `active`, `set_active`, `log`, `find_by_uuid`.
- `AccountId::new(provider, name)`: names are `^[a-z0-9][a-z0-9._-]{0,31}$`,
  provider ids lowercase letters, digits and `-`; checked before any path is
  built. A blob copied to another provider or name does not open (the AAD).
- Writes are atomic (temp file in the same directory, fsync, rename, fsync of
  the directory); files are 0600, directories 0700.
- A damaged `meta.json` or `state.json` is an error (`internal.error`), not an
  empty document.

Error ids (`store::errors::ALL`): `store.not_initialized` (exit 1),
`store.not_found` (exit 2); a bad name is `input.invalid`; a wrong key is
`store.bad_key` (from `crypto`).

## `provider`

The `Provider` trait: `id()`, `caps()`, `read_live()` (the login the provider's
own tool uses, `None` when signed out, an error for a damaged file),
`activate(&Login, Activation)` and `identity(&Login)`. Login with a UI, usage
and refresh are not in the trait yet; they join it with the adapters that need
them.

- `Caps { login, usage, refresh, activate_file, activate_env }`: plain flags.
- `Activation::{File, Env}`: write the provider's files, or hand back
  environment variables. A provider that lacks one answers `module.unsupported`
  and writes nothing.
- `Login`: opaque JSON the store seals. `Debug` prints `Login(..)`; the content
  leaves only through `value()` / `into_value()`.
- `Identity { uuid, email, display_name, org, plan, expires_at,
  refresh_expires_at }`: public facts, safe to keep unencrypted (times in ms).

Error ids (`provider::errors::ALL`): `provider.not_signed_in`,
`provider.unreadable_file` (both exit 1); `provider::unsupported` builds the
shared `module.unsupported`.

`fsutil::write_atomic_with_mode` is public so that adapters can write a file
that belongs to another program and keep its mode.

## `keys`

Where the master key lives (ADR-0011). `trait KeySource`: `load()` (`None`
when no key was stored yet), `store(&Key)`, `remove()`.

- `SecretServiceKey`: an item of the default collection of the Secret Service
  (gnome-keyring), attributes `application=agentctl`, `kind=master`, label
  `agentctl master key`. The session is Diffie-Hellman encrypted. A locked
  collection is unlocked (this may prompt). `store` replaces an earlier item.
- `PlainFileKey`: `<data>/master.key` (0600), for tests and development only.
  It exists only through `PlainFileKey::from_env(&env, data_dir)`, which
  returns it when `AGENTCTL_INSECURE_PLAIN_KEY=1` and `None` otherwise.
- `key_source(&env, &paths)`: the plain file when the variable is set, else
  the Secret Service.

Error ids (`keys::errors::ALL`, exit 1): `keys.no_secret_service` (nothing
answers on the session bus; gnome-keyring must run in the session) and
`keys.locked` (the keyring stayed locked or the unlock prompt was dismissed).
Tests never touch a real keyring: the bus-less case runs in a child process
whose `DBUS_SESSION_BUS_ADDRESS` points at a missing socket.
