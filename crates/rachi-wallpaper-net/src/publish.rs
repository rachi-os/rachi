//! `maint publish`, the writing half: runs a [`Decision`] through `gh`. Releases are created without
//! becoming the latest one, assets are only added (`gh release upload` without `--clobber`), and the uploads
//! are spaced by the throttle.

use std::rc::Rc;

use rachi_agent::AgentError;
use rachi_wallpaper::{Action, Decision, Throttle as ThrottleConfig, net_unavailable};

use crate::clock::Clock;
use crate::gh::{GhOutput, GhRunner};
use crate::throttle::{Throttle, UnitSource};

/// The throttle host of uploads; `wall.toml` may set its interval under `[throttle.hosts]`.
pub const UPLOAD_HOST: &str = "gh-upload";
pub const UPLOAD_INTERVAL_SECONDS: f64 = 1.0;
const RELEASE_NOTES: &str = "content-addressed wallpaper objects";

/// A throttle for the uploads of one run: `UPLOAD_INTERVAL_SECONDS` unless `wall.toml` says otherwise, no jitter.
pub fn upload_throttle(
    configured: &ThrottleConfig,
    clock: Rc<dyn Clock>,
    unit: UnitSource,
) -> Throttle {
    let interval = configured
        .hosts
        .get(UPLOAD_HOST)
        .copied()
        .unwrap_or(UPLOAD_INTERVAL_SECONDS);
    let config = ThrottleConfig {
        default: interval,
        jitter: 0.0,
        max_downloads: configured.max_downloads,
        hosts: std::collections::BTreeMap::new(),
    };
    Throttle::new(config, false, clock, unit)
}

fn arguments(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| (*word).to_owned()).collect()
}

fn succeeded(what: &str, output: GhOutput) -> Result<(), AgentError> {
    if output.success() {
        return Ok(());
    }
    let reason = output.stderr.trim();
    Err(net_unavailable(
        what,
        if reason.is_empty() { "failed" } else { reason },
    ))
}

/// Creates the missing releases, then uploads what the decision says, one file per throttle slot.
pub fn apply(
    decision: &Decision,
    repo: &str,
    runner: &dyn GhRunner,
    throttle: &mut Throttle,
) -> Result<(), AgentError> {
    for tag in &decision.releases_to_create {
        let create = arguments(&[
            "release",
            "create",
            tag,
            "--repo",
            repo,
            "--title",
            tag,
            "--notes",
            RELEASE_NOTES,
            "--latest=false",
        ]);
        succeeded(&format!("gh release create {tag}"), runner.run(&create)?)?;
    }
    for (_, upload) in decision
        .items
        .iter()
        .filter(|(action, _)| *action == Action::Upload)
    {
        throttle.wait(UPLOAD_HOST);
        let path = upload.path.to_string_lossy();
        let command = arguments(&["release", "upload", &upload.release, &path, "--repo", repo]);
        let what = format!("gh release upload {}/{}", upload.release, upload.name);
        succeeded(&what, runner.run(&command)?)?;
    }
    Ok(())
}
