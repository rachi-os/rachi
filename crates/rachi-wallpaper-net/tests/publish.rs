mod support;

use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::rc::Rc;

use rachi_wallpaper::{Action, Decision, Upload};
use rachi_wallpaper_net::testing::FakeGh;
use rachi_wallpaper_net::token::Token;
use rachi_wallpaper_net::{GhCli, GhRunner, apply_publish, upload_throttle};
use support::{FakeClock, cycling_unit};

const FAKE_TOKEN: &str = "test-token-not-real";

fn upload(release: &str, name: &str) -> Upload {
    Upload {
        release: release.to_owned(),
        name: name.to_owned(),
        path: PathBuf::from(format!("objects/{name}")),
        sha256: "0".repeat(64),
    }
}

fn decision() -> Decision {
    Decision {
        items: vec![
            (Action::Upload, upload("objects-a", "a1.jpg")),
            (Action::Skip, upload("objects-a", "a1.screen.webp")),
            (Action::Upload, upload("objects-b", "b1.jpg")),
            (Action::Upload, upload("objects-b", "b1.screen.webp")),
        ],
        releases_to_create: vec!["objects-b".to_owned()],
    }
}

#[test]
fn publish_creates_releases_not_latest_and_uploads_only_new_assets() {
    let gh = FakeGh::new();
    let clock = Rc::new(FakeClock::default());
    let mut throttle = upload_throttle(&config_of_run(), clock.clone(), cycling_unit());
    apply_publish(&decision(), "owner/name", &gh, &mut throttle).unwrap();
    let calls = gh.calls();
    assert_eq!(calls[0][..3], ["release", "create", "objects-b"]);
    assert!(calls[0].contains(&"--latest=false".to_owned()));
    let uploads: Vec<&str> = calls[1..].iter().map(|call| call[3].as_str()).collect();
    assert_eq!(
        uploads,
        ["objects/a1.jpg", "objects/b1.jpg", "objects/b1.screen.webp"]
    );
    assert!(
        calls
            .iter()
            .all(|call| call.contains(&"owner/name".to_owned()))
    );
}

fn config_of_run() -> rachi_wallpaper::Throttle {
    rachi_wallpaper::Throttle::default()
}

#[test]
fn publish_spaces_uploads_by_one_second() {
    let gh = FakeGh::new();
    let clock = Rc::new(FakeClock::default());
    let mut throttle = upload_throttle(&config_of_run(), clock.clone(), cycling_unit());
    apply_publish(&decision(), "owner/name", &gh, &mut throttle).unwrap();
    assert_eq!(*clock.sleeps.borrow(), [1.0, 1.0]);
}

#[test]
fn a_failed_upload_stops_the_run() {
    let gh = FakeGh::failing_on("b1.jpg");
    let clock = Rc::new(FakeClock::default());
    let mut throttle = upload_throttle(&config_of_run(), clock, cycling_unit());
    let error = apply_publish(&decision(), "owner/name", &gh, &mut throttle).unwrap_err();
    assert_eq!(error.id(), "net.unavailable");
    assert!(!gh.calls().iter().any(|call| call[3].contains("b1.screen")));
}

#[test]
fn gh_gets_the_token_in_its_own_environment_and_it_is_hidden_in_its_answers() {
    let folder = tempfile::tempdir().unwrap();
    let program = folder.path().join("gh");
    fs::write(
        &program,
        "#!/bin/sh\necho \"seen=$GH_TOKEN\"\necho \"error: bad $GH_TOKEN\" >&2\nexit 1\n",
    )
    .unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    let cli = GhCli::in_path(
        OsString::from(folder.path()),
        Token::new(FAKE_TOKEN.to_owned()),
    );
    let output = cli.run(&["release".to_owned()]).unwrap();
    assert_eq!(output.code, 1);
    assert_eq!(output.stdout.trim(), "seen=<hidden>");
    assert!(!output.stderr.contains(FAKE_TOKEN));
}

#[test]
fn a_missing_gh_is_an_internal_error_naming_no_token() {
    let folder = tempfile::tempdir().unwrap();
    let cli = GhCli::in_path(
        OsString::from(folder.path()),
        Token::new(FAKE_TOKEN.to_owned()),
    );
    let error = cli.run(&[]).unwrap_err();
    assert!(!error.to_string().contains(FAKE_TOKEN));
}
