use rachi_launcher_core::{
    FrecencyStore, HALF_LIFE, Item, ItemKind, MatchQuality, Mode, Provider, ProviderError, Query,
    search,
};
use rachi_paths::UserPaths;

const DAY_MS: u64 = 24 * 3600 * 1000;

fn frecency_in(dir: &tempfile::TempDir, bound: usize) -> FrecencyStore {
    let home = dir.path().to_owned();
    let paths =
        UserPaths::from_lookup(|name| (name == "HOME").then(|| home.clone().into_os_string()))
            .unwrap();
    FrecencyStore::open(paths.launcher_frecency_file(), bound).unwrap()
}

fn item(title: &str) -> Item {
    Item {
        kind: ItemKind::App,
        title: title.to_owned(),
        subtitle: String::new(),
        icon_name: String::new(),
        action_id: format!("app:{title}"),
    }
}

struct Fixed {
    name: &'static str,
    modes: Vec<Mode>,
    answer: Result<Vec<Item>, ProviderError>,
}

impl Provider for Fixed {
    fn name(&self) -> &str {
        self.name
    }
    fn modes(&self) -> &[Mode] {
        &self.modes
    }
    fn query(&self, _query: &Query) -> Result<Vec<Item>, ProviderError> {
        self.answer.clone()
    }
}

#[test]
fn prefix_selects_mode() {
    let cases = [
        (">reload", Mode::Commands, "reload"),
        ("/todo.txt", Mode::Files, "todo.txt"),
        ("= 2 + 2", Mode::Calculator, "2 + 2"),
        ("@term", Mode::Windows, "term"),
        ("#firefox", Mode::Packages, "firefox"),
        (":smile", Mode::Emoji, "smile"),
        ("  firefox ", Mode::Default, "firefox"),
        ("", Mode::Default, ""),
    ];
    for (raw, mode, text) in cases {
        let query = Query::parse(raw);
        assert_eq!((query.mode, query.text.as_str()), (mode, text), "{raw:?}");
    }
    assert_eq!(Mode::Windows.prefix(), Some('@'));
    assert_eq!(Mode::Default.prefix(), None);
    assert_eq!(Query::parse("é").mode, Mode::Default);
}

#[test]
fn providers_answer_only_their_modes() {
    let dir = tempfile::tempdir().unwrap();
    let frecency = frecency_in(&dir, 10);
    let files = Fixed {
        name: "files",
        modes: vec![Mode::Files],
        answer: Ok(vec![item("a.txt")]),
    };
    let apps = Fixed {
        name: "apps",
        modes: vec![Mode::Default],
        answer: Ok(vec![item("alpha")]),
    };
    let providers: [&dyn Provider; 2] = [&files, &apps];
    let default = search(&Query::parse("a"), &providers, &frecency, 0);
    assert_eq!(default.items, vec![item("alpha")]);
    let files_only = search(&Query::parse("/a"), &providers, &frecency, 0);
    assert_eq!(files_only.items, vec![item("a.txt")]);
}

#[test]
fn match_quality_orders_prefix_word_start_substring() {
    assert_eq!(MatchQuality::of("Firefox", "fire"), MatchQuality::Prefix);
    assert_eq!(
        MatchQuality::of("Mozilla Firefox", "fire"),
        MatchQuality::WordStart
    );
    assert_eq!(
        MatchQuality::of("Campfire", "fire"),
        MatchQuality::Substring
    );
    assert_eq!(MatchQuality::of("Terminal", "fire"), MatchQuality::None);
    assert!(MatchQuality::Prefix > MatchQuality::WordStart);
    assert!(MatchQuality::WordStart > MatchQuality::Substring);
}

#[test]
fn ranking_prefers_frequent_and_prefix_match() {
    let dir = tempfile::tempdir().unwrap();
    let mut frecency = frecency_in(&dir, 10);
    let now = 100 * DAY_MS;
    let provider = Fixed {
        name: "apps",
        modes: vec![Mode::Default],
        answer: Ok(vec![
            item("Campfire"),
            item("Fire Tool"),
            item("Firefox"),
            item("Fireplace"),
        ]),
    };
    let providers: [&dyn Provider; 1] = [&provider];
    let query = Query::parse("fire");

    let titles = |frecency: &FrecencyStore| -> Vec<String> {
        search(&query, &providers, frecency, now)
            .items
            .into_iter()
            .map(|row| row.title)
            .collect()
    };
    assert_eq!(
        titles(&frecency),
        ["Fire Tool", "Firefox", "Fireplace", "Campfire"]
    );

    for _ in 0..5 {
        frecency.record_use("app:Fireplace", now).unwrap();
    }
    let frequent_first = titles(&frecency);
    assert_eq!(
        frequent_first[0], "Fireplace",
        "same quality, more used goes first"
    );

    for _ in 0..50 {
        frecency.record_use("app:Campfire", now).unwrap();
    }
    let after = titles(&frecency);
    let position = |title: &str| {
        after
            .iter()
            .position(|candidate| candidate == title)
            .unwrap()
    };
    assert!(
        position("Firefox") < position("Campfire"),
        "a prefix hit beats a much-used substring hit"
    );
    assert!(
        position("Campfire") == 3,
        "without a prefix hit it still comes after the unused prefix hits"
    );
}

#[test]
fn provider_failure_does_not_drop_other_results() {
    let dir = tempfile::tempdir().unwrap();
    let frecency = frecency_in(&dir, 10);
    let broken = Fixed {
        name: "files",
        modes: vec![Mode::Default],
        answer: Err(ProviderError::Failed("no index".to_owned())),
    };
    let down = Fixed {
        name: "windows",
        modes: vec![Mode::Default],
        answer: Err(ProviderError::Unavailable("wmd is down".to_owned())),
    };
    let apps = Fixed {
        name: "apps",
        modes: vec![Mode::Default],
        answer: Ok(vec![item("Firefox")]),
    };
    let providers: [&dyn Provider; 3] = [&broken, &apps, &down];
    let outcome = search(&Query::parse("fire"), &providers, &frecency, 0);
    assert_eq!(outcome.items, vec![item("Firefox")]);
    let names: Vec<&str> = outcome
        .failures
        .iter()
        .map(|failure| failure.provider.as_str())
        .collect();
    assert_eq!(names, ["files", "windows"]);
    assert_eq!(
        outcome.failures[0].error,
        ProviderError::Failed("no index".to_owned())
    );
}

#[test]
fn frecency_survives_restart() {
    let dir = tempfile::tempdir().unwrap();
    let mut first = frecency_in(&dir, 10);
    first.record_use("app:a", 1000).unwrap();
    first.record_use("app:a", 2000).unwrap();
    let before = first.score("app:a", 2000);
    drop(first);
    let second = frecency_in(&dir, 10);
    assert_eq!(second.len(), 1);
    assert_eq!(second.score("app:a", 2000), before);
    assert_eq!(second.score("app:unknown", 2000), 0.0);
}

#[test]
fn frecency_is_bounded_and_drops_the_lowest_score() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = frecency_in(&dir, 3);
    store.record_use("app:old", 0).unwrap();
    store.record_use("app:b", 50 * DAY_MS).unwrap();
    store.record_use("app:b", 50 * DAY_MS).unwrap();
    store.record_use("app:c", 50 * DAY_MS).unwrap();
    store.record_use("app:d", 50 * DAY_MS).unwrap();
    assert_eq!(store.len(), 3);
    assert_eq!(store.score("app:old", 50 * DAY_MS), 0.0);
    assert!(store.score("app:b", 50 * DAY_MS) > store.score("app:c", 50 * DAY_MS));
    assert_eq!(frecency_in(&dir, 3).len(), 3);
}

#[test]
fn frecency_halves_every_half_life_and_ignores_a_clock_that_went_back() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = frecency_in(&dir, 10);
    store.record_use("app:a", 1000).unwrap();
    store.record_use("app:a", 1000).unwrap();
    let half_life_ms = HALF_LIFE.as_millis() as u64;
    assert!((store.score("app:a", 1000) - 2.0).abs() < 1e-9);
    assert!((store.score("app:a", 1000 + half_life_ms) - 1.0).abs() < 1e-9);
    assert!((store.score("app:a", 1000 + 2 * half_life_ms) - 0.5).abs() < 1e-9);
    assert!((store.score("app:a", 0) - 2.0).abs() < 1e-9);
}

#[test]
fn corrupt_and_newer_files_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("frecency.json");
    std::fs::write(&path, "not json").unwrap();
    assert!(FrecencyStore::open(&path, 10).is_err());
    std::fs::write(&path, r#"{"schemaVersion": 99, "records": {}}"#).unwrap();
    assert!(FrecencyStore::open(&path, 10).is_err());
}
