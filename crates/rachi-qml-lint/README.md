# rachi-qml-lint

The QML rules of the project that are read in Rust: no Qt, no process, no file access. The crate gets a path and
the text of a file and returns findings. Two callers:

- `rachi-dev qml-lint` (`tools/rachi-dev`) for the QML of the repository; the wrapper over `qmllint` stays there.
- `rachi plugin validate <dir>` (`crates/rachi-plugin`, module `qml`) for the QML and JavaScript of a plugin.

## What is inside

| Item | Holds |
|---|---|
| `check_source(relative_file, source)` | every rule for one `.qml` file of the repository; the path (relative to the repository root, `/` separated) chooses the rules |
| `plugin::check_source(relative_file, source)` | the runtime-boundary rules for one file of a plugin; no path exempts anything |
| `plugin::EXTENSIONS`, `plugin::MAX_FILE_BYTES` | what a plugin walk reads: `qml`, `js`, `mjs`, up to 1 MiB each |
| `Finding`, `QmlLintRule` | `{file, line, rule, message}`; the rule names are the kebab-case ids `rachi-dev qml-lint --json` prints. `qmllint-warning` and `qt-missing` are produced only by the wrapper in `rachi-dev` |
| `HOST_ADAPTERS`, `LAYOUT_CONTAINERS`, `MAX_FUNCTION_LINES`, `SINGLETON_FILES` | the exception list of the boundary rules (ten paths), the layout containers of `Rachi.Ui` that may loop, each with its reason (one: `BarPanel.qml`; `js-loop` only, every other rule holds), the function limit (15), the four singleton files of `Rachi.Ui` (`Theme`, `I18n`, `Surfaces`, the generated `IconSet`) |
| `REPO_PLUGIN_DIRS` | the directories of the plugins that ship from this repository; empty until the first one lands |
| modules `tokens`, `imports` (private) | a small QML/JavaScript tokenizer (comments dropped, a line on every token) and the reader of `pragma`/`import` lines |
| modules `rules`, `boundary`, `literals`, `accessibility` (private) | the rules; each file holds its unit tests |

The rules themselves (which import, which literal, which loop) are described once, in `tools/rachi-dev/README.md`.

## Repository rules and plugin rules

| Group | Repository (`check_source`) | Plugin (`plugin::check_source`) |
|---|---|---|
| runtime boundary: `runtime-boundary`, `js-loop`, `js-function-length` (ADR-0018 p. 7) | yes; `HOST_ADAPTERS` are exempt from all three, `qml/tests/`, `qml/Rachi/Ui/testing/`, the probes in `apps/<app>/tests/` and `tst_*` from the two JS rules, `LAYOUT_CONTAINERS` from `js-loop` | yes, in `.qml`, `.js` and `.mjs`; nothing is exempt, because a plugin names its own files |
| imports of `Rachi.Ui` (05.2) | only files under `qml/Rachi/Ui/` | no: the rule describes that library, and the spec gives no import list for our own plugins in v1.0 |
| literals, direction, translation (17.2, 23.2) | only files under `qml/Rachi/Ui/` | no: rules of the library |
| accessibility (17.2) | only files under `qml/Rachi/Ui/` | no: rules of the library |

`Quickshell.Io` inside `Rachi.Ui` is reported by the import rule (`host-import`) in the repository; in a plugin it
is always `runtime-boundary`.

## What this is not

A static reading of text, for the plugins of our own repository. It is not a sandbox and does not make a plugin
safe: a plugin of v1.0 runs inside the shell process with everything the shell may do, and is bounded only by the
surface of the host API (ADR-0041 p. 8); rights that change the system are checked on the privileged side, not
here. The rules match tokens, so they miss whatever does not look like the pattern: a URL assembled from parts
(`"fi" + "le:///x"`), `Qt.openUrlExternally` (named by 05.4 for third-party plugins after v1.0, not checked),
a type reached through an import alias the rules do not know, a C++ or QML module the plugin imports, resources
that are not `.qml`/`.js`/`.mjs`. A finding means «this text breaks the house rule»; no finding does not mean
«this plugin can do no harm».

## Check

```
cargo nextest run -p rachi-qml-lint
```

End-to-end fixtures, one tree per violation: `tools/rachi-dev/tests/qml_lint_fixtures/` (repository rules) and
`crates/rachi-plugin/tests/fixtures/qml/` (plugins).
