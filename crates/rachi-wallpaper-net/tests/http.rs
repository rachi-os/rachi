mod support;

use std::rc::Rc;
use std::sync::{Arc, Mutex};

use rachi_wallpaper_net::{ErrorKind, FetchError, HttpOptions};
use support::server::{Reply, Server};
use support::{FakeClock, http, quick_options};

fn clock() -> Rc<FakeClock> {
    Rc::new(FakeClock::default())
}

#[test]
fn http_caps_body() {
    let server = Server::start(Box::new(|_| Reply::ok(vec![b'x'; 2000])));
    let mut client = http(&clock(), &[], quick_options());
    let error = client.get_with(&server.url("/big"), &[], 1000).unwrap_err();
    assert_eq!(error.kind, ErrorKind::NotFound);
    assert!(error.reason.contains("larger"), "{error}");
    let small = client.get_with(&server.url("/ok"), &[], 2000).unwrap();
    assert_eq!(small.body.len(), 2000);
    assert_eq!(small.status, 200);
}

#[test]
fn http_caps_body_without_content_length_honesty() {
    let server = Server::start(Box::new(|_| Reply::ok(vec![b'x'; 50])));
    let mut client = http(&clock(), &[], quick_options());
    assert_eq!(
        client.get_with(&server.url("/"), &[], 10).unwrap_err().kind,
        ErrorKind::NotFound
    );
}

#[test]
fn http_honours_retry_after() {
    let answers = Arc::new(Mutex::new(vec![
        Reply::status("429 Too Many Requests").header("Retry-After", "17"),
        Reply::ok("ok"),
    ]));
    let queue = answers.clone();
    let server = Server::start(Box::new(move |_| queue.lock().unwrap().remove(0)));
    let fake = clock();
    let mut client = http(&fake, &[("127.0.0.1", 0.0)], quick_options());
    let answer = client.get(&server.url("/")).unwrap();
    assert_eq!(answer.body, b"ok");
    assert_eq!(*fake.sleeps.borrow(), [17.0]);
    assert_eq!(server.request_lines().len(), 2);
}

#[test]
fn http_backs_off_then_gives_up() {
    let server = Server::start(Box::new(|_| Reply::status("503 Service Unavailable")));
    let fake = clock();
    let mut client = http(&fake, &[("127.0.0.1", 0.0)], quick_options());
    let error = client.get(&server.url("/")).unwrap_err();
    assert_eq!(error.kind, ErrorKind::Network);
    assert_eq!(server.request_lines().len(), 4);
    assert_eq!(*fake.sleeps.borrow(), [10.0, 30.0, 90.0]);
}

#[test]
fn http_pauses_a_host_after_three_429() {
    let server = Server::start(Box::new(|_| Reply::status("429 Too Many Requests")));
    let fake = clock();
    let mut client = http(&fake, &[("127.0.0.1", 0.0)], quick_options());
    assert_eq!(
        client.get(&server.url("/1")).unwrap_err().kind,
        ErrorKind::Network
    );
    assert_eq!(server.request_lines().len(), 3);
    let again = client.get(&server.url("/2")).unwrap_err();
    assert!(again.reason.contains("paused"), "{again}");
    assert_eq!(
        server.request_lines().len(),
        3,
        "a paused host is not asked"
    );
}

#[test]
fn not_found_and_other_errors_are_told_apart() {
    let server = Server::start(Box::new(|line| {
        if line.ends_with("/gone") {
            Reply::status("404 Not Found")
        } else {
            Reply::status("500 Oops")
        }
    }));
    let mut client = http(&clock(), &[], quick_options());
    assert_eq!(
        client.get(&server.url("/gone")).unwrap_err().kind,
        ErrorKind::NotFound
    );
    assert_eq!(
        client.get(&server.url("/other")).unwrap_err().kind,
        ErrorKind::Network
    );
    assert_eq!(
        client.get("ftp://example.org/x").unwrap_err().kind,
        ErrorKind::NotFound
    );
}

#[test]
fn robots_disallow_skips_fetch() {
    let server = Server::start(Box::new(|line| {
        if line.ends_with("/robots.txt") {
            Reply::ok("User-agent: *\nDisallow: /private\n")
        } else {
            Reply::ok("page")
        }
    }));
    let mut client = http(&clock(), &[], quick_options());
    let error = client.get_allowed(&server.url("/private/a")).unwrap_err();
    assert_eq!(error.kind, ErrorKind::RobotsDisallowed);
    assert_eq!(server.request_lines(), ["GET /robots.txt"]);
    assert_eq!(
        client.get_allowed(&server.url("/public/a")).unwrap().body,
        b"page"
    );
    assert_eq!(
        server.request_lines(),
        ["GET /robots.txt", "GET /public/a"],
        "robots.txt is read once per host"
    );
}

#[test]
fn a_host_without_robots_txt_allows_everything() {
    let server = Server::start(Box::new(|line| {
        if line.ends_with("/robots.txt") {
            Reply::status("404 Not Found")
        } else {
            Reply::ok("page")
        }
    }));
    let mut client = http(&clock(), &[], quick_options());
    assert_eq!(
        client.get_allowed(&server.url("/any")).unwrap().body,
        b"page"
    );
}

#[test]
fn download_cap_stops_run() {
    let server = Server::start(Box::new(|_| {
        Reply::ok("img").header("Content-Type", "image/png")
    }));
    let folder = tempfile::tempdir().unwrap();
    let options = HttpOptions {
        max_downloads: Some(1),
        ..quick_options()
    };
    let mut client = http(&clock(), &[], options);
    let first = client
        .download(
            &server.url("/1.png"),
            &folder.path().join("1.png"),
            None,
            1000,
        )
        .unwrap();
    assert_eq!(first.content_type, "image/png");
    assert!(client.cap_reached());
    let Err(FetchError::Http(error)) = client.download(
        &server.url("/2.png"),
        &folder.path().join("2.png"),
        None,
        1000,
    ) else {
        panic!("the second download must stop at the cap");
    };
    assert_eq!(error.kind, ErrorKind::DownloadCap);
    assert_eq!(server.request_lines().len(), 1);
    assert!(!folder.path().join("2.png").exists());
}

#[test]
fn download_stores_through_part_and_checks_the_hash() {
    let server = Server::start(Box::new(|_| {
        Reply::ok("abc").header("Content-Type", "image/png; charset=x")
    }));
    let folder = tempfile::tempdir().unwrap();
    let mut client = http(&clock(), &[], quick_options());
    let sha = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    let path = folder.path().join("a.png");
    let stored = client
        .download(&server.url("/a"), &path, Some(sha), 1000)
        .unwrap();
    assert_eq!(stored.sha256, sha);
    assert_eq!(std::fs::read(&path).unwrap(), b"abc");
    let wrong = folder.path().join("b.png");
    let Err(FetchError::Store(error)) =
        client.download(&server.url("/b"), &wrong, Some("00"), 1000)
    else {
        panic!("a wrong hash is a store error");
    };
    assert_eq!(error.id(), "wallpaper.hash_mismatch");
    let mut left: Vec<_> = std::fs::read_dir(folder.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    left.sort();
    assert_eq!(left, ["a.png"]);
}

#[test]
fn download_refuses_html_and_oversize() {
    let server = Server::start(Box::new(|line| {
        if line.ends_with("/page") {
            Reply::ok("<html>").header("Content-Type", "text/html")
        } else {
            Reply::ok(vec![b'x'; 20]).header("Content-Type", "image/png")
        }
    }));
    let folder = tempfile::tempdir().unwrap();
    let mut client = http(&clock(), &[], quick_options());
    let Err(FetchError::Http(html)) =
        client.download(&server.url("/page"), &folder.path().join("p"), None, 100)
    else {
        panic!("html is not an image");
    };
    assert!(html.reason.contains("not an image"), "{html}");
    let Err(FetchError::Http(big)) =
        client.download(&server.url("/big"), &folder.path().join("q"), None, 10)
    else {
        panic!("oversize is refused");
    };
    assert!(big.reason.contains("larger"), "{big}");
    assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 0);
}

#[test]
fn quota_page_stops_the_host_and_is_remembered() {
    let page = "Ошибка: лимит скачиваний исчерпан";
    let server = Server::start(Box::new(move |_| Reply::status("404 Not Found").body(page)));
    let folder = tempfile::tempdir().unwrap();
    let quota_file = folder.path().join("quota.json");
    let options = || HttpOptions {
        quota_file: Some(quota_file.clone()),
        ..quick_options()
    };
    let fake = clock();
    fake.unix_now.set(5000.0);
    let mut first = http(&fake, &[], options());
    assert_eq!(
        first.get(&server.url("/d/1")).unwrap_err().kind,
        ErrorKind::Quota
    );
    assert_eq!(
        first.get(&server.url("/next")).unwrap_err().kind,
        ErrorKind::Network
    );
    assert_eq!(server.request_lines().len(), 1);
    let later = clock();
    later.unix_now.set(5000.0 + 3600.0);
    let mut second = http(&later, &[], options());
    assert!(second.throttle_mut().paused_for("127.0.0.1") > 0.0);
    let after_reset = clock();
    after_reset.unix_now.set(5000.0 + 12.0 * 3600.0 + 1.0);
    let mut third = http(&after_reset, &[], options());
    assert_eq!(third.throttle_mut().paused_for("127.0.0.1"), 0.0);
}

#[test]
fn plain_404_is_not_a_quota() {
    let server = Server::start(Box::new(|_| {
        Reply::status("404 Not Found").body("nothing here")
    }));
    let mut client = http(&clock(), &[], quick_options());
    assert_eq!(
        client.get(&server.url("/")).unwrap_err().kind,
        ErrorKind::NotFound
    );
}

#[test]
fn the_user_agent_names_the_crate_and_the_repository() {
    let agent = rachi_wallpaper_net::default_user_agent();
    assert!(
        agent.starts_with("rachi-wallpapers/0.0.0 (+https://github.com/rachi-os/rachi-wallpapers"),
        "{agent}"
    );
}
