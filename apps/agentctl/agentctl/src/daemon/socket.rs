//! Where the daemon's socket is.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use agentctl_core::paths::Paths;

const FILE: &str = "agentctl.sock";
/// The shared folder of the user daemons of RachiOS below the runtime directory (spec 10.2).
const SHARED_FOLDER: &str = "rachi";

/// `AGENTCTL_SOCKET` when set. A sandbox (`AGENTCTL_HOME` or `AGENTCTL_RUNTIME_DIR`) keeps
/// the socket in its own runtime folder, so a test never meets the real daemon. Otherwise
/// `$XDG_RUNTIME_DIR/rachi/agentctl.sock`.
pub fn socket_path(environment: &HashMap<String, String>, paths: &Paths) -> PathBuf {
    let value = |name: &str| environment.get(name).filter(|text| !text.is_empty());
    if let Some(explicit) = value("AGENTCTL_SOCKET") {
        return PathBuf::from(explicit);
    }
    let sandboxed = value("AGENTCTL_HOME").is_some() || value("AGENTCTL_RUNTIME_DIR").is_some();
    match value("XDG_RUNTIME_DIR") {
        Some(runtime) if !sandboxed => Path::new(runtime).join(SHARED_FOLDER).join(FILE),
        _ => paths.runtime_dir.join(FILE),
    }
}
