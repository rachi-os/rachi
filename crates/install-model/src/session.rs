//! What a desktop with our session runs: one list for the installer and for adopt.

/// The module of the shell (ADR-0042: `rachi module enable shell.<id>`); the shell is the
/// only implementation of its kind before v1.0.
pub const SHELL_MODULE: &str = "shell.rachi";

/// The user units that run in our session (they hang on `rachi-session.target`), enabled for
/// every user.
pub const SESSION_USER_UNITS: &[&str] = &[
    "rachi-idle.service",
    "rachi-notifyd.service",
    "rachi-shell.service",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_units_are_user_units_of_ours_and_listed_once() {
        for unit in SESSION_USER_UNITS {
            assert!(
                unit.starts_with("rachi-") && unit.ends_with(".service"),
                "{unit}"
            );
        }
        let mut sorted = SESSION_USER_UNITS.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), SESSION_USER_UNITS.len());
    }

    #[test]
    fn the_module_is_a_shell() {
        assert!(SHELL_MODULE.starts_with("shell."));
    }
}
