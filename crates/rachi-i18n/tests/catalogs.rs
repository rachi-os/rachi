//! The catalogs on disk: the check of the languages against each other, the fallback chain, and the text a
//! host shows, plural forms included. Every test writes its own tree into a temporary directory.

use std::fs;
use std::path::PathBuf;

use rachi_i18n::{FULL_LANGUAGES, Tree, catalog, check};
use serde_json::{Map, Value, json};
use tempfile::TempDir;

const EN: &str = "greeting = Hello, { $name }!\n\
pages = { $count ->\n    [one] { $count } page\n   *[other] { $count } pages\n}\n\
only-english = Only English\n";
const RU: &str = "greeting = Привет, { $name }!\n\
pages = { $count ->\n    [one] { $count } страница\n    [few] { $count } страницы\n   *[many] { $count } страниц\n}\n\
only-english = Только английский\n";

fn tree_of(files: &[(&str, &str)]) -> (TempDir, Tree) {
    let directory = TempDir::new().unwrap();
    for (name, text) in files {
        let file = directory.path().join(name);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }
    let tree = Tree::read(&[directory.path().to_owned()]);
    (directory, tree)
}

fn arguments(value: Value) -> Map<String, Value> {
    value.as_object().unwrap().clone()
}

fn said(problems: &[rachi_i18n::Problem]) -> Vec<String> {
    problems
        .iter()
        .map(|problem| format!("{} {}: {}", problem.locale, problem.id, problem.message))
        .collect()
}

#[test]
fn whole_catalogs_hold() {
    let (_directory, tree) = tree_of(&[("en/shell.ftl", EN), ("ru/shell.ftl", RU)]);
    assert_eq!(said(&check(&tree, &FULL_LANGUAGES)), Vec::<String>::new());
}

#[test]
fn every_full_language_has_every_id() {
    let ru = RU.replace(
        "only-english = Только английский\n",
        "only-russian = Только русский\n",
    );
    let (_directory, tree) = tree_of(&[("en/shell.ftl", EN), ("ru/shell.ftl", &ru)]);
    assert_eq!(
        said(&check(&tree, &FULL_LANGUAGES)),
        ["en only-russian: missing", "ru only-english: missing"]
    );
}

#[test]
fn a_full_language_without_a_catalog_is_a_problem() {
    let (_directory, tree) = tree_of(&[("en/shell.ftl", EN)]);
    let problems = said(&check(&tree, &FULL_LANGUAGES));
    assert!(
        problems.contains(&"ru : no catalog for this language".to_owned()),
        "{problems:?}"
    );
}

#[test]
fn a_message_names_the_same_arguments_in_every_language() {
    let ru = RU.replace("Привет, { $name }!", "Привет, { $user }!");
    let (_directory, tree) = tree_of(&[("en/shell.ftl", EN), ("ru/shell.ftl", &ru)]);
    assert_eq!(
        said(&check(&tree, &FULL_LANGUAGES)),
        ["ru greeting: names the arguments [$user], the en catalog names [$name]"]
    );
}

#[test]
fn another_language_may_lack_ids_but_not_add_them() {
    let (_directory, tree) = tree_of(&[
        ("en/shell.ftl", EN),
        ("ru/shell.ftl", RU),
        (
            "de/shell.ftl",
            "greeting = Hallo, { $name }!\nextra = Mehr\n",
        ),
    ]);
    assert_eq!(
        said(&check(&tree, &FULL_LANGUAGES)),
        ["de extra: not in the en catalog"]
    );
}

#[test]
fn broken_syntax_and_a_bad_directory_are_problems_with_the_file() {
    let (_directory, tree) = tree_of(&[
        ("en/shell.ftl", EN),
        ("ru/shell.ftl", &format!("{RU}broken = {{ $name\n")),
        ("not a tag/shell.ftl", EN),
    ]);
    let problems = check(&tree, &FULL_LANGUAGES);
    assert_eq!(problems.len(), 2, "{problems:?}");
    assert!(problems[0].file.ends_with("not a tag"), "{problems:?}");
    assert!(problems[1].file.ends_with("ru/shell.ftl"), "{problems:?}");
    assert!(problems[1].message.starts_with("line 8: "), "{problems:?}");
}

#[test]
fn one_id_in_two_files_of_a_language_is_a_problem() {
    let (_directory, tree) = tree_of(&[
        ("en/shell.ftl", EN),
        ("en/other.ftl", "greeting = Again { $name }\n"),
        ("ru/shell.ftl", RU),
    ]);
    assert_eq!(
        said(&check(&tree, &FULL_LANGUAGES)),
        ["en greeting: declared in two files of one language"]
    );
}

#[test]
fn selectors_need_plural_rules_that_fit_the_table() {
    let (_directory, tree) = tree_of(&[
        ("en/shell.ftl", EN),
        ("ru/shell.ftl", RU),
        (
            "tlh/shell.ftl",
            "pages = { $count ->\n    [one] { $count } page\n   *[other] { $count } pages\n}\n",
        ),
    ]);
    let problems = said(&check(&tree, &FULL_LANGUAGES));
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(
        problems[0].starts_with("tlh : has selectors"),
        "{problems:?}"
    );
}

#[test]
fn the_chain_fills_what_a_locale_lacks() {
    let (_directory, tree) = tree_of(&[
        ("en/shell.ftl", EN),
        (
            "pt/shell.ftl",
            "greeting = Olá, { $name }!\nonly-english = Só inglês\n",
        ),
        ("pt-BR/shell.ftl", "greeting = Oi, { $name }!\n"),
    ]);
    let brazil = catalog(&tree, "pt_BR.UTF-8");
    assert_eq!(brazil.lang, "pt-BR");
    assert_eq!(brazil.chain, ["pt-BR", "pt", "en"]);
    let ann = arguments(json!({"name": "Ann"}));
    assert_eq!(brazil.format("greeting", &ann), "Oi, Ann!");
    assert_eq!(brazil.format("only-english", &ann), "Só inglês");
    // The English text keeps the English plural rules.
    assert_eq!(
        brazil.format("pages", &arguments(json!({"count": 21}))),
        "21 pages"
    );
    assert_eq!(
        brazil.format("pages", &arguments(json!({"count": 1}))),
        "1 page"
    );
    // A language nobody ships is English.
    let unknown = catalog(&tree, "tlh");
    assert_eq!(unknown.chain, ["tlh", "en"]);
    assert_eq!(unknown.format("greeting", &ann), "Hello, Ann!");
}

#[test]
fn plural_forms_follow_the_language() {
    let (_directory, tree) = tree_of(&[("en/shell.ftl", EN), ("ru/shell.ftl", RU)]);
    let russian = catalog(&tree, "ru");
    let pages = |count: u64| russian.format("pages", &arguments(json!({"count": count})));
    assert_eq!(
        [1, 2, 5, 11, 21, 104, 1000].map(pages),
        [
            "1 страница",
            "2 страницы",
            "5 страниц",
            "11 страниц",
            "21 страница",
            "104 страницы",
            "1000 страниц"
        ]
    );
    // No number, or not a whole one: the default variant, the placeholder as it is when nothing was given.
    assert_eq!(russian.format("pages", &Map::new()), "{ $count } страниц");
    assert_eq!(
        russian.format("pages", &arguments(json!({"count": 1.5}))),
        "1.5 страниц"
    );
}

#[test]
fn a_missing_id_is_the_id_and_a_missing_argument_stays_visible() {
    let (_directory, tree) = tree_of(&[("en/shell.ftl", EN)]);
    let english = catalog(&tree, "en");
    assert_eq!(english.format("no-such-id", &Map::new()), "no-such-id");
    assert_eq!(english.format("greeting", &Map::new()), "Hello, { $name }!");
}

#[test]
fn a_broken_catalog_gives_way_to_the_fallback_message_by_message() {
    let ru = "greeting = Привет, { $name\nonly-english = Только английский\n";
    let (_directory, tree) = tree_of(&[("en/shell.ftl", EN), ("ru/shell.ftl", ru)]);
    assert_eq!(tree.problems.len(), 1);
    let russian = catalog(&tree, "ru");
    let ann = arguments(json!({"name": "Ann"}));
    assert_eq!(russian.format("greeting", &ann), "Hello, Ann!");
    assert_eq!(russian.format("only-english", &ann), "Только английский");
}

#[test]
fn the_first_root_wins() {
    let first = TempDir::new().unwrap();
    let second = TempDir::new().unwrap();
    for (directory, text) in [(&first, "greeting = First { $name }\n"), (&second, EN)] {
        fs::create_dir_all(directory.path().join("en")).unwrap();
        fs::write(directory.path().join("en/shell.ftl"), text).unwrap();
    }
    let roots: Vec<PathBuf> = vec![
        first.path().to_owned(),
        second.path().to_owned(),
        "no-such-root".into(),
    ];
    let tree = Tree::read(&roots);
    assert!(tree.problems.is_empty(), "{:?}", tree.problems);
    let english = catalog(&tree, "en");
    assert_eq!(
        english.format("greeting", &arguments(json!({"name": "Ann"}))),
        "First Ann"
    );
    assert_eq!(english.format("only-english", &Map::new()), "Only English");
}

#[test]
fn the_json_form_is_what_the_hosts_read() {
    let (_directory, tree) = tree_of(&[("en/shell.ftl", EN)]);
    let value = serde_json::to_value(catalog(&tree, "en")).unwrap();
    assert_eq!(value["format"], 1);
    assert_eq!(value["lang"], "en");
    assert_eq!(value["messages"]["greeting"], "Hello, { $name }!");
    assert_eq!(
        value["messages"]["pages"],
        json!({"by": "count", "rules": "en", "other": "{ $count } pages",
               "when": {"one": "{ $count } page", "other": "{ $count } pages"}})
    );
    assert_eq!(value["plurals"]["en"].as_array().unwrap().len(), 200);
    assert_eq!(value["plurals"]["en"][1], "one");
}

#[test]
fn the_tree_knows_which_component_gave_a_message() {
    let (_directory, tree) = tree_of(&[
        ("en/shell.ftl", "first = First\nsecond = Second\n"),
        ("en/hub.ftl", "third = Third\nbroken = { $name\n"),
        ("ru/shell.ftl", "first = Первое\n"),
    ]);
    let ids = |locale: &str, component: &str| -> Vec<String> {
        tree.components[locale][component].iter().cloned().collect()
    };
    assert_eq!(ids("en", "shell"), ["first", "second"]);
    assert_eq!(ids("en", "hub"), ["third"]);
    assert_eq!(ids("ru", "shell"), ["first"]);
    assert!(!tree.components["ru"].contains_key("hub"));
}
