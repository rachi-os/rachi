//! Where the checking child is: the program beside the bridge.

use std::path::{Path, PathBuf};
use std::process::Command;

pub const AUTH_PROGRAM: &str = "rachi-lock-auth";

/// The command that starts the checking child; `None` when this program's own path is unknown.
pub fn auth_command() -> Option<Command> {
    std::env::current_exe()
        .ok()
        .map(|own| Command::new(beside(&own)))
}

fn beside(own: &Path) -> PathBuf {
    own.with_file_name(AUTH_PROGRAM)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_child_is_the_program_beside_the_bridge() {
        assert_eq!(
            beside(Path::new("/opt/rachi/rachi-lock-bridge")),
            PathBuf::from("/opt/rachi/rachi-lock-auth")
        );
    }
}
