use std::cell::RefCell;
use std::rc::Rc;

use rachi_wallpaper::ReleaseSource;
use rachi_wallpaper_net::testing::FakeGithub;
use rachi_wallpaper_net::{GithubReleases, Http};

mod support;
use support::{FakeClock, http, quick_options};

fn client(fake: &FakeGithub) -> (GithubReleases, Rc<RefCell<Http>>) {
    let shared = Rc::new(RefCell::new(http(
        &Rc::new(FakeClock::default()),
        &[],
        quick_options(),
    )));
    (
        GithubReleases::new(shared.clone(), &fake.url(""), "o/r", None),
        shared,
    )
}

#[test]
fn fake_github_serves_what_it_was_given() {
    let fake = FakeGithub::start("o/r");
    fake.add_release("objects-a", &[("a.jpg", b"abc".as_slice())]);
    fake.add_release("set-2026.11", &[("catalog.json", b"{\"n\":1}".as_slice())]);
    let (releases, _) = client(&fake);
    let assets = releases.assets("objects-a").unwrap().unwrap();
    assert_eq!(assets[0].name, "a.jpg");
    assert_eq!(
        assets[0].digest.as_deref(),
        Some("sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
    );
    assert_eq!(releases.assets("objects-z").unwrap(), None);
    assert_eq!(releases.latest_catalog().unwrap().unwrap()["n"], 1);
}

#[test]
fn fake_github_records_uploads() {
    let fake = FakeGithub::start("o/r");
    fake.add_release("objects-a", &[]);
    let release = fake.release_id("objects-a").unwrap();
    fake.post(
        &format!("/repos/o/r/releases/{release}/assets?name=new.jpg"),
        b"bytes",
    );
    fake.post("/user/repos", b"{\"name\":\"fresh\",\"private\":false}");
    assert_eq!(
        fake.uploads(),
        vec![(
            "objects-a".to_owned(),
            "new.jpg".to_owned(),
            b"bytes".to_vec()
        )]
    );
    assert_eq!(fake.created_repos(), vec!["fresh".to_owned()]);
    let (releases, _) = client(&fake);
    let assets = releases.assets("objects-a").unwrap().unwrap();
    assert_eq!(assets[0].name, "new.jpg");
}
