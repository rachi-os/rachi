# agentctl

The command line of agentctl; see [the workspace](../README.md). Every command takes `--json`
(one JSON document on stdout; an error is the envelope of `rachi-agent`, `{"error": {code, id,
message, details}}`, and its `code` is the exit code). Without `--json` the result is text on
stdout and an error is a line on stderr. A line the parser refuses is `input.invalid` (2).

The accounts commands take `--provider <id>` (default and only one: `claude-code`; another
value is `input.invalid`). They need `HOME`; without it every command but `schema` is
`input.invalid`. Files: `AGENTCTL_HOME` puts everything under one folder, else the XDG
directories (see `agentctl-core`).

## The key and the network

- The master key comes from the key source: the Secret Service (gnome-keyring), or the plain
  file `<data>/master.key` with `AGENTCTL_INSECURE_PLAIN_KEY=1` (tests, development).
  No key or no store is `store.not_initialized` (1; its message says to run `agentctl init` or
  `agentctl migrate ccswitch`); a wrong key is `store.bad_key` (1). The store is created by
  `init` or `migrate ccswitch`.
- Limits and the subscription are read from `https://api.anthropic.com/api/oauth/{usage,profile}`
  over HTTPS (`ureq`, rustls). `AGENTCTL_ANTHROPIC_URL` replaces the base URL (tests use a local
  server). A failed or refused request is no command failure: it is the account's `usageStatus`
  in the status (`sign-in expired or revoked`, `no connection: ...`).
- The daemon (`agentctl daemon`, below) brings the real plan runner, login renewer and
  notifications; a one-shot command has none of them and notifications go to stderr. Neither
  of them knows the compositor's windows yet (`wm.focus` comes with the window manager), so a
  conversation is always opened in a new terminal.

## `agentctl daemon`

The long-running part, started by the user unit `agentctld.service` (in
`distributions/arch/packaging/agentctl/`; packaged with `rachi`, not enabled by the package). It holds the service, and so the master key (in memory only),
behind one lock; answers the methods below on a unix socket; and runs the timer.

One binary, no second one: `agentctl daemon` shares the wiring of the command line, and the
tests start it in-process. The specification's name `agentctld` is the unit's.

- Socket: `AGENTCTL_SOCKET`, else `$XDG_RUNTIME_DIR/rachi/agentctl.sock`; with `AGENTCTL_HOME`
  or `AGENTCTL_RUNTIME_DIR` set (a sandbox) it is `<runtime dir>/agentctl.sock`. The folder is
  0700, the socket 0600, a peer of another user is closed. A socket nobody listens on is replaced;
  one somebody answers on is `daemon.already_running`; a file that is not a socket is never
  removed. `status.json` is `<runtime dir>/status.json` (0600, no history, no token); it is
  removed when the daemon stops.
- Timer: after the first poll (2 s), then every `collect_interval_sec` it syncs the active
  account and collects limits (an account is probed at most once a minute), and every
  `watch_interval_sec` it runs `tick` (notes, renewals, the auto switch, conversations kept
  running). Both are read from `policy.toml` each time. The service makes its network calls
  inside its methods, so the lock is held while limits are collected: a request that needs it
  waits (up to 15 s per account) and the others (status of another connection) wait with it.
- The key is read from the key source at the start. If that fails (the keyring is not open) the
  daemon runs locked: it answers `service.locked` where a key is needed, and asks the key source
  again at every poll until it opens (or on `unlock`). SIGTERM and SIGINT stop it cleanly (the
  key is wiped, the socket and `status.json` removed).
- Seams: plans run as processes (no shell; programs are looked up on the daemon's `PATH`;
  `Run` waits and a failure is `daemon.step_failed`, `Spawn` is detached, `Terminate` is
  SIGTERM, `WaitExit` waits 30 s; `FocusWindow` is `module.unsupported` until `wm.focus`).
  Notifications go through `notify-send` (buttons are `--action`, and the choice is handed to
  `follow_up`; a `notify-send` without buttons shows the text alone). Inactive logins are
  renewed with `claude auth status --json` in the throwaway config folder, 30 s at most.

`agentctl status --daemon` asks the running daemon (its last collection, no network call here;
`daemon.not_running`, 1, when nobody answers). The other commands stay direct: they work with
the daemon stopped, and a change they make reaches the daemon's `status.json` at its next
tick.

### The protocol

`rachi-ipc` (one JSON document per line; `hello` first, topics below). A request is
`{"v":1,"id":"1","kind":"request","topic":"agentctl.use","data":{...}}`; the answer carries the
method's JSON in `data`; a refusal carries the error envelope of the command line
(`{"error":{code,id,message,details}}`: same ids, same exit codes). `data` may be omitted for a
method without arguments. A change is also sent as the event `agentctl.status` (the status
without history) to whoever subscribed with `sub`. Names are camel-case, as in the status. Every
method but `status`, `list`, `sessions`, `lock` and `unlock` needs the key: locked is
`service.locked` (1). Each example gives `data` of the request, then of the answer.

| Topic | Request `data` | Answer |
|---|---|---|
| `agentctl.status` | `{}` | the status (as `agentctl status --json`, no fresh limits) |
| `agentctl.list` | `{}` | `{"active":"alice","accounts":[{"name","active","email","plan","disabled"}]}` |
| `agentctl.use` | `{"name":"alice","reason":"by hand"}` (`reason` optional) | the status |
| `agentctl.add` | `{"name":"alice","replace":false}` | the status |
| `agentctl.remove` | `{"name":"alice"}` | the status |
| `agentctl.set_enabled` | `{"name":"bob","on":false}` | the status |
| `agentctl.collect` | `{"names":["alice"],"force":true}` (both optional: all accounts, not forced) | the status |
| `agentctl.sessions` | `{}` | `{"sessions":[{"sessionId","name","kind","live","activity","gist","lastActiveAt","queued"}]}` |
| `agentctl.continue` | `{"sessionId":"s1","message":"go on"}` (`message` optional) | `{"sessionId","name"}` |
| `agentctl.open` | `{"sessionId":"s1","newWindow":false}` | `{"sessionId","name","focused"}` |
| `agentctl.resume` | `{"sessionId":"s1","on":true,"message":""}` (keep it running after limit stops) | the conversation, as in `sessions` |
| `agentctl.config` | `{"changes":{"switch_at":0.9}}` (none: just the status) | the status; its `config` is the policy |
| `agentctl.follow_up` | `{"action":"continue","sessionId":"s1"}` or `{"action":"sign_in"}` | `{"done":true}` |
| `agentctl.lock` | `{}` | the status (`locked: true`) |
| `agentctl.unlock` | `{}` (the key comes from the key source, never over the socket) | the status |

An unknown topic is refused by the protocol (`ipc.unknown_topic`); data that does not fit a
method is `input.invalid` (2); an unknown account is `store.not_found` (2), a conversation
`service.no_session` (2).

## `agentctl providers`

The adapters and their capabilities. `--json`: `{providers: [{id, caps: {login, usage, refresh,
activate_file, activate_env}}]}`. Exit 0.

## `agentctl init`

Creates the store and a new random master key in the key source, plus the key check. Safe to
repeat: an initialized store whose key verifies prints "already initialized" and exits 0. A
store whose key does not verify, or has no key in the key source, is `store.bad_key` (1); a key
is never overwritten. A key left by an interrupted `init` is reused. `--json`:
`{initialized: true, created: bool}`. Exit 0.

## `agentctl list [--provider <id>]`

The saved accounts; reads the store's notes only (no key, no network, an uninitialized store is
an empty list). `--json`: `{active, accounts: [{name, active, email, plan, disabled}]}`. Exit 0.

## `agentctl add <name> [--replace]`

Saves the login Claude Code uses now as `name`, makes it active and reads its limits once.
The same login under another name is `input.invalid` (2); so is another login under a taken
name unless `--replace`. No login in Claude Code's files is `provider.not_signed_in` (1).
`--json`: the status (below). Exit 0.

## `agentctl remove <name>`

Deletes the account. An unknown name is `store.not_found` (2). `--json`: the status. Exit 0.

## `agentctl use <name>`

Makes the account the live login: only the login is swapped in Claude Code's files, the rest
of them stays. An unknown name is `store.not_found` (2). `--json`: the status. Exit 0.

## `agentctl status [--provider <id>]`

The accounts with their limits and subscription; refreshes the limits first (an account is
probed at most once a minute). `--json`: `{version, initialized, locked, active, unknownLogin,
accounts: [{name, active, email, plan, org, limits: [{kind, label, used (0..1), resetsAtMs,
aged}], limitsAt, stale, usageStatus, expiresAt, loginValidUntil, loginExpired, renewedAt,
disabled, subscription: {...}, exhausted}], config, waiting, resumeQueue, history, updatedAt}`.
No token is ever in it. Exit 0.

## `agentctl config [key [value]]`

No key lists the policy, a key shows one setting, a key and a value changes it (`policy.toml`;
nothing is written when the value is invalid). Needs no key and no store. An unknown key or a
bad value is `input.invalid` (2). `--json`: `{config: {...}}` for the list,
`{key, value, config}` for one setting.

## `agentctl run <provider>/<account> -- <command>`

Starts the command under an account without touching the live login. Claude Code activates
through its files only, so this is `module.unsupported` (6; details `module`
`provider.claude-code`, `cap` `activate_env`). A target that is not `<provider>/<account>`,
an unknown provider, or no command after `--` is `input.invalid` (2).

## `agentctl share --for dev`

Meant to hand the dev session its own tokens, never a copy of the main login (spec 10.1, 21.2).
Issuing a dev token needs `claude setup-token` (an interactive sign-in) and the share store of
dev mode (21), which does not exist yet, so after checking its arguments the command is
`module.unsupported` (6; details `module` `provider.claude-code`, `cap` `dev_token`). A missing
`--for` or a target other than `dev` is `input.invalid` (2).

## `agentctl schema errors`

Every exit code and every error id of the core, the store, the keys, the migration, the
providers and the service, with the fields of their `details`: the `rachi-agent` document.
Exit 0.

## `agentctl migrate ccswitch [--dry-run] [--json]`

Copies the accounts of ccswitch into the agentctl store. Nothing of ccswitch is changed or removed.

- Source: `$CCSWITCH_HOME/data`, else `$XDG_DATA_HOME/ccswitch`, else `~/.local/share/ccswitch`.
- Target: the agentctl store (`AGENTCTL_HOME/data`, else `$XDG_DATA_HOME/agentctl`).
- The master key: `master.cred` is opened once with `pkexec systemd-creds decrypt` (a polkit
  dialog) and checked against ccswitch's `check.enc` before anything is written. The key's
  value goes to the key source (gnome-keyring); the file is not reused. Another key already in
  the key source with a store behind it is refused (`migrate.key_conflict`): decide which to keep.
  A `PLAIN` test credential is accepted only with `AGENTCTL_INSECURE_PLAIN_KEY=1`.
- Each account `<name>` becomes `claude-code/<name>`; its meta, the active account and the
  history (marked `"from": "ccswitch"`) move with it.
- Running it again changes nothing. An account that exists with another login is a `conflict`:
  left as it is, reported.
- `--dry-run` writes nothing, not even the key.

`--json`: `{dry_run, key: "stored"|"same", accounts: [{name, status: "migrated"|"unchanged"|"conflict"}],
active: {name, status: "none"|"set"|"unchanged"|"kept"}, history_added}`. No login, no key.

Exit codes: 0 done; 4 done, but some account is in conflict; 3 the key could not be opened
(`migrate.key_unavailable`); 2 `migrate.plain_key_refused`; 1 `migrate.no_source`,
`migrate.key_rejected`, `migrate.key_conflict`, store errors.
