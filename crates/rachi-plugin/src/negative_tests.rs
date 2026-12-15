//! The table of negative-branch tests: every right the manifest format knows names the test
//! that proves a plugin without that right is refused (ADR-0041 p. 6, 05.3: a right without
//! such a test does not appear in the manifest).

use crate::gate::Right;

/// A right kind and the test of its negative branch.
#[derive(Clone, Copy, Debug)]
pub struct Entry {
    pub kind: &'static str,
    /// The name of the test function, found by `fn <name>` somewhere in the workspace sources.
    pub test: &'static str,
}

pub const TABLE: [Entry; 2] = [
    Entry {
        kind: "ipc",
        test: "plugin_without_right_gets_code_3_on_wm_window_action",
    },
    Entry {
        kind: "polkit",
        test: "gated_authority_denies_undeclared_action_with_code_3",
    },
];

/// The kind name of a gated right. The `match` is exhaustive: a new `Right` variant does not
/// compile until it is named here, and then `every_permission_kind_has_a_negative_test` asks for
/// its row in `TABLE`.
pub fn kind_of(right: &Right) -> &'static str {
    match right {
        Right::Ipc(_) => "ipc",
        Right::Polkit(_) => "polkit",
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::fs;
    use std::path::{Path, PathBuf};

    use super::{TABLE, kind_of};
    use crate::gate::Right;
    use crate::permissions::ALLOWLIST;

    fn workspace_root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    fn rust_sources(dir: &Path, found: &mut Vec<PathBuf>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name();
            if path.is_dir() {
                if name != "target" && name != ".git" && name != ".jj" {
                    rust_sources(&path, found);
                }
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                found.push(path);
            }
        }
    }

    fn defines_function(sources: &[PathBuf], name: &str) -> bool {
        let needle = format!("fn {name}(");
        sources
            .iter()
            .filter_map(|path| fs::read_to_string(path).ok())
            .any(|text| text.contains(&needle))
    }

    fn known_kinds() -> BTreeSet<&'static str> {
        let samples = [Right::Ipc(String::new()), Right::Polkit(String::new())];
        let gated: BTreeSet<&str> = samples.iter().map(kind_of).collect();
        let parsed: BTreeSet<&str> = ALLOWLIST.iter().map(|row| row.right).collect();
        assert_eq!(
            gated, parsed,
            "the kinds the manifest accepts and the rights the gate decides differ"
        );
        parsed
    }

    #[test]
    fn every_permission_kind_has_a_negative_test() {
        let mut sources = Vec::new();
        rust_sources(&workspace_root(), &mut sources);
        let tabled: BTreeSet<&str> = TABLE.iter().map(|entry| entry.kind).collect();
        for kind in known_kinds() {
            assert!(
                tabled.contains(kind),
                "the permission kind `{kind}` has no negative-branch test in TABLE"
            );
        }
        for entry in TABLE {
            assert!(
                defines_function(&sources, entry.test),
                "`{}`: no test `fn {}` in the workspace",
                entry.kind,
                entry.test
            );
        }
        assert_eq!(tabled.len(), TABLE.len(), "a kind is listed twice");
    }

    /// Where the real polkit may be made: its own crate and the gate. Everything else gets it
    /// through `polkit_gate::system_authority` (ADR-0066 p. 1).
    const POLKIT_MAKERS: [&str; 2] = [
        "crates/rachi-dbus/",
        "crates/rachi-plugin/src/polkit_gate.rs",
    ];

    fn asks_polkit_around_the_gate(relative: &str, text: &str) -> bool {
        let direct = ["SystemAuthority", "::new("].concat();
        text.contains(&direct)
            && !POLKIT_MAKERS
                .iter()
                .any(|maker| relative.starts_with(maker))
    }

    /// A service with polkit actions that does not put the gate in front of polkit is not accepted.
    #[test]
    fn no_service_asks_polkit_around_the_gate() {
        let root = workspace_root().canonicalize().expect("the workspace");
        let mut sources = Vec::new();
        rust_sources(&root, &mut sources);
        let mut gated = 0;
        for path in &sources {
            let relative = path.strip_prefix(&root).expect("under the root");
            let relative = relative.to_string_lossy();
            let text = fs::read_to_string(path).unwrap_or_default();
            assert!(
                !asks_polkit_around_the_gate(&relative, &text),
                "{relative} makes the polkit authority itself: use rachi_plugin::polkit_gate::system_authority"
            );
            let in_a_tool = relative.starts_with("tools/");
            gated += usize::from(in_a_tool && text.contains("system_authority("));
        }
        assert!(
            gated >= 2,
            "the package helper and the input daemon use the gate, found {gated}"
        );
        // The rule itself is alive.
        let direct = ["let polkit = SystemAuthority", "::new(connection);"].concat();
        assert!(asks_polkit_around_the_gate(
            "tools/new-daemon/src/main.rs",
            &direct
        ));
        assert!(!asks_polkit_around_the_gate(
            "crates/rachi-dbus/src/polkit.rs",
            &direct
        ));
    }

    #[test]
    fn a_kind_without_an_entry_is_noticed() {
        let tabled: BTreeSet<&str> = TABLE.iter().map(|entry| entry.kind).collect();
        assert!(!tabled.contains("filesystem"));
        assert!(!defines_function(&[], "no_such_test"));
    }
}
