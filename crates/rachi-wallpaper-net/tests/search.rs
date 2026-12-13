use std::fs;

use rachi_wallpaper::Query;
use rachi_wallpaper_net::fetch::search_candidates;
use rachi_wallpaper_net::sources::{WallhavenSearch, pexels_search_url};
use rachi_wallpaper_net::testing::{Call, FakeWeb};

fn fixture(name: &str) -> String {
    let path = format!(
        "{}/tests/fixtures/sources/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path}: {error}"))
}

fn query(source: &str) -> Query {
    Query {
        source: source.to_owned(),
        q: "forest".to_owned(),
        genre: String::new(),
        atleast: None,
        ratios: None,
        sorting: "toplist".to_owned(),
        limit: 10,
        anime: false,
        general: true,
        ai_art: false,
    }
}

fn wallhaven_web(query: &Query) -> FakeWeb {
    let search = WallhavenSearch::for_query(query);
    (1..=3).fold(FakeWeb::new(), |web, page| {
        web.with(&search.url(page), fixture("wallhaven_search.json"))
    })
}

#[test]
fn search_wallhaven_stops_at_the_limit_without_more_pages() {
    let query = query("wallhaven");
    let mut web = wallhaven_web(&query);
    let found = search_candidates(&mut web, None, &query, 1).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].slug, "wallhaven-fake01");
    assert_eq!(found[0].key, "wallhaven:fake01");
    assert_eq!(web.count(Call::Get), 1);
}

#[test]
fn search_wallhaven_reads_the_next_page_for_a_bigger_limit() {
    let query = query("wallhaven");
    let mut web = wallhaven_web(&query);
    let found = search_candidates(&mut web, None, &query, 3).unwrap();
    assert_eq!(found.len(), 3);
    assert_eq!(web.count(Call::Get), 2);
}

#[test]
fn search_pexels_without_a_key_needs_auth() {
    let mut web = FakeWeb::new();
    let error = search_candidates(&mut web, None, &query("pexels"), 5).unwrap_err();
    assert_eq!(error.id(), "auth.required");
    assert!(web.calls().is_empty());
}

#[test]
fn search_pexels_gives_items_up_to_the_limit() {
    let mut web = FakeWeb::new().with(
        &pexels_search_url("forest", 1),
        fixture("pexels_search.json"),
    );
    let found = search_candidates(&mut web, Some("key"), &query("pexels"), 1).unwrap();
    assert_eq!(found.len(), 1);
    assert!(found[0].key.starts_with("pexels:"));
}
