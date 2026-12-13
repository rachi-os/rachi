//! The query runner (`Fetcher::pull`) over a fake network: resume state, `--again`, `--dry-run`, `--limit`.

use std::path::Path;

use rachi_wallpaper::object_store::read_state;
use rachi_wallpaper::{Filter, Query};
use rachi_wallpaper_net::sources::pexels_search_url;
use rachi_wallpaper_net::testing::{Call, FakeImaging, FakeWeb, fake_image};
use rachi_wallpaper_net::{Fetcher, PullOptions, PullSummary};

const PHOTOS: [(u32, u64); 3] = [
    (1, 0x0f0f_0f0f_0f0f_0f0f),
    (2, 0xf0f0_f0f0_f0f0_f0f0),
    (3, 0x00ff_00ff_00ff_00ff),
];

fn search_answer() -> String {
    let photos: Vec<String> = PHOTOS
        .iter()
        .map(|(id, _)| {
            format!(
                r#"{{"id": {id}, "width": 4000, "height": 2500, "url": "https://example.invalid/photo/{id}/",
                "photographer": "Fake", "alt": "", "src": {{"original": "https://example.invalid/photos/{id}.jpeg"}}}}"#
            )
        })
        .collect();
    format!(r#"{{"photos": [{}]}}"#, photos.join(","))
}

fn web() -> FakeWeb {
    PHOTOS.iter().fold(
        FakeWeb::new()
            .with(&pexels_search_url("forest", 1), search_answer())
            .with(&pexels_search_url("forest", 2), r#"{"photos": []}"#),
        |web, (id, hash)| {
            web.with(
                &format!("https://example.invalid/photos/{id}.jpeg"),
                fake_image(3840, 2160, *hash, &id.to_string()),
            )
        },
    )
}

fn query(limit: u32) -> Query {
    Query {
        source: "pexels".to_owned(),
        q: "forest".to_owned(),
        genre: "landscape".to_owned(),
        atleast: None,
        ratios: None,
        sorting: "toplist".to_owned(),
        limit,
        anime: false,
        general: true,
        ai_art: false,
    }
}

fn fetcher(root: &Path) -> Fetcher<FakeWeb, FakeImaging> {
    let filter = Filter {
        exclude_tags: Vec::new(),
        exclude_exact_tags: Vec::new(),
        exclude_name_words: Vec::new(),
    };
    Fetcher::new(root, web(), FakeImaging, filter, Some("key".to_owned()))
}

fn pull(root: &Path, limit: u32, options: &PullOptions) -> (PullSummary, usize) {
    let mut fetcher = fetcher(root);
    let summary = fetcher.pull(&[query(limit)], options).unwrap();
    (summary, fetcher.web().count(Call::Download))
}

fn counts(summary: &PullSummary) -> (usize, usize, usize) {
    let bucket = &summary.genres[0].1;
    (bucket.new.len(), bucket.skipped.len(), bucket.failed.len())
}

fn options() -> PullOptions {
    PullOptions::default()
}

#[test]
fn pull_skips_finished_queries() {
    let root = tempfile::tempdir().unwrap();
    let (first, downloads) = pull(root.path(), 3, &options());
    assert_eq!(counts(&first), (3, 0, 0));
    assert_eq!(downloads, 3);
    let state = read_state(root.path());
    assert_eq!(
        state["queries"]["landscape/pexels/forest"]["done"],
        serde_json::json!(true)
    );
    let (second, downloads) = pull(root.path(), 3, &options());
    assert!(second.notes.iter().any(|note| note.contains("finished")));
    assert_eq!(counts(&second), (0, 0, 0));
    assert_eq!(downloads, 0);
}

#[test]
fn pull_again_repeats() {
    let root = tempfile::tempdir().unwrap();
    pull(root.path(), 3, &options());
    let again = PullOptions {
        again: true,
        ..options()
    };
    let (repeat, downloads) = pull(root.path(), 3, &again);
    assert_eq!(counts(&repeat), (0, 3, 0));
    assert_eq!(repeat.genres[0].1.skipped[0]["reason"], "already known");
    assert_eq!(downloads, 0);
}

#[test]
fn pull_dry_run_downloads_nothing() {
    let root = tempfile::tempdir().unwrap();
    let dry = PullOptions {
        dry_run: true,
        ..options()
    };
    let (plan, downloads) = pull(root.path(), 3, &dry);
    assert_eq!(counts(&plan), (3, 0, 0));
    assert_eq!(plan.genres[0].1.new[0]["reason"], "would fetch");
    assert_eq!(plan.genres[0].1.new[0]["id"], "pexels/pexels-1");
    assert_eq!(downloads, 0);
    assert!(read_state(root.path()).is_empty());
    assert!(!root.path().join("local/inbox").exists());
}

#[test]
fn pull_limit_caps_query() {
    let root = tempfile::tempdir().unwrap();
    let capped = PullOptions {
        limit_cap: Some(1),
        ..options()
    };
    let (summary, downloads) = pull(root.path(), 3, &capped);
    assert_eq!(counts(&summary), (1, 0, 0));
    assert_eq!(downloads, 1);
}

#[test]
fn pull_failed_download_is_remembered_and_the_rest_goes_on() {
    let root = tempfile::tempdir().unwrap();
    let mut gone = fetcher(root.path());
    let broken = FakeWeb::new()
        .with(&pexels_search_url("forest", 1), search_answer())
        .with(&pexels_search_url("forest", 2), r#"{"photos": []}"#)
        .with(
            "https://example.invalid/photos/2.jpeg",
            fake_image(3840, 2160, PHOTOS[1].1, "2"),
        );
    *gone.web_mut() = broken;
    let summary = gone.pull(&[query(3)], &options()).unwrap();
    assert_eq!(counts(&summary), (1, 0, 2));
    let state = read_state(root.path());
    assert!(state["failed"]["pexels/pexels-1"]["error"].is_string());
    let (again, _) = pull(
        root.path(),
        3,
        &PullOptions {
            again: true,
            ..options()
        },
    );
    assert_eq!(counts(&again).0, 2);
    assert!(
        !read_state(root.path())["failed"]
            .as_object()
            .unwrap()
            .contains_key("pexels/pexels-1")
    );
}

#[test]
fn pull_query_failure_is_a_row_and_a_missing_pexels_key_a_note() {
    let root = tempfile::tempdir().unwrap();
    let mut unreachable = Fetcher::new(
        root.path(),
        FakeWeb::new(),
        FakeImaging,
        Filter {
            exclude_tags: Vec::new(),
            exclude_exact_tags: Vec::new(),
            exclude_name_words: Vec::new(),
        },
        None,
    );
    let summary = unreachable.pull(&[query(3)], &options()).unwrap();
    assert_eq!(counts(&summary), (0, 0, 0));
    assert!(
        summary.notes[0].contains("PEXELS_API_KEY"),
        "{:?}",
        summary.notes
    );
    let mut other = query(3);
    other.source = "wallhaven".to_owned();
    let summary = unreachable.pull(&[other], &options()).unwrap();
    assert_eq!(counts(&summary), (0, 0, 1));
    assert_eq!(
        summary.genres[0].1.failed[0]["id"],
        "landscape/wallhaven/forest"
    );
}
