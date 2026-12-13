//! `maint publish`, the offline half: which files go to which `objects-<hex>` release, and what the releases
//! already hold. Nothing is sent from here; the network crate runs the decision through `gh`.
//!
//! Only images listed in `sources.toml` are published (a licence or the author's permission is on record);
//! an asset that is already in a release is never overwritten.

use std::collections::BTreeMap;
use std::path::PathBuf;

use rachi_agent::AgentError;
use schemars::JsonSchema;
use serde::Serialize;

use crate::error::hash_mismatch;
use crate::hash::sha256_file;
use crate::object_store::{has_object, object_info, object_paths};
use crate::releases::{ReleaseSource, release_tag};
use crate::sources::Image;
use std::path::Path;

/// One file to put into a release: the original of an object, then its screen preview.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Upload {
    pub release: String,
    pub name: String,
    pub path: PathBuf,
    /// What GitHub must report as the digest of this asset once it is there.
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Plan {
    pub uploads: Vec<Upload>,
    /// Entries whose object is not in `local/objects`: nothing to publish for them here.
    pub not_local: usize,
}

/// The files of the entries of `sources.toml` whose object is in `local/objects`; a withdrawn entry and a
/// repeated hash count once or not at all. The original is hashed first: a file that does not hash to its
/// name is `wallpaper.hash_mismatch` before anything is sent.
pub fn plan(root: &Path, images: &[Image]) -> Result<Plan, AgentError> {
    let mut found = Plan::default();
    let mut seen = Vec::new();
    for image in images {
        let Some(sha) = image.sha256.as_deref().filter(|sha| !sha.is_empty()) else {
            continue;
        };
        if image.withdrawn.is_some() || seen.contains(&sha) {
            continue;
        }
        seen.push(sha);
        if !has_object(root, sha) {
            found.not_local += 1;
            continue;
        }
        found.uploads.extend(object_uploads(root, sha)?);
    }
    Ok(found)
}

fn object_uploads(root: &Path, sha: &str) -> Result<Vec<Upload>, AgentError> {
    let ext = object_info(root, sha)
        .and_then(|info| info.get("ext")?.as_str().map(str::to_owned))
        .unwrap_or_default();
    let paths = object_paths(root, sha, &ext);
    let actual = sha256_file(&paths.original)?;
    if actual != sha {
        return Err(hash_mismatch(&paths.original, sha, &actual));
    }
    if !paths.screen.is_file() {
        return Err(AgentError::invalid_input(format!(
            "{} is missing from local/objects",
            paths.screen.display()
        )));
    }
    let release = release_tag(sha);
    let screen_sha = sha256_file(&paths.screen)?;
    Ok([(paths.original, actual), (paths.screen, screen_sha)]
        .into_iter()
        .map(|(path, digest)| Upload {
            release: release.clone(),
            name: path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
            path,
            sha256: digest,
        })
        .collect())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Upload,
    Skip,
}

/// What to do with each planned file, and which releases do not exist yet.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Decision {
    pub items: Vec<(Action, Upload)>,
    pub releases_to_create: Vec<String>,
}

/// Looks at what the releases hold. An asset that is there with the expected digest is skipped; one with
/// another digest (or none) stops the run with `wallpaper.hash_mismatch`, before anything is sent.
pub fn decide(plan: &Plan, releases: &dyn ReleaseSource) -> Result<Decision, AgentError> {
    let mut held: BTreeMap<String, Option<BTreeMap<String, Option<String>>>> = BTreeMap::new();
    let mut decision = Decision::default();
    for upload in &plan.uploads {
        if !held.contains_key(&upload.release) {
            let assets = releases.assets(&upload.release)?.map(|assets| {
                assets
                    .into_iter()
                    .map(|asset| (asset.name, asset.digest))
                    .collect()
            });
            if assets.is_none() {
                decision.releases_to_create.push(upload.release.clone());
            }
            held.insert(upload.release.clone(), assets);
        }
        let existing = held[&upload.release]
            .as_ref()
            .and_then(|assets| assets.get(&upload.name));
        let action = match existing {
            None => Action::Upload,
            Some(digest) if digest.as_deref() == Some(&format!("sha256:{}", upload.sha256)) => {
                Action::Skip
            }
            Some(digest) => {
                let name = format!("{}/{}", upload.release, upload.name);
                let actual = digest.clone().unwrap_or_else(|| "no digest".to_owned());
                return Err(hash_mismatch(Path::new(&name), &upload.sha256, &actual));
            }
        };
        decision.items.push((action, upload.clone()));
    }
    Ok(decision)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct AssetRow {
    pub release: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct PublishReport {
    pub dry_run: bool,
    pub releases_to_create: Vec<String>,
    pub upload: Vec<AssetRow>,
    pub skip: Vec<AssetRow>,
    /// Entries of `sources.toml` whose object is not in `local/objects`.
    pub not_local: usize,
}

impl Decision {
    pub fn report(&self, dry_run: bool, not_local: usize) -> PublishReport {
        let rows = |wanted: Action| {
            self.items
                .iter()
                .filter(|(action, _)| *action == wanted)
                .map(|(_, upload)| AssetRow {
                    release: upload.release.clone(),
                    name: upload.name.clone(),
                })
                .collect()
        };
        PublishReport {
            dry_run,
            releases_to_create: self.releases_to_create.clone(),
            upload: rows(Action::Upload),
            skip: rows(Action::Skip),
            not_local,
        }
    }
}

/// The lines of the text answer.
pub fn format_report(report: &PublishReport) -> String {
    let verb = if report.dry_run { "would" } else { "did" };
    let mut lines: Vec<String> = report
        .releases_to_create
        .iter()
        .map(|tag| format!("{verb} create release {tag}"))
        .collect();
    lines.extend(
        report
            .upload
            .iter()
            .map(|row| format!("{verb} upload {}/{}", row.release, row.name)),
    );
    lines.extend(report.skip.iter().map(|row| {
        format!(
            "skip   {}/{} (already there, digest matches)",
            row.release, row.name
        )
    }));
    lines.push(format!(
        "{} to upload, {} skipped, {} release(s) to create, {} not in local/objects",
        report.upload.len(),
        report.skip.len(),
        report.releases_to_create.len(),
        report.not_local
    ));
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use std::fs;

    use sha2::{Digest, Sha256};

    use super::*;
    use crate::hash::hex;
    use crate::releases::Asset;
    use crate::sources::Withdrawn;

    struct Releases(BTreeMap<String, Vec<Asset>>);

    impl ReleaseSource for Releases {
        fn assets(&self, tag: &str) -> Result<Option<Vec<Asset>>, AgentError> {
            Ok(self.0.get(tag).cloned())
        }
    }

    fn sha_of(content: &[u8]) -> String {
        hex(&Sha256::digest(content))
    }

    fn put_object(root: &Path, content: &[u8]) -> String {
        let sha = sha_of(content);
        let paths = object_paths(root, &sha, "jpg");
        fs::create_dir_all(paths.original.parent().unwrap()).unwrap();
        fs::write(&paths.original, content).unwrap();
        fs::write(&paths.screen, [b"screen-".as_slice(), content].concat()).unwrap();
        fs::write(&paths.info, r#"{"ext": "jpg"}"#).unwrap();
        sha
    }

    fn entry(sha: &str) -> Image {
        Image {
            sha256: Some(sha.to_owned()),
            ..Image::default()
        }
    }

    fn digest_of(upload: &Upload) -> Option<String> {
        Some(format!("sha256:{}", upload.sha256))
    }

    fn release_with(uploads: &[&Upload]) -> Vec<Asset> {
        uploads
            .iter()
            .map(|upload| Asset {
                name: upload.name.clone(),
                digest: digest_of(upload),
            })
            .collect()
    }

    #[test]
    fn publish_plan_only_sources_entries() {
        let root = tempfile::tempdir().unwrap();
        let listed = put_object(root.path(), b"listed");
        put_object(root.path(), b"stray");
        let withdrawn = put_object(root.path(), b"withdrawn");
        let gone = "e".repeat(64);
        let mut retired = entry(&withdrawn);
        retired.withdrawn = Some(Withdrawn {
            reason: None,
            date: None,
        });
        let found = plan(
            root.path(),
            &[entry(&listed), entry(&listed), retired, entry(&gone)],
        )
        .unwrap();
        assert_eq!(found.not_local, 1);
        assert_eq!(found.uploads.len(), 2);
        assert!(
            found
                .uploads
                .iter()
                .all(|upload| upload.name.starts_with(&listed))
        );
        assert_eq!(found.uploads[0].release, release_tag(&listed));
        assert!(found.uploads[1].name.ends_with(".screen.webp"));
    }

    #[test]
    fn publish_verifies_local_sha_first() {
        let root = tempfile::tempdir().unwrap();
        let sha = put_object(root.path(), b"one");
        let original = object_paths(root.path(), &sha, "jpg").original;
        fs::write(original, b"tampered").unwrap();
        let error = plan(root.path(), &[entry(&sha)]).unwrap_err();
        assert_eq!(error.id(), "wallpaper.hash_mismatch");
    }

    #[test]
    fn publish_skips_existing_asset() {
        let root = tempfile::tempdir().unwrap();
        let sha = put_object(root.path(), b"one");
        let found = plan(root.path(), &[entry(&sha)]).unwrap();
        let [original, screen] = &found.uploads[..] else {
            panic!("two files")
        };
        let held = Releases(BTreeMap::from([(
            release_tag(&sha),
            release_with(&[original]),
        )]));
        let decision = decide(&found, &held).unwrap();
        assert_eq!(decision.items[0].0, Action::Skip);
        assert_eq!(decision.items[1], (Action::Upload, screen.clone()));
        assert!(decision.releases_to_create.is_empty());
    }

    #[test]
    fn publish_digest_mismatch_stops() {
        let root = tempfile::tempdir().unwrap();
        let sha = put_object(root.path(), b"one");
        let found = plan(root.path(), &[entry(&sha)]).unwrap();
        for digest in [Some(format!("sha256:{}", "0".repeat(64))), None] {
            let held = Releases(BTreeMap::from([(
                release_tag(&sha),
                vec![Asset {
                    name: found.uploads[0].name.clone(),
                    digest,
                }],
            )]));
            let error = decide(&found, &held).unwrap_err();
            assert_eq!(error.id(), "wallpaper.hash_mismatch");
        }
    }

    #[test]
    fn a_missing_release_is_listed_once() {
        let root = tempfile::tempdir().unwrap();
        let sha = put_object(root.path(), b"one");
        let found = plan(root.path(), &[entry(&sha)]).unwrap();
        let decision = decide(&found, &Releases(BTreeMap::new())).unwrap();
        assert_eq!(decision.releases_to_create, [release_tag(&sha)]);
        assert!(
            decision
                .items
                .iter()
                .all(|(action, _)| *action == Action::Upload)
        );
    }
}
