//! `verify --licences` for one store: the sources file of the store, checked with the store's policy.

use std::path::Path;

use rachi_agent::AgentError;

use crate::catalog::check_catalog;
use crate::licences::{LicenceReport, check_licences};
use crate::releases::{Promise, ReleaseSource, check_promises, check_releases};
use crate::report::VerifyReport;
use crate::sample::{SourceHasher, check_sample};
use crate::sources::SourcesFile;
use crate::stores::Store;

/// Checks the entries of `store.sources` (relative to `root`; a missing file has none) with the store's
/// `open_policy`: a store with `licences = "any"` forbids nothing.
pub fn verify_licences(root: &Path, store: &Store) -> Result<LicenceReport, AgentError> {
    let file = SourcesFile::read(&root.join(&store.sources))?;
    Ok(check_licences(file.images(), store.open_policy()))
}

/// What `verify` was asked to do; at least one part is needed.
#[derive(Debug, Clone, Copy, Default)]
pub struct Checks {
    pub licences: bool,
    pub releases: bool,
    pub sample: Option<usize>,
    pub seed: Option<u64>,
}

/// Runs the asked checks of one store. `releases` and `hasher` are only used by the parts that need them.
pub fn run(
    root: &Path,
    store: &Store,
    checks: Checks,
    releases: &impl ReleaseSource,
    hasher: &impl SourceHasher,
) -> Result<VerifyReport, AgentError> {
    if !(checks.licences || checks.releases || checks.sample.is_some()) {
        return Err(AgentError::invalid_input(
            "verify needs --licences, --releases or --sample N",
        ));
    }
    if checks.sample == Some(0) {
        return Err(AgentError::invalid_input("--sample must be at least 1"));
    }
    let file = SourcesFile::read(&root.join(&store.sources))?;
    let licences = checks
        .licences
        .then(|| check_licences(file.images(), store.open_policy()));
    let releases = if checks.releases {
        Some(check_releases(file.images(), releases)?)
    } else {
        None
    };
    let sample = checks
        .sample
        .map(|count| check_sample(file.images(), count, checks.seed, hasher));
    Ok(VerifyReport::new(licences, releases, sample))
}

/// The release check of a repository seen only through its published catalog: the same checker as the
/// `--releases` of a clone, fed the catalog's pictures instead of the sources file's.
pub fn run_catalog(
    catalog: &serde_json::Value,
    releases: &impl ReleaseSource,
) -> Result<VerifyReport, AgentError> {
    check_catalog(catalog).map_err(AgentError::invalid_input)?;
    let report = check_promises(&Promise::of_catalog(catalog), releases)?;
    Ok(VerifyReport::new(None, Some(report), None))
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

    struct NoReleases;
    impl ReleaseSource for NoReleases {
        fn assets(&self, _tag: &str) -> Result<Option<Vec<crate::releases::Asset>>, AgentError> {
            Ok(None)
        }
    }

    struct NoHasher;
    impl SourceHasher for NoHasher {
        fn sha256_of_source(&self, source: &str) -> Result<String, AgentError> {
            Err(crate::error::net_unavailable(source, "offline"))
        }
    }

    #[test]
    fn run_catalog_refuses_a_document_that_is_no_catalog() {
        let refused = run_catalog(&serde_json::json!({"images": [{"id": "a"}]}), &NoReleases);
        assert_eq!(refused.unwrap_err().id(), "input.invalid");
    }

    #[test]
    fn run_catalog_reports_a_picture_without_an_asset_as_missing() {
        let catalog = serde_json::json!({"images": [{"id": "a", "sha256": "ab"}]});
        let report = run_catalog(&catalog, &NoReleases).unwrap();
        assert_eq!(report.releases.unwrap().missing.len(), 1);
        assert!(report.licences.is_none() && report.sample.is_none());
    }

    #[test]
    fn run_needs_a_check_and_a_positive_sample() {
        let root = tempfile::tempdir().unwrap();
        let store = open_store();
        let none = run(
            root.path(),
            &store,
            Checks::default(),
            &NoReleases,
            &NoHasher,
        );
        assert_eq!(none.unwrap_err().id(), "input.invalid");
        let zero = Checks {
            sample: Some(0),
            ..Checks::default()
        };
        assert!(run(root.path(), &store, zero, &NoReleases, &NoHasher).is_err());
    }

    #[test]
    fn run_combines_the_parts_and_decides_the_exit() {
        let root = root_with(&[entry("aa", "CC-BY-NC-4.0", "x", "")]);
        let checks = Checks {
            licences: true,
            releases: true,
            sample: Some(1),
            seed: Some(7),
        };
        let report = run(root.path(), &open_store(), checks, &NoReleases, &NoHasher).unwrap();
        assert_eq!(report.licences.as_ref().unwrap().forbidden.len(), 1);
        assert_eq!(report.releases.as_ref().unwrap().missing.len(), 1);
        assert_eq!(report.sample.as_ref().unwrap().failed.len(), 1);
        assert_eq!(report.exit_code(), rachi_agent::ExitCode::ProblemsFound);
        assert!(!report.ok);
    }
}
