//! Test support for code that talks to GitHub or fetches images (feature `testing`): a local fake of the REST
//! API, fake token sources, a fake [`crate::Web`] and a fake image tool.

mod fake_gh;
mod fake_github;
mod fake_imaging;
mod fake_token;
mod fake_web;
mod wire;

pub use fake_gh::FakeGh;
pub use fake_github::FakeGithub;
pub use fake_imaging::{FakeImaging, fake_image};
pub use fake_token::{FakeTokenSource, FakeTokenVault};
pub use fake_web::{Call, FakeWeb};
