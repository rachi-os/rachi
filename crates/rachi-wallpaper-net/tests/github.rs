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
