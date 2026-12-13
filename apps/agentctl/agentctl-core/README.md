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

`store::not_initialized()` and `store::not_found(&AccountId)` build the two errors below for callers
outside the crate.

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

## `usage`

The provider-neutral limit model. Times are epoch milliseconds (`i64`, see `time`), shares
`0.0..=1.0`. Parsing a provider's own payload belongs to its adapter; HTTP is
not here.

- `Limit { kind: WindowKind, label, used, resets_at_ms, aged }`;
  `WindowKind::{Session, Weekly, Scoped}`.
- `age(limits, now_ms)`: a window whose reset time has passed is empty again
  (`used = 0`, reset unknown, `aged = true`). Every reader ages first.
- `window(limits, kind)`, `peak(limits)` (the fullest window, `0.0` for none).
- `number(&Value)` (a number or text such as `"37%"`), `normalize(&Value,
  percent_scale)` (a share, `None` for missing/negative/unreadable; above 1 is
  read as percents).
- `Limit::to_json` / `Limit::from_json` / `limits_from_json(Option<&Value>)`: limits as the plain
  JSON the account meta keeps (`kind`, `label`, `used`, `resetsAtMs`, `aged`); unreadable entries
  are dropped. `WindowKind::as_str`.
- `reset_time(&Value)`: a provider's reset time as epoch milliseconds (digits are an epoch,
  seconds or milliseconds from 10^12; else ISO text), via `time::Moment`.

## `time`

The one time type of agentctl: `Moment`, a UTC instant in epoch milliseconds (no date crate).

- `Moment::parse(text)`: ISO 8601 (`Z`/`z`, `+HH:MM`/`+HHMM`/`+HH`, fractions cut to
  milliseconds, date alone, space for `T`; no zone is UTC); `None` for unreadable text and for
  impossible days (`2026-02-30`). `Display` prints `2026-10-23T14:00:00+00:00` (`.mmm` when not
  zero).
- `Moment::new(y, m, d, h, mi, s)`, `now()`, `from_millis`/`millis`,
  `from_unix_seconds`/`unix_seconds`, `from_epoch(n)` (from 10^12 milliseconds, else seconds),
  `year()`, `month()`, `add_months(n)` (day clamped to the shorter month's end). `Ord` is
  chronological.
- `Clock` (a seam: `now() -> Moment`, `Send`) and `SystemClock`. Services take the clock as an
  argument; only `SystemClock` reads the system time.

## `policy`

When to switch and to whom. Autoswitch stays inside one provider; another
provider is a target only through `fallback` (ADR of 10.1).

- `decide(provider, active, accounts, &Policy, limit_hit, now_ms) -> Decision`
  is pure. `accounts: HashMap<AccountId, AccountSnapshot>` may hold every
  provider; only `provider` and `policy.fallback` are considered, as targets
  and as the account to wait for. `Decision { action: Stay | Switch | Wait,
  target, until_ms, reason }`.
- Rules: the active account stays while its aged peak is below `switch_at`
  (unless `limit_hit`, expired sign-in, or turned off). Candidates are usable,
  have limits and are not exhausted; order: live token before a stale one
  (expiry within 5 minutes), lowest weekly share (the peak when no weekly
  window), lowest peak, then name. No candidate: `Wait` for the account whose
  last exhausted window resets first.
- `AccountSnapshot { limits, login_expired, disabled, expires_at_ms }`;
  `exhausted(limits, switch_at)`.
- `Policy` (keys of `policy.toml`, snake_case): `auto_switch`, `dry_run`,
  `switch_at` (0.95; 50..100 %, a value above 1 is percents),
  `continue_message`, `interactive_mode` (`ask|restart|off`),
  `on_all_exhausted` (`wait|notify`), `collect_interval_sec` (300),
  `watch_interval_sec` (30), `keep_logins_fresh`, `renew_interval_sec`
  (21600), `fallback` (list of `provider/name`, empty). Intervals are at least
  10 seconds.
- `Policy::load(path)` (missing file is the defaults), `from_toml(text)`,
  `set(key, text)`: one validation home; a bad value, a bad TOML or an unknown
  key is `input.invalid`.
- `to_value()` (JSON under the `policy.toml` keys, for the status), `to_toml()` and
  `save(path)` (atomic, creates the folder): what is written is read back unchanged.

## `migrate`

`migrate_ccswitch(&CcswitchDir, &Store, &dyn KeySource, &dyn CcswitchKeyOpener, dry_run)`
copies the accounts of ccswitch (`accounts/<name>.enc`, AAD `account:<name>`) into
`claude-code/<name>` (AAD `claude-code/<name>`) and returns a `MigrationReport` (names and
statuses only: `migrated`, `unchanged`, `conflict`; key `stored` or `same`).

- `CcswitchDir::from_env(&env, home)`: `CCSWITCH_HOME/data` or `XDG_DATA_HOME/ccswitch`; read only.
- `CcswitchKeyOpener`: opens `master.cred`. `CredOpener` is the real one (`pkexec systemd-creds
  decrypt`; a `PLAIN` test file only with `AGENTCTL_INSECURE_PLAIN_KEY=1`). Tests use a fake.
- Order: open the key, verify it against ccswitch's `check.enc`, unseal every account, only then
  write (key, store check, logins, meta, active, history). A failure before that writes nothing.
- The key's value is kept (decision 1): stored when the key source has none, refused when it holds
  another key and a store exists.
- Idempotent: same login (compared without `savedAt`) is `unchanged`, another is a `conflict` and
  stays. `active` is set only when agentctl names none. History entries get `"from": "ccswitch"` and
  are not added twice.

Error ids (`migrate::ERRORS`): `migrate.no_source`, `migrate.key_unavailable` (exit 3),
`migrate.plain_key_refused` (2), `migrate.key_rejected`, `migrate.key_conflict`.

## `daemon`

The error ids of the daemon and its client: `daemon.not_running`, `daemon.already_running`,
`daemon.step_failed`. They are here so that every layer's ids are listed together
(`agentctl schema errors`).
