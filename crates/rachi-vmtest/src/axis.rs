//! The axes a scenario declares with `#[vmtest]`.

use std::fmt;

/// The `shell` axis (ADR-0042): which implementation of the kind `shell` is
/// enabled while the scenario runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShellKind {
    /// `shell.rachi`, enabled the way a user enables it: `rachi module enable`.
    Rachi,
    /// No implementation is enabled. A state, not a module: nothing is enabled
    /// to reach it.
    None,
}

impl ShellKind {
    pub const ALL: [ShellKind; 2] = [ShellKind::Rachi, ShellKind::None];

    /// The value as `#[vmtest(shell = [...])]` spells it.
    pub fn name(self) -> &'static str {
        match self {
            ShellKind::Rachi => "rachi",
            ShellKind::None => "none",
        }
    }

    /// The module to enable, or none.
    pub fn module(self) -> Option<&'static str> {
        match self {
            ShellKind::Rachi => Some("shell.rachi"),
            ShellKind::None => None,
        }
    }
}

impl fmt::Display for ShellKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.name())
    }
}

#[cfg(test)]
mod tests {
    use super::ShellKind;

    #[test]
    fn only_a_real_implementation_names_a_module() {
        assert_eq!(ShellKind::Rachi.module(), Some("shell.rachi"));
        assert_eq!(ShellKind::None.module(), None);
        for shell in ShellKind::ALL {
            assert_eq!(shell.to_string(), shell.name());
        }
    }
}
