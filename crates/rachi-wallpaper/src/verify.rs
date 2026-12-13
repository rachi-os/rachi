//! `verify --licences` for one store: the sources file of the store, checked with the store's policy.

use std::path::Path;

use rachi_agent::AgentError;

use crate::licences::{LicenceReport, check_licences};
use crate::sources::SourcesFile;
use crate::stores::Store;

/// Checks the entries of `store.sources` (relative to `root`; a missing file has none) with the store's
/// `open_policy`: a store with `licences = "any"` forbids nothing.
pub fn verify_licences(root: &Path, store: &Store) -> Result<LicenceReport, AgentError> {
    let file = SourcesFile::read(&root.join(&store.sources))?;
    Ok(check_licences(file.images(), store.open_policy()))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::stores::{Policy, Visibility};

    fn entry(sha_head: &str, licence: &str, author: &str, extra: &str) -> String {
        let sha = sha_head.repeat(32);
        format!(
            "[[image]]\nid = \"x-{sha_head}\"\nlicence = \"{licence}\"\nauthor = \"{author}\"\nsource = \"https://example.org/{sha_head}\"\nsha256 = \"{sha}\"\n{extra}\n"
        )
    }

    fn root_with(blocks: &[String]) -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        fs::write(root.path().join("sources.toml"), blocks.join("\n")).unwrap();
        root
    }

    fn open_store() -> Store {
        Store::built_in()
    }

    #[test]
    fn verify_open_licence_ok() {
        let root = root_with(&[
            entry("aa", "CC0-1.0", "Someone", ""),
            entry("bb", "CC-BY-4.0", "Someone", ""),
            entry("cc", "PDM-1.0", "", ""),
            entry(
                "dd",
                "permission",
                "Ann",
                "permission_date = \"2026-12-01\"",
            ),
        ]);
        let report = verify_licences(root.path(), &open_store()).unwrap();
        assert_eq!((report.checked, report.forbidden.len()), (4, 0));
    }

    #[test]
    fn verify_unknown_needs_exception() {
        let root = root_with(&[entry("aa", "unknown", "Ann", "")]);
        let report = verify_licences(root.path(), &open_store()).unwrap();
        assert_eq!(report.forbidden.len(), 1);
        assert!(report.forbidden[0].problem.contains("exception"));
    }

    #[test]
    fn verify_owner_exception_counted_separately() {
        let extra = "exception = \"owner\"\nexception_date = \"2026-12-13\"";
        let root = root_with(&[
            entry("aa", "unknown", "Ann", extra),
            entry("bb", "CC0-1.0", "x", ""),
        ]);
        let report = verify_licences(root.path(), &open_store()).unwrap();
        assert_eq!(
            (
                report.forbidden.len(),
                report.owner_exceptions,
                report.checked
            ),
            (0, 1, 2)
        );
    }

    #[test]
    fn verify_cc_by_needs_author() {
        let root = root_with(&[entry("aa", "CC-BY-4.0", "", "")]);
        let report = verify_licences(root.path(), &open_store()).unwrap();
        assert_eq!(report.forbidden[0].problem, "CC-BY-4.0 needs the author");
    }

    #[test]
    fn verify_forbidden_skips_withdrawn_entries() {
        let root = root_with(&[
            entry("aa", "CC-BY-4.0", "", ""),
            entry("bb", "Pexels-License", "x", ""),
            entry("cc", "permission", "Ann", ""),
            entry("dd", "CC-BY-NC-4.0", "x", ""),
            entry(
                "ee",
                "CC-BY-NC-4.0",
                "x",
                "withdrawn = { reason = \"x\", date = \"2026-12-01\" }",
            ),
        ]);
        let report = verify_licences(root.path(), &open_store()).unwrap();
        assert_eq!((report.checked, report.forbidden.len()), (4, 4));
    }

    #[test]
    fn verify_uses_the_policy_and_the_sources_file_of_the_store() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("local")).unwrap();
        fs::write(
            root.path().join("local/sources-private.toml"),
            entry("aa", "unknown", "", ""),
        )
        .unwrap();
        let private = Store {
            name: "private".into(),
            repo: "fake/x-private".into(),
            sources: "local/sources-private.toml".into(),
            visibility: Visibility::Private,
            licences: Policy::Any,
        };
        let report = verify_licences(root.path(), &private).unwrap();
        assert_eq!((report.checked, report.forbidden.len()), (1, 0));
        let strict = Store {
            licences: Policy::Open,
            visibility: Visibility::Public,
            ..private
        };
        assert_eq!(
            verify_licences(root.path(), &strict)
                .unwrap()
                .forbidden
                .len(),
            1
        );
    }

    #[test]
    fn verify_empty_or_missing_sources_pass() {
        let root = tempfile::tempdir().unwrap();
        let report = verify_licences(root.path(), &open_store()).unwrap();
        assert_eq!((report.checked, report.forbidden.len()), (0, 0));
    }
}
