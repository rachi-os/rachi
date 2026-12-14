//! `verify --releases`: the sha256 of every entry against the `digest` GitHub reports for its asset.
//! Nothing is downloaded and nothing is written: the release listing comes through [`ReleaseSource`].

use std::collections::BTreeMap;

use rachi_agent::AgentError;
use schemars::JsonSchema;
use serde::Serialize;

use crate::licences::label;
use crate::sources::Image;

const SCREEN_SUFFIX: &str = ".screen.webp";

/// One asset of a release: its file name and the digest GitHub computed (`sha256:<hex>`), when it has one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    pub name: String,
    pub digest: Option<String>,
}

/// Where release listings come from; the HTTP implementation lives in `rachi-wallpaper-net`.
pub trait ReleaseSource {
    /// The assets of the release `tag` in the order the host lists them, or `None` when there is no such release.
    fn assets(&self, tag: &str) -> Result<Option<Vec<Asset>>, AgentError>;
}

/// The release that holds the object: `objects-` and the first hex digit of its sha256.
pub fn release_tag(sha: &str) -> String {
    format!("objects-{}", sha.get(..1).unwrap_or(""))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct MissingAsset {
    pub id: String,
    pub release: String,
    pub sha256: String,
}

/// An entry whose asset cannot vouch for it; the keys follow `verify.py`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(untagged)]
pub enum ReleaseMismatch {
    NoSha {
        id: String,
        problem: String,
    },
    Digest {
        id: String,
        release: String,
        asset: String,
        digest: Option<String>,
        expected: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct ReleaseReport {
    pub checked: usize,
    pub ok: usize,
    pub missing: Vec<MissingAsset>,
    pub mismatched: Vec<ReleaseMismatch>,
}

/// One picture a repository promises: its label and its sha256 (empty when the entry has none).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Promise {
    pub id: String,
    pub sha256: String,
}

impl Promise {
    /// The entries of a sources file that are not withdrawn.
    pub fn of_images(images: &[Image]) -> Vec<Self> {
        images
            .iter()
            .filter(|image| image.withdrawn.is_none())
            .map(|image| Self {
                id: label(image),
                sha256: image.sha256.clone().unwrap_or_default(),
            })
            .collect()
    }

    /// The pictures of a catalog that passed `check_catalog`.
    pub fn of_catalog(document: &serde_json::Value) -> Vec<Self> {
        let text = |entry: &serde_json::Value, key: &str| {
            entry
                .get(key)
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        document
            .get("images")
            .and_then(serde_json::Value::as_array)
            .into_iter()
            .flatten()
            .map(|entry| Self {
                id: text(entry, "id"),
                sha256: text(entry, "sha256"),
            })
            .collect()
    }
}

/// Checks the pictures of a sources file that are not withdrawn. Each release is asked for once.
pub fn check_releases(
    images: &[Image],
    source: &impl ReleaseSource,
) -> Result<ReleaseReport, AgentError> {
    check_promises(&Promise::of_images(images), source)
}

/// Checks that every promised picture has an object asset of its name whose digest is its sha256: the one
/// checker of a clone's sources and of a remote catalog.
pub fn check_promises(
    promises: &[Promise],
    source: &impl ReleaseSource,
) -> Result<ReleaseReport, AgentError> {
    let mut listings: BTreeMap<String, Option<Vec<Asset>>> = BTreeMap::new();
    let mut report = ReleaseReport {
        checked: promises.len(),
        ok: 0,
        missing: Vec::new(),
        mismatched: Vec::new(),
    };
    for promise in promises {
        let id = promise.id.clone();
        let sha = promise.sha256.clone();
        if sha.is_empty() {
            report.mismatched.push(ReleaseMismatch::NoSha {
                id,
                problem: "entry has no sha256".into(),
            });
            continue;
        }
        let release = release_tag(&sha);
        if !listings.contains_key(&release) {
            listings.insert(release.clone(), source.assets(&release)?);
        }
        let prefix = format!("{sha}.");
        let found = listings[&release]
            .iter()
            .flatten()
            .find(|asset| asset.name.starts_with(&prefix) && !asset.name.ends_with(SCREEN_SUFFIX));
        let Some(asset) = found else {
            report.missing.push(MissingAsset {
                id,
                release,
                sha256: sha,
            });
            continue;
        };
        let expected = format!("sha256:{sha}");
        if asset.digest.as_deref() == Some(expected.as_str()) {
            report.ok += 1;
        } else {
            report.mismatched.push(ReleaseMismatch::Digest {
                id,
                release,
                asset: asset.name.clone(),
                digest: asset.digest.clone(),
                expected,
            });
        }
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;
    use crate::error::net_unavailable;

    pub(crate) fn image(sha: &str) -> Image {
        Image {
            id: Some(format!("x-{}", &sha[..2])),
            sha256: Some(sha.to_owned()),
            ..Image::default()
        }
    }

    #[derive(Default)]
    pub(crate) struct FakeReleases {
        pub releases: BTreeMap<String, Vec<Asset>>,
        pub asked: RefCell<Vec<String>>,
        pub unreachable: bool,
    }

    impl ReleaseSource for FakeReleases {
        fn assets(&self, tag: &str) -> Result<Option<Vec<Asset>>, AgentError> {
            if self.unreachable {
                return Err(net_unavailable("https://api.github.com", "down"));
            }
            self.asked.borrow_mut().push(tag.to_owned());
            Ok(self.releases.get(tag).cloned())
        }
    }

    fn asset(name: &str, digest: Option<&str>) -> Asset {
        Asset {
            name: name.to_owned(),
            digest: digest.map(str::to_owned),
        }
    }

    const SHA_A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const SHA_B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    const SHA_C: &str = "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";

    #[test]
    fn release_tag_is_first_hex_digit() {
        assert_eq!(release_tag(SHA_A), "objects-a");
        assert_eq!(release_tag("0f"), "objects-0");
    }

    #[test]
    fn releases_missing_asset_reported() {
        let mut fake = FakeReleases::default();
        fake.releases.insert(
            "objects-a".into(),
            vec![
                asset(&format!("{SHA_A}.jpg"), Some(&format!("sha256:{SHA_A}"))),
                asset(&format!("{SHA_A}.screen.webp"), Some("sha256:other")),
            ],
        );
        let report = check_releases(&[image(SHA_A), image(SHA_B), image(SHA_C)], &fake).unwrap();
        assert_eq!((report.checked, report.ok), (3, 1));
        assert_eq!(report.missing.len(), 2);
        assert_eq!(report.missing[0].release, "objects-b");
        assert_eq!(report.missing[1].sha256, SHA_C);
        assert!(report.mismatched.is_empty());
    }

    #[test]
    fn releases_screen_preview_alone_is_missing() {
        let mut fake = FakeReleases::default();
        fake.releases.insert(
            "objects-a".into(),
            vec![asset(&format!("{SHA_A}.screen.webp"), None)],
        );
        let report = check_releases(&[image(SHA_A)], &fake).unwrap();
        assert_eq!(report.missing.len(), 1);
    }

    #[test]
    fn releases_digest_mismatch_is_error() {
        let mut fake = FakeReleases::default();
        fake.releases.insert(
            "objects-b".into(),
            vec![asset(
                &format!("{SHA_B}.png"),
                Some(&format!("sha256:{}", "0".repeat(64))),
            )],
        );
        let report = check_releases(&[image(SHA_B)], &fake).unwrap();
        assert_eq!(report.ok, 0);
        let ReleaseMismatch::Digest {
            asset, expected, ..
        } = &report.mismatched[0]
        else {
            panic!("a digest mismatch was expected");
        };
        assert_eq!(asset, &format!("{SHA_B}.png"));
        assert_eq!(expected, &format!("sha256:{SHA_B}"));
    }

    #[test]
    fn releases_asset_without_digest_is_mismatch() {
        let mut fake = FakeReleases::default();
        fake.releases.insert(
            "objects-a".into(),
            vec![asset(&format!("{SHA_A}.jpg"), None)],
        );
        let report = check_releases(&[image(SHA_A)], &fake).unwrap();
        assert_eq!(report.mismatched.len(), 1);
    }

    #[test]
    fn releases_entry_without_sha_is_mismatch_and_withdrawn_is_skipped() {
        let fake = FakeReleases::default();
        let mut withdrawn = image(SHA_A);
        withdrawn.withdrawn = Some(crate::sources::Withdrawn {
            reason: None,
            date: None,
        });
        let bare = Image {
            id: Some("bare".into()),
            ..Image::default()
        };
        let report = check_releases(&[withdrawn, bare], &fake).unwrap();
        assert_eq!(report.checked, 1);
        assert!(matches!(
            &report.mismatched[0],
            ReleaseMismatch::NoSha { id, .. } if id == "bare"
        ));
        assert!(fake.asked.borrow().is_empty());
    }

    #[test]
    fn releases_each_release_asked_once() {
        let fake = FakeReleases::default();
        let other = "a".repeat(63) + "1";
        check_releases(&[image(SHA_A), image(&other)], &fake).unwrap();
        assert_eq!(*fake.asked.borrow(), vec!["objects-a".to_owned()]);
    }

    #[test]
    fn releases_unreachable_source_is_net_error() {
        let fake = FakeReleases {
            unreachable: true,
            ..FakeReleases::default()
        };
        let error = check_releases(&[image(SHA_A)], &fake).unwrap_err();
        assert_eq!(error.id(), "net.unavailable");
    }
}
