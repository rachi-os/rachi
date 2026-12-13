use std::fs;
use std::path::Path;

use sha2::{Digest, Sha256};

use rachi_wallpaper::entries::{find_entry, list_entries, text_of};
use rachi_wallpaper::object_store::{inbox_dir, objects_dir};
use rachi_wallpaper::{Filter, Record, add_record};
use rachi_wallpaper_net::sources::{Item, parse_wallhaven_wallpaper};
use rachi_wallpaper_net::testing::{Call, FakeImaging, FakeWeb, fake_image};
use rachi_wallpaper_net::{FetchOptions, Fetcher, Status};

const PAGE: &str = "https://wallhaven.cc/w/fake01";
const API: &str = "https://wallhaven.cc/api/v1/w/fake01";
const IMAGE: &str = "https://example.invalid/full/fa/wallhaven-fake01.jpg";

fn fixture(name: &str) -> String {
    let path = format!(
        "{}/tests/fixtures/sources/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path}: {error}"))
}

fn no_filter() -> Filter {
    Filter {
        exclude_tags: Vec::new(),
        exclude_exact_tags: Vec::new(),
        exclude_name_words: Vec::new(),
    }
}

fn web_with(image: Vec<u8>) -> FakeWeb {
    FakeWeb::new()
        .with(API, fixture("wallhaven_w.json"))
        .with(IMAGE, image)
}

fn fetcher(root: &Path, web: FakeWeb) -> Fetcher<FakeWeb, FakeImaging> {
    Fetcher::new(root, web, FakeImaging, no_filter(), None)
}

fn picture() -> Vec<u8> {
    fake_image(3840, 2160, 0x0f0f_0f0f_0f0f_0f0f, "a")
}

fn originals(root: &Path) -> Vec<String> {
    let mut found = Vec::new();
    for folder in fs::read_dir(objects_dir(root))
        .into_iter()
        .flatten()
        .flatten()
    {
        for file in fs::read_dir(folder.path()).into_iter().flatten().flatten() {
            let name = file.file_name().to_string_lossy().into_owned();
            let sidecar =
                name.ends_with(".json") || name.contains(".thumb.") || name.contains(".screen.");
            if file.path().is_file() && !sidecar && !name.ends_with(".part") {
                found.push(name);
            }
        }
    }
    found
}

fn options() -> FetchOptions {
    FetchOptions::default()
}

#[test]
fn fetch_stores_object_and_sidecar() {
    let root = tempfile::tempdir().unwrap();
    let mut fetcher = fetcher(root.path(), web_with(picture()));
    let result = fetcher.fetch_url(PAGE, &options());
    assert_eq!(result.status, Status::New, "{result:?}");
    let sha = result.sha256.clone().unwrap();
    let entry = find_entry(root.path(), "wallhaven-fake01").expect("entry");
    for key in [
        "source",
        "page_url",
        "image_url",
        "outbound_link",
        "title",
        "author",
        "width",
        "height",
        "bytes",
        "sha256",
        "fetched_at",
        "licence",
        "tags",
        "ahash",
        "ext",
    ] {
        assert!(entry.contains_key(key), "{key} in {entry:?}");
    }
    assert_eq!(text_of(&entry, "author"), Some("fake-author"));
    assert_eq!(text_of(&entry, "licence"), Some("unknown"));
    let folder = objects_dir(root.path()).join(&sha[..2]);
    for suffix in ["png", "thumb.webp", "screen.webp", "json"] {
        assert!(folder.join(format!("{sha}.{suffix}")).is_file(), "{suffix}");
    }
    let info: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(folder.join(format!("{sha}.json"))).unwrap())
            .unwrap();
    assert_eq!(
        (info["width"].as_u64(), info["height"].as_u64()),
        (Some(3840), Some(2160))
    );
    assert_eq!(info["ext"], "png");
    assert_eq!(info["ahash"], "0f0f0f0f0f0f0f0f");
    let dir = text_of(&entry, "dir").unwrap();
    let names: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|file| file.file_name())
        .collect();
    assert_eq!(names, ["meta.json"]);
}

#[test]
fn fetch_second_time_makes_no_network_call() {
    let root = tempfile::tempdir().unwrap();
    fetcher(root.path(), web_with(picture())).fetch_url(PAGE, &options());
    let mut again = fetcher(root.path(), web_with(picture()));
    let result = again.fetch_url(PAGE, &options());
    assert_eq!(result.status, Status::Skipped);
    assert!(again.web().calls().is_empty());
}

#[test]
fn fetch_known_id_without_entry_recreates_it_without_downloading() {
    let root = tempfile::tempdir().unwrap();
    fetcher(root.path(), web_with(picture())).fetch_url(PAGE, &options());
    fs::remove_dir_all(inbox_dir(root.path())).unwrap();
    let mut again = fetcher(root.path(), web_with(picture()));
    let result = again.fetch_url(PAGE, &options());
    assert_eq!(result.status, Status::New, "{result:?}");
    assert_eq!(again.web().count(Call::Download), 0);
    assert_eq!(originals(root.path()).len(), 1);
}

#[test]
fn fetch_duplicate_sha_skipped() {
    let root = tempfile::tempdir().unwrap();
    let data = picture();
    let web = web_with(data.clone())
        .with(
            "https://www.pinterest.com/pin/12345/",
            fixture("pinterest_pin.html"),
        )
        .with("https://i.pinimg.com/736x/fa/ke/00/fake.jpg", data);
    let mut fetcher = fetcher(root.path(), web);
    fetcher.fetch_url(PAGE, &options());
    let second = fetcher.fetch_url("https://www.pinterest.com/pin/12345/", &options());
    assert_eq!(second.status, Status::New, "{second:?}");
    assert_eq!(
        second.reason.as_deref(),
        Some("same bytes as an object already in the store")
    );
    assert_eq!(originals(root.path()).len(), 1, "the bytes are kept once");
    let entries = list_entries(root.path());
    assert_eq!(entries.len(), 2);
    assert!(entries.iter().all(|entry| entry.contains_key("also_from")));
}

#[test]
fn fetch_near_duplicate_hash_skipped_and_remembered() {
    let root = tempfile::tempdir().unwrap();
    let first = fake_image(3840, 2160, 0xffff_0000_ffff_0000, "a");
    let close = fake_image(3840, 2161, 0xffff_0000_ffff_0003, "b");
    let web = FakeWeb::new()
        .with("https://example.invalid/a.png", first)
        .with("https://example.invalid/b.png", close);
    let mut fetcher = fetcher(root.path(), web);
    assert_eq!(
        fetcher
            .fetch_url("https://example.invalid/a.png", &options())
            .status,
        Status::New
    );
    let result = fetcher.fetch_url("https://example.invalid/b.png", &options());
    assert_eq!(result.status, Status::Skipped);
    assert!(
        result
            .reason
            .unwrap()
            .starts_with("near-duplicate of object ")
    );
    assert_eq!(originals(root.path()).len(), 1);
    assert_eq!(list_entries(root.path()).len(), 1);
    let again = fetcher.fetch_url("https://example.invalid/b.png", &options());
    assert_eq!(again.status, Status::Skipped);
    assert_eq!(
        fetcher.web().count(Call::Download),
        2,
        "the second try is answered by the index"
    );
}

#[test]
fn fetch_rejected_skipped() {
    let root = tempfile::tempdir().unwrap();
    add_record(
        root.path(),
        Record {
            source: Some("wallhaven".into()),
            slug: Some("wallhaven-fake01".into()),
            reason: "ugly".into(),
            ..Record::default()
        },
    )
    .unwrap();
    let mut fetcher = fetcher(root.path(), web_with(picture()));
    let result = fetcher.fetch_url(PAGE, &options());
    assert_eq!(result.status, Status::Skipped);
    assert_eq!(result.reason.as_deref(), Some("rejected"));
    assert_eq!(fetcher.web().count(Call::Download), 0);
    assert!(originals(root.path()).is_empty());
}

#[test]
fn fetch_rejected_bytes_skipped_after_download_and_kept_nowhere() {
    let root = tempfile::tempdir().unwrap();
    let data = picture();
    let sha = rachi_wallpaper::hash::hex(&Sha256::digest(&data));
    add_record(
        root.path(),
        Record {
            sha256: Some(sha),
            reason: "no".into(),
            ..Record::default()
        },
    )
    .unwrap();
    let mut fetcher = fetcher(root.path(), web_with(data));
    let result = fetcher.fetch_url(PAGE, &options());
    assert_eq!(result.status, Status::Skipped);
    assert_eq!(
        result.reason.as_deref(),
        Some("rejected: same bytes as a rejected image")
    );
    assert!(originals(root.path()).is_empty());
    assert!(list_entries(root.path()).is_empty());
}

#[test]
fn fetch_too_small_refused() {
    let root = tempfile::tempdir().unwrap();
    let small = fake_image(1280, 720, 1, "s");
    let mut fetcher = fetcher(root.path(), web_with(small));
    let atleast = FetchOptions {
        min_size: Some((3840, 2160)),
        ..options()
    };
    let result = fetcher.fetch_url(PAGE, &atleast);
    assert_eq!(result.status, Status::Skipped);
    assert_eq!(
        result.reason.as_deref(),
        Some("1280x720 is below 3840x2160")
    );
    assert!(originals(root.path()).is_empty());
    assert!(list_entries(root.path()).is_empty());
}

#[test]
fn fetch_filtered_by_tag_never_downloads_image() {
    let root = tempfile::tempdir().unwrap();
    let filter = Filter {
        exclude_tags: vec!["example".into()],
        ..no_filter()
    };
    let mut fetcher = Fetcher::new(root.path(), web_with(picture()), FakeImaging, filter, None);
    let result = fetcher.fetch_url(PAGE, &options());
    assert_eq!(result.status, Status::Skipped);
    assert_eq!(
        result.reason.as_deref(),
        Some("filtered: tag 'example tag' matches 'example'")
    );
    assert_eq!(fetcher.web().count(Call::Download), 0);
    assert!(fetcher.notes()[0].contains("skipped by filter wallhaven/wallhaven-fake01"));
}

#[test]
fn fetch_failure_leaves_nothing_behind() {
    let root = tempfile::tempdir().unwrap();
    let web = FakeWeb::new().with(
        "https://example.invalid/x.png",
        b"not an image at all".to_vec(),
    );
    let result = fetcher(root.path(), web).fetch_url("https://example.invalid/x.png", &options());
    assert_eq!(result.status, Status::Failed);
    assert!(originals(root.path()).is_empty());
    assert!(list_entries(root.path()).is_empty());
    let parts = objects_dir(root.path()).join("_part");
    assert_eq!(fs::read_dir(parts).map_or(0, Iterator::count), 0);
}

#[test]
fn fetch_vertical_image_refused_and_remembered() {
    let root = tempfile::tempdir().unwrap();
    let web = FakeWeb::new().with(
        "https://example.invalid/tall.png",
        fake_image(2160, 3840, 2, "t"),
    );
    let mut fetcher = fetcher(root.path(), web);
    let result = fetcher.fetch_url("https://example.invalid/tall.png", &options());
    assert_eq!(
        result.reason.as_deref(),
        Some("filtered: vertical 2160x3840")
    );
    assert!(originals(root.path()).is_empty());
}

#[test]
fn fetch_pexels_without_key_needs_auth() {
    let root = tempfile::tempdir().unwrap();
    let result = fetcher(root.path(), FakeWeb::new()).fetch_url(
        "https://www.pexels.com/photo/example-lake-9001/",
        &options(),
    );
    assert_eq!(result.status, Status::Failed);
    let row = result.to_json();
    assert_eq!(row["code"], 3);
    assert!(row["error"].as_str().unwrap().contains("PEXELS_API_KEY"));
}

#[test]
fn fetch_pexels_licence_and_author() {
    let root = tempfile::tempdir().unwrap();
    let item = {
        let payload: serde_json::Value =
            serde_json::from_str(&fixture("pexels_photo.json")).unwrap();
        rachi_wallpaper_net::sources::parse_pexels_photo(&payload).unwrap()
    };
    let web = FakeWeb::new()
        .with(
            "https://api.pexels.com/v1/photos/9001",
            fixture("pexels_photo.json"),
        )
        .with(&item.image_url, fake_image(4000, 3000, 7, "p"));
    let mut fetcher = Fetcher::new(
        root.path(),
        web,
        FakeImaging,
        no_filter(),
        Some("key".into()),
    );
    let result = fetcher.fetch_url(
        "https://www.pexels.com/photo/example-lake-9001/",
        &options(),
    );
    assert_eq!(result.status, Status::New, "{result:?}");
    let entry = find_entry(root.path(), "pexels-9001").expect("entry");
    assert_eq!(text_of(&entry, "licence"), Some("Pexels License"));
}

#[test]
fn fetch_item_takes_a_parsed_item_directly() {
    let root = tempfile::tempdir().unwrap();
    let payload: serde_json::Value = serde_json::from_str(&fixture("wallhaven_w.json")).unwrap();
    let item: Item = parse_wallhaven_wallpaper(&payload).unwrap();
    let mut fetcher = fetcher(root.path(), FakeWeb::new().with(IMAGE, picture()));
    let result = fetcher.fetch_item(&item, &options());
    assert_eq!(result.status, Status::New, "{result:?}");
    assert_eq!(fetcher.web().count(Call::Get), 0);
}
