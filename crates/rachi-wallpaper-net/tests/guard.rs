//! The maintainer guard: the token is resolved before any write; `--dry-run` never asks for one.
//! Keyring and `gh` are fakes; nothing here reaches the Secret Service or a real `gh`.

use rachi_agent::ExitCode;
use rachi_wallpaper_net::testing::{FakeTokenSource, FakeTokenVault};
use rachi_wallpaper_net::token::{TokenResolver, guard_write};

const FAKE_TOKEN: &str = "test-token-not-real";

fn resolver(vault: FakeTokenVault, fallback: Option<FakeTokenSource>) -> TokenResolver {
    TokenResolver::new(
        Box::new(vault),
        fallback.map(|source| Box::new(source) as _),
    )
}

#[test]
fn guard_dry_run_needs_no_token() {
    let vault = FakeTokenVault::empty();
    let remembered = vault.remembered_handle();
    let access = guard_write(&resolver(vault, None), "o/r", true).unwrap();
    assert!(access.is_none());
    assert!(remembered.lock().unwrap().is_empty());
}

#[test]
fn guard_no_token_changes_nothing() {
    let vault = FakeTokenVault::empty();
    let remembered = vault.remembered_handle();
    let error = guard_write(
        &resolver(vault, Some(FakeTokenSource::empty())),
        "o/r",
        false,
    )
    .unwrap_err();
    assert_eq!(error.id(), "auth.required");
    assert_eq!(error.code(), ExitCode::AuthRequired);
    assert!(remembered.lock().unwrap().is_empty());
    assert!(!format!("{error:?}").contains(FAKE_TOKEN));
}

/// Stands in for `wallpaper_repo_add_private_needs_token` until `repo add` exists (T35): a private
/// repository is written only with a token, and the missing one is `auth.required` (3).
#[test]
fn wallpaper_repo_add_private_needs_token() {
    let none = guard_write(&resolver(FakeTokenVault::empty(), None), "o/private", false);
    assert_eq!(none.unwrap_err().code() as i32, 3);
    let held = FakeTokenVault::with("o/private", FAKE_TOKEN);
    let token = guard_write(&resolver(held, None), "o/private", false)
        .unwrap()
        .unwrap();
    assert_eq!(token.expose(), FAKE_TOKEN);
}

#[test]
fn environment_token_wins_over_keyring_and_gh() {
    let chain = TokenResolver::new(
        Box::new(FakeTokenVault::with("o/r", "from-keyring")),
        Some(Box::new(FakeTokenSource::with("from-gh"))),
    )
    .with_first(Box::new(FakeTokenSource::with("from-env")));
    let token = guard_write(&chain, "o/r", false).unwrap().unwrap();
    assert_eq!(token.expose(), "from-env");
}
