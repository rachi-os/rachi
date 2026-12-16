# rachi-i18n

The translation catalogs of RachiOS (spec 23): one home for reading `.ftl`, for the check of the languages against
each other and for the catalog a host puts into the `I18n` singleton of `Rachi.Ui`. `rachi i18n list|status|check|build|show`,
the shell (through `rachi i18n show`) and `Rachi.Core` (`apps/rachi-core-qml`) all use this crate; no host reads
`.ftl` or walks a fallback chain by itself. No Qt, no paths of the system: the caller says where the catalogs are.

| Module | What it holds |
|---|---|
| `source` | `parse(text, rules)`: one `.ftl` text as messages a QML host can show without fluent. Terms and message references are resolved, a variable stays `{ $name }`, the one selector a message may hold is lifted to the top so every variant is a whole sentence (`Text::Select`). A broken entry is a problem with its line, the entries around it are still read |
| `tree` | `Tree::read(roots)`: the catalogs on disk, `<root>/<locale>/<component>.ftl` (23.1). The roots are a search path, the first that has a message wins; inside one root an id belongs to one file. `Tree::components` says, by language, which component (file name without `.ftl`) gave each message: what `rachi i18n status` counts |
| `check` | `check(tree, full)`: every id is in every language of `full` (`FULL_LANGUAGES`: `en`, `ru`), no other language has an id English lacks, a message names the same arguments everywhere, selectors only in a language whose plural rules fit the table |
| `catalog` | `normalize(tag)`, `chain(tag)` (locale, language, `en`; 23.2), `catalog(tree, tag)`: every message from the first language of the chain that has it, with the plural tables; `Catalog::format(id, arguments)` is the rule `I18n.t` follows, on the Rust side |
| `plural` | `plural_table(language)`: the CLDR plural category of the whole numbers 0 to 199; a larger number is read at `100 + n % 100` (`plural_index`). `plural_table_fits` tries that against CLDR |

## The catalog a host gets

    {"format": 1, "lang": "ru", "chain": ["ru", "en"],
     "messages": {
       "greeting": "Привет, { $name }!",
       "pages": {"by": "count", "rules": "ru", "other": "{ $count } страниц",
                 "when": {"one": "{ $count } страница", "few": "{ $count } страницы", "many": "{ $count } страниц"}}},
     "plurals": {"ru": ["many", "one", "few", ...]}}

A text is a string, or the variants of one selector. The host picks a variant by the value of the argument `by`: the
value itself (`[0]`, a word), then its plural category from `plurals[rules]`, then `other`. `rules` is the language
the text came from, so an English text shown in a Russian session keeps the English plural rules. The host
(`qml/Rachi/Ui/I18n.qml`) therefore needs no rule of any language and no fluent; `Catalog::format` here is the same
rule in Rust, and `tools/rachi/tests/shell_i18n.rs` holds the two against each other under Quickshell.

A missing id is shown as the id. An argument that was not given leaves its `{ $name }` in the text. Both are
visible and neither is an error.

## What a catalog may not hold

Refused by `check` with the id, because a QML host cannot show it: functions (`NUMBER`, `DATETIME`), attributes
(`.tooltip`), a term with arguments or an attribute, more than one selector in a message or a selector inside a
variant, a selector over anything but a variable. Numbers are shown as the host prints them: no grouping, no
locale digits. Not a whole number, or a negative one: the default variant.

This differs from spec 23.2, which says the JSON path has no plural forms at all; see "Open" below.

## Open (not decided here)

- Where the user's language of the session is kept. `rachi i18n show` reads `language = "<tag>"` of
  `locale.toml` in the user's configuration, then `LC_ALL`, `LC_MESSAGES`, `LANG`, then `en`. `rachi locale set
  <lang> --session` writes that key and `rachi locale reset --session` removes it; the locale of the system
  (`--system` of 23.1) is not written by anything yet.
- The search path of 23.1 has four levels (the user's catalogs, a `locale` module, the package of the component,
  `en`). `Tree::read` takes any list of roots, and `rachi i18n show` passes one: the catalogs of the packages. The
  directories of the other two levels are not named by the spec.
- A language whose plural rules do not fit the table (none in the CLDR data of `intl_pluralrules` 7.0.2 that was
  tried; newer CLDR has `many` for a whole million in French, Spanish and others) is refused by `check` once it
  holds a selector.

## Dependencies

| Crate | Why | Licence |
|---|---|---|
| `fluent-syntax` 0.12 | the parser of `.ftl` of Project Fluent (the format of 23.1); only the parser and its AST, not `fluent-bundle`: the formatting is done by the host | Apache-2.0 OR MIT |
| `intl_pluralrules` 7 | the CLDR plural rules, the same crate `fluent-bundle` uses; here it only fills the tables | Apache-2.0 OR MIT |
| `unic-langid` 0.9 | parses and canonicalizes a language tag (`pt_br` is `pt-BR`); already a dependency of `intl_pluralrules` | MIT OR Apache-2.0 |

## Check

    cargo nextest run -p rachi-i18n

`tests/catalogs.rs` writes catalogs into a temporary directory: a missing id in either full language, other
arguments, an extra id in a third language, broken syntax with file and line, an id in two files, selectors in a
language without rules, the chain `pt-BR`, `pt`, `en`, Russian and English plural forms, a missing id, a broken
message that gives way to English, two roots, the JSON form. The hosts are tested where they live:
`tools/rachi/tests/i18n.rs`, `tools/rachi/tests/shell_i18n.rs`, `qml/tests/tst_i18n.qml`, `qml/gallery/tst_gallery.qml`,
`apps/rachi-core-qml`.
