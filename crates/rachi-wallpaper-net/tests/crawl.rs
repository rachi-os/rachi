//! `Fetcher::crawl_zastavok` over a fake network: listing pages to picture pages, robots.txt, the limit.

use std::fs;
use std::path::Path;

use rachi_wallpaper::object_store::read_state;
use rachi_wallpaper::{Filter, Query};
use rachi_wallpaper_net::testing::{Call, FakeImaging, FakeWeb, fake_image};
use rachi_wallpaper_net::{FetchOptions, Fetcher, PullOptions, Status};

const CATEGORY: &str = "https://zastavok.net/example/";
const SECOND_LISTING: &str = "https://zastavok.net/example/page/2/";

fn fixture(name: &str) -> String {
    let path = format!(
        "{}/tests/fixtures/sources/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path}: {error}"))
}

fn page_url(number: u32) -> String {
    format!("https://zastavok.net/example/{number}.html")
}

fn web() -> FakeWeb {
    let mut web = FakeWeb::new()
        .with(CATEGORY, fixture("zastavok_crawl_listing_1.html"))
        .with(SECOND_LISTING, fixture("zastavok_crawl_listing_2.html"));
    for (number, hash) in [
        (1001, 0x0f0f_0f0f_0f0f_0f0f),
        (1003, 0xf0f0_f0f0_f0f0_f0f0),
        (1004, 0x00ff_00ff_00ff_00ff),
    ] {
        let html = fixture("zastavok_page.html").replace("9001", &number.to_string());
        web = web.with(&page_url(number), html).with(
            &format!("https://zastavok.net/download/{number}/3840x2160/"),
            fake_image(3840, 2160, hash, &number.to_string()),
        );
    }
    web
}

/// The pages of the listing that say 4K: the small one is never followed.
fn four_k() -> FetchOptions {
    FetchOptions {
        min_size: Some((3840, 2160)),
        ..FetchOptions::default()
    }
}

fn fetcher(root: &Path, web: FakeWeb) -> Fetcher<FakeWeb, FakeImaging> {
    let filter = Filter {
        exclude_tags: Vec::new(),
        exclude_exact_tags: Vec::new(),
        exclude_name_words: Vec::new(),
    };
    Fetcher::new(root, web, FakeImaging, filter, None)
}

fn fetched(fetcher: &Fetcher<FakeWeb, FakeImaging>, kind: Call) -> Vec<String> {
    fetcher
        .web()
        .calls()
        .iter()
        .filter(|(call, _)| *call == kind)
        .map(|(_, url)| url.clone())
        .collect()
}

#[test]
fn crawl_follows_listing_to_pages() {
    let root = tempfile::tempdir().unwrap();
    let mut fetcher = fetcher(root.path(), web());
    let results = fetcher
        .crawl_zastavok(CATEGORY, 10, &four_k())
        .expect("the crawl runs");
    let stored: Vec<_> = results
        .iter()
        .filter(|result| result.status == Status::New)
        .filter_map(|result| result.slug.clone())
        .collect();
    assert_eq!(stored, ["zastavok-1001", "zastavok-1003", "zastavok-1004"]);
    let pages = fetched(&fetcher, Call::Get);
    assert!(pages.contains(&SECOND_LISTING.to_owned()), "{pages:?}");
    assert!(
        !pages.contains(&page_url(1002)),
        "a listing link under --atleast is not followed: {pages:?}"
    );
    assert_eq!(fetched(&fetcher, Call::Download).len(), 3);
}

#[test]
fn crawl_limit_counts_followed_pages_and_known_ones_cost_nothing() {
    let root = tempfile::tempdir().unwrap();
    let options = four_k();
    let mut first = fetcher(root.path(), web());
    first.crawl_zastavok(CATEGORY, 1, &options).unwrap();
    assert_eq!(fetched(&first, Call::Download).len(), 1);
    let mut second = fetcher(root.path(), web());
    let results = second.crawl_zastavok(CATEGORY, 1, &options).unwrap();
    assert_eq!(results[0].status, Status::Skipped);
    assert_eq!(results[0].reason.as_deref(), Some("already known"));
    assert_eq!(
        results.iter().filter(|r| r.status == Status::New).count(),
        1
    );
    assert!(!fetched(&second, Call::Get).contains(&page_url(1001)));
}

#[test]
fn crawl_respects_robots() {
    let root = tempfile::tempdir().unwrap();
    let mut all = fetcher(root.path(), web().with_robots_forbidding());
    let error = all
        .crawl_zastavok(CATEGORY, 10, &FetchOptions::default())
        .expect_err("a forbidden category stops the crawl");
    assert!(
        error.message().contains("robots.txt"),
        "{}",
        error.message()
    );
    assert!(fetched(&all, Call::Get).is_empty());
    assert!(fetched(&all, Call::Download).is_empty());

    let mut some = fetcher(
        root.path(),
        web().with_robots_forbidding_prefix("https://zastavok.net/example/1003"),
    );
    let results = some.crawl_zastavok(CATEGORY, 10, &four_k()).unwrap();
    let requested = fetched(&some, Call::Get);
    assert!(!requested.contains(&page_url(1003)), "{requested:?}");
    let failed: Vec<_> = results
        .iter()
        .filter(|result| result.status == Status::Failed)
        .collect();
    assert_eq!(failed.len(), 1);
    assert_eq!(failed[0].slug.as_deref(), Some("zastavok-1003"));
}

#[test]
fn crawl_refuses_another_host() {
    let root = tempfile::tempdir().unwrap();
    let mut fetcher = fetcher(root.path(), web());
    let error = fetcher
        .crawl_zastavok(
            "https://example.invalid/example/",
            10,
            &FetchOptions::default(),
        )
        .expect_err("not zastavok.net");
    assert_eq!(error.id(), "input.invalid");
    assert!(fetcher.web().calls().is_empty());
}

fn crawl_query(limit: u32) -> Query {
    Query {
        source: "zastavok".to_owned(),
        q: CATEGORY.to_owned(),
        genre: "landscape".to_owned(),
        atleast: Some("3840x2160".to_owned()),
        ratios: None,
        sorting: String::new(),
        limit,
        anime: false,
        general: true,
        ai_art: false,
    }
}

#[test]
fn pull_runs_a_crawl_entry_through_the_crawl() {
    let root = tempfile::tempdir().unwrap();
    let mut fetcher = fetcher(root.path(), web());
    let summary = fetcher
        .pull(&[crawl_query(2)], &PullOptions::default())
        .unwrap();
    let (name, genre) = &summary.genres[0];
    assert_eq!(name, "landscape");
    assert_eq!(genre.new.len(), 2);
    assert!(genre.failed.is_empty(), "{:?}", genre.failed);
    assert_eq!(genre.new[0]["id"], "zastavok/zastavok-1001");
    assert_eq!(fetched(&fetcher, Call::Download).len(), 2);
    assert!(
        read_state(root.path())["queries"]["landscape/zastavok/https://zastavok.net/example/"]["done"]
            == true
    );
}

#[test]
fn pull_dry_run_of_a_crawl_entry_requests_no_picture() {
    let root = tempfile::tempdir().unwrap();
    let mut fetcher = fetcher(root.path(), web());
    let options = PullOptions {
        dry_run: true,
        ..PullOptions::default()
    };
    let summary = fetcher.pull(&[crawl_query(2)], &options).unwrap();
    assert_eq!(summary.genres[0].1.new.len(), 2);
    assert!(fetched(&fetcher, Call::Download).is_empty());
    assert!(!fetched(&fetcher, Call::Get).contains(&page_url(1001)));
}

#[test]
fn pull_crawl_entry_on_a_disallowed_category_is_a_failed_row() {
    let root = tempfile::tempdir().unwrap();
    let mut fetcher = fetcher(root.path(), web().with_robots_forbidding());
    let summary = fetcher
        .pull(&[crawl_query(2)], &PullOptions::default())
        .unwrap();
    let failed = &summary.genres[0].1.failed;
    assert_eq!(failed.len(), 1);
    assert!(failed[0]["error"].as_str().unwrap().contains("robots.txt"));
    assert!(fetched(&fetcher, Call::Get).is_empty());
}
