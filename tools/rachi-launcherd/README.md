# rachi-launcherd

The launcher daemon of a user (05.1). It runs the providers of `rachi-launcher-core` and speaks the `launcher.*`
topics of `rachi-ipc` on the socket `launcher.sock` in the runtime directory (`UserPaths::socket("launcher")`).

The user unit that runs it is `distributions/arch/packaging/launcher/rachi-launcherd.service`, packaged with
`rachi` and not enabled by the package.

## Wire protocol

Topics (`ipc::topics`, schemas snapshotted in `tests/snapshots`):

- `launcher.query` `{query_id, text}`: starts a search and answers `{query_id}` at once. `text` is the raw input with its
  prefix (`>` `/` `=` `@` `#` `:`, see `rachi-launcher-core::Mode`). `query_id` is chosen by the client (1 to 128 bytes),
  `text` is at most 512 bytes; anything else is `invalid.input`.
- `launcher.event`: a subscription gets the state first (`{providers: [names]}`), then the events. Every event has
  `query_id`; the events go to every subscriber, so a client ignores the ones that are not its latest.
  - `{"type":"results","query_id","provider","items":[{kind,title,subtitle,iconName,actionId}]}`: the ranked rows
    of one provider (frecency from the file, at most 50), sent as soon as that provider is ready;
  - `{"type":"unavailable","query_id","provider","reason"}`: the provider is not there or missed the deadline;
  - `{"type":"failed","query_id","provider","reason"}`: the provider tried and failed;
  - `{"type":"done","query_id"}`: every provider of the search is settled. A mode no provider serves is `done` at once.
- `launcher.run` `{action_id}`: counts the choice for frecency (file `UserPaths::launcher_frecency_file()`, written before the
  answer `{recorded: true}`). Starting the app, window or file is the shell's job (`rachi summon`).

Cancel: a newer `launcher.query` (on any connection) replaces the one before. Events are sent under the lock that holds
the number of the current search, so once the new request is answered no event of an older search is sent. Workers of
the old search are not killed (they are bounded) and their answers are dropped.

## Providers

Each runs on its own worker thread; a second thread waits at most the deadline (1.5 s) and then reports `unavailable`; a late
answer is thrown away. A provider that panics is `failed`.

| provider | modes | source | limits |
|---|---|---|---|
| `apps` | default | desktop entries of `UserPaths::application_dirs()` (`$XDG_DATA_HOME`, `$XDG_DATA_DIRS`); id = desktop id, subdirectory `-` | 5000 entries, 3 levels, 64 KiB per file; `NoDisplay`/`Hidden`/non-`Application`/nameless skipped; `Exec` never read; first directory wins |
| `windows` | default, `@` | `wm.windows` of `rachi-wmd` (`wm.sock`), read at every query; id `window:<id>` | unavailable when `rachi-wmd` is not there |
| `calculator` | `=` | the parser in `providers/calc.rs`; id `calc:<result>` | 200 characters, nesting 32 |
| `files` | `/` | breadth-first walk of the home directory; id `file:<path>` | depth 5, 20 000 entries looked at, 100 rows; dot names skipped, links not followed |

Calculator grammar (no `eval`; anything else is refused, and then there is no row):

```text
expression = term { ("+" | "-" | "−") term }
term       = unary { ("*" | "×" | "/" | "÷") unary }
unary      = ("-" | "−") unary | primary
primary    = number | "(" expression ")"
number     = digits [ "." digits ] | "." digits
```

## Gating

Plugin services connect through the gate of `rachi-plugin` (`ipc/rights.rs`): `ipc:launcher.query` for the request
`launcher.query` and for the subscription to `launcher.event` (the events carry the rows of every search, so reading
them is querying), `ipc:launcher.run` for `launcher.run`. A pattern `launcher.*` covers both.

## Check

`cargo nextest run -p rachi-launcherd`. Tests use temporary directories and sockets only.
