use rachi_agent::ExitCode;
use rachi_wallpaper::Query;
use rachi_wallpaper_net::ErrorKind;
use rachi_wallpaper_net::sources::{
    PexelsKey, SourceKind, WallhavenSearch, classify_url, item_key, normalise_url,
    parse_pexels_photo, parse_pexels_search, parse_pinterest, parse_wallhaven_search,
    parse_wallhaven_wallpaper, parse_zastavok, parse_zastavok_listing, url_key, zastavok_slug,
};
use serde_json::Value;

fn fixture(name: &str) -> String {
    let path = format!(
        "{}/tests/fixtures/sources/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path}: {error}"))
}

fn json(name: &str) -> Value {
    serde_json::from_str(&fixture(name)).unwrap()
}

fn search(text: &str) -> WallhavenSearch {
    WallhavenSearch {
        query: text.into(),
        atleast: None,
        ratios: None,
        sorting: "toplist".into(),
        general: true,
        anime: false,
        ai_art: false,
    }
}

#[test]
fn wallhaven_search_url() {
    let url = WallhavenSearch {
        atleast: Some("3840x2160".into()),
        ratios: Some("16x9".into()),
        anime: true,
        general: false,
        ai_art: true,
        sorting: "random".into(),
        ..search("a b")
    }
    .url(2);
    assert!(url.starts_with("https://wallhaven.cc/api/v1/search?q=a+b&"));
    for part in [
        "purity=100",
        "categories=010",
        "atleast=3840x2160",
        "ratios=16x9",
        "sorting=random",
        "order=desc",
        "page=2",
        "ai_art_filter=0",
    ] {
        assert!(url.contains(part), "{part} in {url}");
    }
    let plain = search("x").url(1);
    assert!(plain.contains("categories=100"));
    assert!(!plain.contains("atleast") && !plain.contains("ratios") && !plain.contains("ai_art"));
}

#[test]
fn wallhaven_search_follows_the_query() {
    let query = Query {
        source: "wallhaven".into(),
        q: "fog".into(),
        genre: "nature".into(),
        atleast: Some("2560x1440".into()),
        ratios: None,
        sorting: "views".into(),
        limit: 5,
        anime: false,
        general: true,
        ai_art: false,
    };
    let url = WallhavenSearch::for_query(&query).url(1);
    assert!(
        url.contains("q=fog") && url.contains("atleast=2560x1440") && url.contains("sorting=views")
    );
}

#[test]
fn wallhaven_detail_tags_and_licence() {
    let item = parse_wallhaven_wallpaper(&json("wallhaven_w.json")).unwrap();
    assert_eq!(item.slug, "wallhaven-fake01");
    assert_eq!(item.author.as_deref(), Some("fake-author"));
    assert_eq!(item.licence, "unknown");
    assert_eq!(
        item.outbound_link.as_deref(),
        Some("https://example.invalid/work/1")
    );
    assert_eq!((item.width, item.height), (Some(3840), Some(2160)));
    assert_eq!(
        item.extra["tags"],
        serde_json::json!(["example tag", "second example"])
    );
    assert_eq!(item_key(&item), "wallhaven:fake01");
}

#[test]
fn wallhaven_answers_without_data_are_not_found() {
    let error = parse_wallhaven_wallpaper(&serde_json::json!({"data": {}})).unwrap_err();
    assert_eq!(error.kind, ErrorKind::NotFound);
    assert!(parse_wallhaven_search(&serde_json::json!({})).is_err());
}

#[test]
fn wallhaven_search_ids_and_last_page() {
    let (ids, last) = parse_wallhaven_search(&json("wallhaven_search.json")).unwrap();
    assert_eq!((ids, last), (vec!["fake01".into(), "fake02".into()], 3));
}

#[test]
fn pexels_photo_credit() {
    let item = parse_pexels_photo(&json("pexels_photo.json")).unwrap();
    assert_eq!(item.licence, "Pexels License");
    assert_eq!(item.author.as_deref(), Some("Fake Author"));
    assert_eq!(item.title, "Example title of a photo");
    assert_eq!(
        item.image_url,
        "https://example.invalid/photos/9001/original.jpeg"
    );
    assert_eq!(item_key(&item), "pexels:9001");
    let items = parse_pexels_search(&json("pexels_search.json")).unwrap();
    let slugs: Vec<&str> = items.iter().map(|item| item.slug.as_str()).collect();
    assert_eq!(slugs, ["pexels-1", "pexels-2"]);
    assert_eq!(items[0].title, "One");
    assert_eq!(items[1].title, "Example two");
}

#[test]
fn pexels_key_missing_is_auth_required() {
    for value in [None, Some(String::new()), Some("  ".into())] {
        let error = PexelsKey::from_value(value).unwrap_err();
        assert_eq!(error.id(), "auth.required");
        assert_eq!(error.code(), ExitCode::AuthRequired);
        assert_eq!(error.code() as u8, 3);
    }
    let key = PexelsKey::from_value(Some("secret-value".into())).unwrap();
    assert_eq!(key.header(), ("Authorization", "secret-value"));
    assert!(!format!("{key:?}").contains("secret-value"));
}

#[test]
fn zastavok_page_title_and_4k_link() {
    let url = "https://zastavok.net/example/9001.html";
    let item = parse_zastavok(&fixture("zastavok_page.html"), url).unwrap();
    assert_eq!(
        item.image_url,
        "https://zastavok.net/download/9001/3840x2160/"
    );
    assert_eq!((item.width, item.height), (Some(3840), Some(2160)));
    assert_eq!(item.title, "Example title");
    assert_eq!(
        item.fallback_urls,
        ["https://zastavok.net/thumbs/9001_small.jpg"]
    );
    assert_eq!(item.slug, "zastavok-9001");
    assert_eq!(item_key(&item), format!("zastavok:{url}"));
}

#[test]
fn zastavok_page_without_links_is_not_found() {
    let error = parse_zastavok("<html></html>", "https://zastavok.net/a/1234.html").unwrap_err();
    assert_eq!(error.kind, ErrorKind::NotFound);
}

#[test]
fn zastavok_listing_links() {
    let (pages, next) = parse_zastavok_listing(
        &fixture("zastavok_listing.html"),
        "https://zastavok.net/example/",
    );
    let urls: Vec<&str> = pages.iter().map(|page| page.url.as_str()).collect();
    assert_eq!(
        urls,
        [
            "https://zastavok.net/example/1001.html",
            "https://zastavok.net/other/66581-example_slug.html",
            "https://zastavok.net/example/1002.html",
        ]
    );
    assert_eq!(
        next.as_deref(),
        Some("https://zastavok.net/example/page/2/")
    );
}

#[test]
fn zastavok_listing_numbered_pages() {
    let html = r#"<a href="/3840x2160/2/">2</a><a href="/3840x2160/3/">3</a><a href="/cat/66581-x.html">w</a>"#;
    let (pages, next) = parse_zastavok_listing(html, "https://zastavok.net/3840x2160/");
    assert_eq!(next.as_deref(), Some("https://zastavok.net/3840x2160/2/"));
    assert_eq!(pages.len(), 1);
    let (_, after) = parse_zastavok_listing(html, "https://zastavok.net/3840x2160/2/");
    assert_eq!(after.as_deref(), Some("https://zastavok.net/3840x2160/3/"));
}

#[test]
fn zastavok_slug_of_a_page() {
    assert_eq!(
        zastavok_slug("https://zastavok.net/a/66581-x.html"),
        "zastavok-66581"
    );
    assert_eq!(zastavok_slug("https://zastavok.net/a/"), "zastavok-0");
}

#[test]
fn pinterest_pin_original_image() {
    let item = parse_pinterest(
        &fixture("pinterest_pin.html"),
        "https://www.pinterest.com/pin/12345/",
    )
    .unwrap();
    let original = "https://i.pinimg.com/originals/fa/ke/00/fake.jpg";
    assert_eq!(item.image_url, original);
    assert_eq!(
        item.fallback_urls,
        ["https://i.pinimg.com/736x/fa/ke/00/fake.jpg"]
    );
    assert_eq!(
        item.outbound_link.as_deref(),
        Some("https://example.invalid/artwork/xyz")
    );
    assert_eq!(item.title, "Example pin title");
    assert_eq!(item.slug, "pin-12345");
    assert_eq!(item_key(&item), "pinterest:12345");
}

#[test]
fn pinterest_without_image_is_not_found() {
    let error = parse_pinterest("<html></html>", "https://www.pinterest.com/pin/1/").unwrap_err();
    assert_eq!(error.kind, ErrorKind::NotFound);
}

#[test]
fn pinterest_preview_becomes_the_original_without_json() {
    let html = r#"<meta property="og:image" content="https://i.pinimg.com/736x/a/b.jpg"><title>Name - Pinterest</title>"#;
    let item = parse_pinterest(html, "https://pinterest.de/de/pin/7/").unwrap();
    assert_eq!(item.image_url, "https://i.pinimg.com/originals/a/b.jpg");
    assert_eq!(item.title, "Name");
}

#[test]
fn classify_url_kinds() {
    let kind = |url: &str| classify_url(url).unwrap();
    assert_eq!(
        kind("https://wallhaven.cc/w/abc123"),
        (SourceKind::Wallhaven, "abc123".into())
    );
    assert_eq!(
        kind("https://w.wallhaven.cc/full/ab/wallhaven-abc123.jpg"),
        (SourceKind::Wallhaven, "abc123".into())
    );
    assert_eq!(
        kind("https://www.pexels.com/photo/misty-lake-9876/"),
        (SourceKind::Pexels, "9876".into())
    );
    assert_eq!(
        kind("https://www.pexels.com/de-de/photo/9876"),
        (SourceKind::Pexels, "9876".into())
    );
    assert_eq!(
        kind("https://www.pinterest.com/pin/12345/"),
        (SourceKind::Pinterest, "12345".into())
    );
    assert_eq!(
        kind("https://www.pinterest.co.uk/pin/12345/").0,
        SourceKind::Pinterest
    );
    assert_eq!(
        kind("https://zastavok.net/fog/1234.html").0,
        SourceKind::Zastavok
    );
    assert_eq!(kind("https://example.org/a/b.PNG").0, SourceKind::Direct);
    assert_eq!(kind("https://zastavok.net/a/b.jpg").0, SourceKind::Direct);
}

#[test]
fn classify_url_rejects_the_unsupported() {
    for url in [
        "https://example.org/page",
        "https://www.pinterest.com/someone/board/",
        "https://pin.it/abc",
        "ftp://example.org/y.jpg",
        "https://wallhaven.cc/search?q=x",
        "https://www.pexels.com/search/fog/",
        "https://zastavok.net/fog/",
        "not a url",
    ] {
        let error = classify_url(url).unwrap_err();
        assert_eq!(error.kind, ErrorKind::NotFound, "{url}");
    }
}

#[test]
fn keys_normalise_and_deduplicate() {
    assert_eq!(
        normalise_url("HTTPS://Example.INVALID/a.jpg#top"),
        "https://example.invalid/a.jpg"
    );
    assert_eq!(url_key(SourceKind::Wallhaven, "abc"), "wallhaven:abc");
    assert_eq!(
        url_key(SourceKind::Direct, "HTTPS://Example.invalid/a.jpg"),
        "url:https://example.invalid/a.jpg"
    );
    assert_eq!(
        url_key(SourceKind::Zastavok, "https://Zastavok.net/a/1234.html#x"),
        "zastavok:https://zastavok.net/a/1234.html"
    );
}
