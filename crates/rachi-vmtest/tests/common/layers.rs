//! The layer surfaces of a session as niri lists them: those of the shell and
//! its bars per output, and a wait for something the session should reach.

use std::collections::BTreeSet;
use std::thread::sleep;
use std::time::{Duration, Instant};

use rachi_vmtest::Agent;
use serde_json::Value;

use super::session::Session;
use super::shell;

/// How long one command may take, and how long [`wait_until`] waits.
const LIMIT: Duration = Duration::from_secs(60);
/// The namespace of the layer surfaces of `apps/rachi-shell/shell.qml`.
pub const SHELL_NAMESPACE: &str = "rachi-shell";
/// The namespace of a bar (`Rachi.Shell.Surfaces`, `BarSurface`).
pub const BAR_NAMESPACE: &str = "rachi-bar";

pub fn session_json(agent: &mut Agent, session: &Session, command: &str) -> Value {
    let script = format!("{} {command} 2>/dev/null", session.as_user());
    let (code, said) = shell(agent, &script, LIMIT);
    assert_eq!(code, Some(0), "`{command}` failed:\n{said}");
    serde_json::from_str(&said)
        .unwrap_or_else(|cause| panic!("`{command}` printed no JSON ({cause}):\n{said}"))
}

/// The outputs the compositor draws on, by name.
pub fn compositor_outputs(agent: &mut Agent, session: &Session) -> BTreeSet<String> {
    let outputs = session_json(agent, session, "niri msg --json outputs");
    let outputs = outputs.as_object().expect("niri answers with a map");
    outputs
        .iter()
        .filter(|(_, output)| !output["logical"].is_null())
        .map(|(name, _)| name.clone())
        .collect()
}

/// The output of every layer surface of `namespace`, one entry per surface.
pub fn surfaces_of(agent: &mut Agent, session: &Session, namespace: &str) -> Vec<String> {
    let layers = session_json(agent, session, "niri msg --json layers");
    let mut outputs: Vec<String> = layers
        .as_array()
        .expect("niri answers with a list")
        .iter()
        .filter(|layer| layer["namespace"] == namespace)
        .map(|layer| layer["output"].as_str().unwrap_or_default().to_owned())
        .collect();
    outputs.sort();
    outputs
}

/// The output of every surface of the shell, one entry per surface: the
/// background surfaces first, then the bars.
pub fn shell_surfaces(agent: &mut Agent, session: &Session) -> (Vec<String>, Vec<String>) {
    (
        surfaces_of(agent, session, SHELL_NAMESPACE),
        surfaces_of(agent, session, BAR_NAMESPACE),
    )
}

/// Waits until `seen` holds and returns what it saw; panics with `what` and the last answer.
pub fn wait_until<T: std::fmt::Debug>(
    what: &str,
    mut look: impl FnMut() -> T,
    seen: impl Fn(&T) -> bool,
) -> T {
    let started = Instant::now();
    loop {
        let found = look();
        if seen(&found) {
            return found;
        }
        assert!(
            started.elapsed() < LIMIT,
            "{what}: not within {LIMIT:?}; last seen: {found:?}"
        );
        sleep(Duration::from_millis(500));
    }
}

/// Waits until the shell has exactly one surface and one bar on each of `outputs` and none elsewhere.
pub fn wait_for_a_surface_on_each(
    agent: &mut Agent,
    session: &Session,
    outputs: &BTreeSet<String>,
) {
    let expected: Vec<String> = outputs.iter().cloned().collect();
    wait_until(
        &format!("one surface of the shell and one bar on each of {expected:?}"),
        || shell_surfaces(agent, session),
        |(surfaces, bars)| *surfaces == expected && *bars == expected,
    );
}
