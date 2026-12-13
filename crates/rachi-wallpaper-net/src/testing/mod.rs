//! Test support for code that talks to GitHub (feature `testing`): a local fake of the REST API and fake token sources.

mod fake_github;
mod fake_token;
mod wire;

pub use fake_github::FakeGithub;
pub use fake_token::{FakeTokenSource, FakeTokenVault};
