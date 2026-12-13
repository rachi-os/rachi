use std::ffi::OsString;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use rachi_agent::ExitCode;
use rachi_wallpaper_net::testing::{FakeTokenSource, FakeTokenVault};
use rachi_wallpaper_net::token::{GhToken, Token, TokenResolver, TokenSource};

const SECRET: &str = "ghp_topsecretvalue123";

fn fake_gh(directory: &Path, script_body: &str) -> OsString {
    let script = directory.join("gh");
    std::fs::write(&script, format!("#!/bin/sh\n{script_body}\n")).unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    directory.as_os_str().to_owned()
}

#[test]
fn token_missing_is_auth_required_3() {
    let resolver = TokenResolver::new(Box::new(FakeTokenVault::empty()), None);
    let error = resolver.resolve("o/r", false).unwrap_err();
    assert_eq!(error.id(), "auth.required");
    assert_eq!(error.code(), ExitCode::AuthRequired);
    assert_eq!(error.code() as i32, 3);
}

#[test]
fn keyring_wins_over_gh() {
    let vault = FakeTokenVault::with("o/r", "from-keyring");
    let resolver = TokenResolver::new(
        Box::new(vault),
        Some(Box::new(FakeTokenSource::with("from-gh"))),
    );
    assert_eq!(
        resolver.resolve("o/r", false).unwrap().expose(),
        "from-keyring"
    );
}

#[test]
fn gh_fallback_used_when_keyring_empty() {
    let directory = tempfile::tempdir().unwrap();
    let search = fake_gh(
        directory.path(),
        &format!("[ \"$1 $2\" = \"auth token\" ] && echo {SECRET}"),
    );
    let vault = FakeTokenVault::empty();
    let remembered = vault.remembered_handle();
    let resolver = TokenResolver::new(Box::new(vault), Some(Box::new(GhToken::in_path(search))));
    let token = resolver.resolve("o/r", false).unwrap();
    assert_eq!(token.expose(), SECRET);
    assert!(
        remembered.lock().unwrap().is_empty(),
        "not stored unless asked"
    );
    resolver.resolve("o/r", true).unwrap();
    assert_eq!(
        remembered.lock().unwrap().as_slice(),
        [("o/r".to_owned(), SECRET.to_owned())]
    );
}

#[test]
fn gh_absent_or_logged_out_is_no_token() {
    let empty = tempfile::tempdir().unwrap();
    let absent = GhToken::in_path(empty.path().as_os_str().to_owned());
    assert!(absent.find("o/r").unwrap().is_none());
    let directory = tempfile::tempdir().unwrap();
    let logged_out = GhToken::in_path(fake_gh(directory.path(), "exit 1"));
    assert!(logged_out.find("o/r").unwrap().is_none());
}

#[test]
fn token_never_in_error_text() {
    let directory = tempfile::tempdir().unwrap();
    let search = fake_gh(
        directory.path(),
        &format!("echo {SECRET}; echo {SECRET} >&2; exit 1"),
    );
    let resolver = TokenResolver::new(
        Box::new(FakeTokenVault::empty()),
        Some(Box::new(GhToken::in_path(search))),
    );
    let error = resolver.resolve("o/r", true).unwrap_err();
    let shown = format!(
        "{error:?} {} {}",
        error.message(),
        error.envelope().error.message
    );
    assert!(!shown.contains(SECRET), "{shown}");
    let token = Token::new(SECRET.to_owned());
    assert!(!format!("{token:?}").contains(SECRET));
}

#[test]
fn keyring_entry_is_found_by_service_and_repo() {
    let attributes = rachi_wallpaper_net::token::attributes("o/r");
    assert_eq!(attributes["service"], "rachi-wallpapers");
    assert_eq!(attributes["repo"], "o/r");
}
