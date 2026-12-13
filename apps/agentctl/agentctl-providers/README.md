# agentctl-providers

The adapters, one feature per provider; see [the workspace](../README.md).

## `claude-code` (default feature)

`ClaudeCode::new(ClaudePaths)` or `ClaudeCode::from_env(&env, home)`. Paths
follow Claude Code: `<home>/.claude/.credentials.json` and
`<home>/.claude.json`; with `CLAUDE_CONFIG_DIR` set, both lie inside that
directory.

- `read_live`: `None` when no `claudeAiOauth.refreshToken` is there; otherwise
  the login `{claudeAiOauth, oauthAccount}`.
- `activate(login, Activation::File)`: swaps only `claudeAiOauth` and
  `oauthAccount`; every other key (mcpOAuth, projects, theme) stays. Both files
  are parsed before either is written: one that is not valid JSON or not an
  object is an error (`provider.unreadable_file`) and nothing is rewritten.
  Credentials are 0600, `.claude.json` keeps its mode; writes are atomic.
- `Activation::Env` is `module.unsupported` for now (a per-account
  `CLAUDE_CONFIG_DIR` is not built); `caps()` says `activate_file` only.
- `identity(login)`: uuid, email, name, org, plan (`Max 20x`, `Pro`, `Team`...
  from the tier, organisation type or subscription type), token expiry times.
  No network.
- `ClaudeCode::same_tokens(a, b)`: same access token, refresh token and expiry.

### `claude_code::profile`: subscription facts

No network and no date crate (times are `agentctl_core::time::Moment`).

- `Snapshot::parse(payload)` reads `/api/oauth/profile`; `Snapshot::from_login(oauth, account)`
  reads the login files. `Snapshot::merge(&[Some(&old), Some(&new)])`: later wins field by
  field, an empty text never erases a filled one. `billing_label()`, `is_free()`.
- `ends(&snapshot, Period, &now)` gives an `Ending {at, kind, estimated}`: a running trial is
  exact (`EndKind::Trial`); a paid plan gets the next anniversary of its start under
  `Period::Monthly`/`Yearly` (day clamped to the month's end), `Renewal` or `Canceled`,
  always estimated; `Period::Off` and free plans give `Ending::NONE`. `now` is injected.
- The endpoint is a seam: `ProfileRequest::new(token)` is the GET (URL and headers),
  `ProfileFetch` sends it (any `Fn(&ProfileRequest) -> Result<Value, FetchError>` is one),
  `probe(token, &fetcher)` returns `Probe::Found(snapshot)` or `Probe::Failed {auth, error}`.
  The HTTP client is plugged in by the binary; `Debug` of a request hides the token.
  Error texts are English (`FetchError::explain()`: `sign-in expired or revoked` for 401/403,
  `the server asks to wait (429)`, `server answered N`, `no connection: ...`); billing labels
  are `Apple`, `Google Play`, `card`, `invoice`, `manual`.

### `claude_code::usage`: limits

No network. `parse(&payload)` turns `/api/oauth/usage` into `agentctl_core::usage::Limit`s:
`five_hour` is the session (`5 hours`), `seven_day_oauth_apps` else `seven_day` the week
(`Week`), then per-model entries of `limits[]` (`Opus 5 · week`, each model and window once).
One payload uses one scale: any value at 1 or more makes all of them percents. Unreadable or
negative values are left out.

- `UsageRequest::new(token)` is the GET; `UsageFetch` sends it (any
  `Fn(&UsageRequest) -> Result<Value, FetchError>`); `probe(token, &fetcher)` returns
  `UsageProbe::Found(limits)` or `UsageProbe::Failed {auth, error}` (also when the answer holds
  no limit). `FetchError` and its texts are the profile's.

### `claude_code::sessions`: live conversations

Reads Claude Code's own folders (`SessionDirs::new(<config dir>)`: `sessions/`, `projects/`,
`jobs/`); never writes. Transcripts are read byte-bounded (`TAIL_BYTES`, 256 KiB of the end or
the start), a cut or broken line is skipped.

- `list_sessions(&dirs, &processes)`: the running conversations (a dead pid hides one), sorted
  `Activity` (working, limit, login, waiting, idle), then the most recent. `offline(&dirs, id,
  record)` describes one whose process is gone (`live == false`, resumed as a background job).
  A `Session` carries name, gist (job intent or first prompt), detail, `last_active_at`
  (ms) and `limit_stop` / `login_stop` (`Stop {uuid, text, at}`).
- Pieces: `find_transcript`, `last_entry`, `first_prompt`, `prompt_text`, `tail_facts`,
  `limit_stop`, `login_stop`, `activity`, `clip`.
- Plans are data: `continue_plan(&session, message, &launcher)` and `open_plan(&session,
  new_window, &windows, &processes, &launcher)` give `Vec<Step>` (`Run`, `WaitExit`,
  `Terminate`, `Spawn`, `FocusWindow`); `Step::describe()` prints one as a shell line.
  `open_plan` fails with `OpenError::WindowNotFound` for an interactive conversation whose
  window is unknown. `Launcher::detect(&env)` takes `AGENTCTL_CLAUDE` or `claude` / `xdg-terminal-exec`
  from the given `PATH`, else `foot`.
- Seams, with nothing of the compositor in this crate: `Processes` (`ProcFs` reads `/proc`),
  `Windows` (the compositor's windows: pid, address, title) and `Executor` (runs a `Step`).
  Executing steps and focusing a window (`wm.focus`) belong to the binary and `rachi-wmd`.

### `claude_code::renew`: keeping inactive logins alive

`renew(runtime_dir, &login, &dyn Renewer) -> Outcome` copies a saved login into
`<runtime>/renew` (0700, tokens marked expired), lets `claude auth status` refresh it there
(the seam `Renewer::run(config_dir) -> error text`, any `Fn(&Path) -> String` is one), reads the
new tokens back and removes the folder. `Outcome::Renewed(login)`, `Expired(why)` (no refresh
token, or Claude Code emptied the tokens: sign in again), `Failed(why)` (try later). The live
`~/.claude` is never touched. Spawning `claude` belongs to the binary.

### `claude_code::service`: the accounts, the loop, the conversations

`Service::new(paths, ClaudeCode, Seams)`; every method takes `&mut self` (or `&self` to read) and
returns `Result<_, AgentError>`; the daemon wraps the service in a lock. The key lives in memory
only (`unlock(Key)`, `unlock_from(&dyn KeySource)`, `lock()` wipes it). Not generic over providers
yet: accounts are `claude-code/<name>`, and `fallback` of the policy has no effect.

- Seams (`Seams`): `usage: UsageFetch`, `profile: ProfileFetch`, `runner: PlanRunner` (runs
  `Vec<Step>`), `notifier: Notifier` (`send`, `ask(Ask)`), `renewer: Renewer`, `clock: Clock`,
  `processes`, `windows`, `launcher`. All are `Send`. A notification button comes back as
  `Service::follow_up(&Followup, choice)` (`Continue(session_id)`, `SignIn`): the service keeps no
  callbacks.
- Accounts: `sync_active` (follows the live login, saves refreshed tokens unless the saved ones
  are newer, an unknown login is `unknown_login`), `add(name, replace)` (the same login under
  another name is refused), `remove`, `rename`, `use_account(name, reason)` (swaps only the
  login), `set_enabled`, `set_billing` (`monthly|yearly|off`), `set_config(&[(key, value)])`
  (validated first, then `policy.toml` is written).
- `collect(names, force)`: usage for every account (turned-off ones only when named), the plan
  at most every 6 hours, a probe at most once a minute unless forced.
- `status() -> Status`: serde, camelCase, no tokens: accounts (aged limits, subscription with the
  computed end, `loginExpired`, `disabled`, `exhausted`), the policy, `waiting`, `resumeQueue`,
  the last 50 history entries. Every change rewrites `<runtime>/status.json` (0600) without
  history and with a compact conversation list.
- Conversations: `sessions()`, `continue_session(id, message, source)`, `open_session(id,
  new_window)` (`Opened {session, focused}`), `resume_after_reset(id, on, message)` (kept
  running: continued once when chosen, then after every limit stop, at most 3 times an hour).
  An id may be its first characters.
- `tick() -> Option<Decision>`: login-stop notes, renewals (`keep_logins_fresh`), the auto
  switch (`auto_switch`; `dry_run` only logs; `interactive_mode` ask/restart/off; when all are
  exhausted one notice per wait, then a collect after the reset), then the kept-running ones.
- Error ids (`service::ERRORS`): `service.locked` (exit 1), `service.no_session` (2).
- Times in texts are UTC (`HH:MM UTC`): there is no time zone database here.
