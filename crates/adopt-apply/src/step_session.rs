//! The step `add_session`: our session must be offered at login beside the
//! ones that are there.

use rachi_host::Host;
use serde_json::{Value, json};

use crate::error::Result;
use crate::step_run::StepRun;

/// The session file the `niri` package installs.
const PACKAGE_SESSION: &str = "niri.desktop";
/// The file this step lays when the package did not bring one.
const OWN_SESSION: &str = "rachi.desktop";
const OWN_SESSION_TEXT: &str = "[Desktop Entry]\nName=RachiOS\nComment=The RachiOS session (niri)\n\
Exec=niri-session\nType=Application\nDesktopNames=niri\n";

/// When the package brought the session file, this only checks it is there
/// and records nothing to undo (removing the package removes the file). If
/// it is missing, our own file is laid, and recorded as a file that did not
/// exist so undo removes it.
pub(crate) fn run(host: &mut dyn Host, run: &StepRun<'_>) -> Result<Value> {
    let directory = run.paths.wayland_sessions_dir();
    let from_package = directory.join(PACKAGE_SESSION);
    if host.exists(&from_package)? {
        return Ok(json!({ "session": from_package, "laid": false }));
    }
    let own = directory.join(OWN_SESSION);
    let path = own.to_string_lossy().into_owned();
    if host.exists(&own)? {
        return Ok(json!({ "session": path, "laid": false }));
    }
    run.progress(
        host,
        json!({ "laid_file": { "path": path, "existed": false } }),
    )?;
    host.write_atomic(&own, OWN_SESSION_TEXT.as_bytes(), 0o644)?;
    run.record.note_laid(host, &path)?;
    Ok(json!({ "session": path, "laid": true }))
}
