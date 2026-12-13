mod support;

use std::cell::RefCell;
use std::rc::Rc;

use rachi_wallpaper::{ReleaseSource, SourceHasher};
use rachi_wallpaper_net::{GithubReleases, HttpSourceHasher};
use support::server::{Reply, Server};
use support::{FakeClock, http, quick_options};

fn shared_http() -> Rc<RefCell<rachi_wallpaper_net::Http>> {
    Rc::new(RefCell::new(http(
        &Rc::new(FakeClock::default()),
        &[],
        quick_options(),
    )))
}

fn assets_page(first: usize, count: usize) -> String {
    let rows: Vec<String> = (first..first + count)
        .map(|number| {
            format!("{{\"name\":\"asset-{number}.jpg\",\"digest\":\"sha256:{number:064x}\"}}")
        })
        .collect();
    format!("[{}]", rows.join(","))
}

#[test]
fn release_assets_come_with_their_digests_across_pages() {
    let server = Server::start(Box::new(|line| match line {
        "GET /repos/o/r/releases/tags/objects-a" => Reply::ok("{\"id\":42}"),
        "GET /repos/o/r/releases/42/assets?per_page=100&page=1" => Reply::ok(assets_page(0, 100)),
        "GET /repos/o/r/releases/42/assets?per_page=100&page=2" => {
            Reply::ok("[{\"name\":\"last.webp\",\"digest\":null},{\"name\":\"nodigest.webp\"}]")
        }
        _ => Reply::status("404 Not Found"),
    }));
    let releases = GithubReleases::new(shared_http(), &server.url(""), "o/r", None);
    let assets = releases.assets("objects-a").unwrap().unwrap();
    assert_eq!(assets.len(), 102);
    assert_eq!(assets[0].name, "asset-0.jpg");
    assert_eq!(
        assets[1].digest.as_deref(),
        Some(format!("sha256:{:064x}", 1).as_str())
    );
    assert_eq!(assets[100].name, "last.webp");
    assert_eq!(assets[100].digest, None);
    assert_eq!(assets[101].digest, None);
}

#[test]
fn a_missing_release_is_none() {
    let server = Server::start(Box::new(|_| {
        Reply::status("404 Not Found").body("{\"message\":\"Not Found\"}")
    }));
    let releases = GithubReleases::new(shared_http(), &server.url("/"), "o/r", None);
    assert_eq!(releases.assets("objects-z").unwrap(), None);
}

#[test]
fn a_server_error_is_net_unavailable() {
    let server = Server::start(Box::new(|_| Reply::status("500 Oops")));
    let releases = GithubReleases::new(shared_http(), &server.url(""), "o/r", None);
    assert_eq!(
        releases.assets("objects-a").unwrap_err().id(),
        "net.unavailable"
    );
}

#[test]
fn the_source_hasher_hashes_the_bytes() {
    let server = Server::start(Box::new(|line| {
        if line.ends_with("/image.jpg") {
            Reply::ok("abc")
        } else {
            Reply::status("404 Not Found")
        }
    }));
    let hasher = HttpSourceHasher::new(shared_http());
    assert_eq!(
        hasher.sha256_of_source(&server.url("/image.jpg")).unwrap(),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        hasher
            .sha256_of_source(&server.url("/none"))
            .unwrap_err()
            .id(),
        "net.unavailable"
    );
}

fn release_router(line: &str) -> Reply {
    match line {
        "GET /repos/o/r/releases/tags/objects-a" => Reply::ok("{\"id\":7}"),
        "GET /repos/o/r/releases/7/assets?per_page=100&page=1" => Reply::ok(
            "[{\"name\":\"a.jpg\",\"digest\":\"sha256:abc\",\"browser_download_url\":\"http://x/a.jpg\"},\
             {\"name\":\"b.jpg\",\"browser_download_url\":\"http://x/b.jpg\"}]",
        ),
        "GET /repos/o/r/releases?per_page=100&page=1" => Reply::ok(
            "[{\"tag_name\":\"objects-a\"},{\"tag_name\":\"set-2026.09\"},{\"tag_name\":\"set-2026.11\"},\
             {\"tag_name\":\"set-2026.2\"},{\"tag_name\":\"set-2025.12\"}]",
        ),
        "GET /repos/o/r/releases/tags/set-2026.11" => Reply::ok("{\"id\":9}"),
        "GET /repos/o/r/releases/9/assets?per_page=100&page=1" => Reply::ok(
            "[{\"name\":\"other.txt\",\"browser_download_url\":\"http://127.0.0.1:1/other\"},\
             {\"name\":\"catalog.json\",\"browser_download_url\":\"CATALOG_URL\"}]",
        ),
        _ => Reply::status("404 Not Found"),
    }
}

#[test]
fn github_assets_digest_parsed() {
    let server = Server::start(Box::new(release_router));
    let releases = GithubReleases::new(shared_http(), &server.url(""), "o/r", None);
    let release = releases.release("objects-a").unwrap().unwrap();
    assert_eq!(release.id, 7);
    assert_eq!(release.assets[0].name, "a.jpg");
    assert_eq!(release.assets[0].digest.as_deref(), Some("sha256:abc"));
    assert_eq!(release.assets[0].download_url, "http://x/a.jpg");
    assert_eq!(release.assets[1].digest, None);
    assert_eq!(
        releases.asset_download_url("objects-a", "b.jpg").unwrap(),
        Some("http://x/b.jpg".to_owned())
    );
    assert_eq!(
        releases.asset_download_url("objects-a", "zz").unwrap(),
        None
    );
}

#[test]
fn github_missing_release_is_none() {
    let server = Server::start(Box::new(release_router));
    let releases = GithubReleases::new(shared_http(), &server.url(""), "o/r", None);
    assert_eq!(releases.release("objects-z").unwrap(), None);
    assert_eq!(releases.asset_download_url("objects-z", "a").unwrap(), None);
}

#[test]
fn latest_set_tag_is_the_newest_well_formed_one() {
    let server = Server::start(Box::new(release_router));
    let releases = GithubReleases::new(shared_http(), &server.url(""), "o/r", None);
    assert_eq!(
        releases.latest_set_tag().unwrap(),
        Some("set-2026.11".to_owned())
    );
}

#[test]
fn catalog_json_of_the_latest_set_is_read() {
    let catalog_address = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
    let seen = catalog_address.clone();
    let server = Server::start(Box::new(move |line| {
        if line == "GET /files/catalog.json" {
            return Reply::ok("{\"sets\":[1,2]}");
        }
        let reply = release_router(line);
        let body = String::from_utf8(reply.body.clone()).unwrap();
        reply.body(body.replace("CATALOG_URL", &seen.lock().unwrap()))
    }));
    *catalog_address.lock().unwrap() = server.url("/files/catalog.json");
    let releases = GithubReleases::new(shared_http(), &server.url(""), "o/r", None);
    let catalog = releases.latest_catalog().unwrap().unwrap();
    assert_eq!(catalog["sets"][1], 2);
}

#[test]
fn github_rate_limit_pauses() {
    let clock = Rc::new(FakeClock::default());
    let shared = Rc::new(RefCell::new(http(&clock, &[], quick_options())));
    let mut served = 0;
    let server = Server::start(Box::new(move |_| {
        served += 1;
        if served == 1 {
            Reply::status("429 Too Many Requests").header("Retry-After", "20")
        } else {
            Reply::ok("{\"id\":1}")
        }
    }));
    let releases = GithubReleases::new(shared, &server.url(""), "o/r", None);
    assert!(releases.release("objects-a").unwrap().is_some());
    assert!(clock.sleeps.borrow().iter().any(|seconds| *seconds >= 20.0));
}
