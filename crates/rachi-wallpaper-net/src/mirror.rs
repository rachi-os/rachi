//! `repo copy`, the mirror: which sets, objects releases and files a fork still needs, and the work of
//! putting them there. Reads go through the GitHub read client, writes through `gh`; an asset that is
//! already in a release of the fork is never touched.

use std::collections::BTreeMap;
use std::path::Path;

use rachi_agent::AgentError;
use rachi_wallpaper::catalog::{catalog_hashes, check_catalog};
use rachi_wallpaper::releases::release_tag;
use rachi_wallpaper::write_json_atomic;
use serde_json::Value;

use crate::gh::GhRunner;
use crate::github::{GithubReleases, Release, RemoteAsset};
use crate::publish::{UPLOAD_HOST, create_release, upload_asset};
use crate::sync::set_tags;
use crate::throttle::Throttle;

const MAX_ASSET_BYTES: u64 = 256 * 1024 * 1024;
const CATALOG_ASSET: &str = "catalog.json";

/// One file of the source's `objects-<hex>` release to put into the same release of the fork.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transfer {
    pub release: String,
    pub asset: RemoteAsset,
    /// The sha256 the downloaded bytes must have, when it is known
    pub expected: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    CreateRelease(String),
    Mirror(Transfer),
    PublishCatalog {
        tag: String,
        catalog: Value,
        size: u64,
    },
}

impl Step {
    pub fn describe(&self, source: &str, fork: &str) -> String {
        match self {
            Self::CreateRelease(tag) => format!("gh release create {tag} --repo {fork}"),
            Self::Mirror(transfer) => format!(
                "download {source} {}/{} and gh release upload it to {fork} ({} bytes)",
                transfer.release, transfer.asset.name, transfer.asset.size
            ),
            Self::PublishCatalog { tag, size, .. } => format!(
                "gh release create {tag} --repo {fork}, gh release upload {tag} {CATALOG_ASSET} ({size} bytes)"
            ),
        }
    }

    fn bytes(&self) -> u64 {
        match self {
            Self::CreateRelease(_) => 0,
            Self::Mirror(transfer) => transfer.asset.size,
            Self::PublishCatalog { size, .. } => *size,
        }
    }
}

#[derive(Debug, Default)]
pub struct MirrorPlan {
    pub sets: Vec<String>,
    pub steps: Vec<Step>,
    /// Hashes of the catalogs that the source's objects releases do not hold
    pub missing: usize,
}

impl MirrorPlan {
    /// What is downloaded from the source, and so what is uploaded to the fork.
    pub fn bytes(&self) -> u64 {
        self.steps.iter().map(Step::bytes).sum()
    }
}

/// The releases of one repository, each read once; `None` reader is a repository that does not exist yet.
struct Held<'a> {
    reader: Option<&'a GithubReleases>,
    known: BTreeMap<String, Option<Release>>,
}

impl<'a> Held<'a> {
    fn new(reader: Option<&'a GithubReleases>) -> Self {
        Self {
            reader,
            known: BTreeMap::new(),
        }
    }

    fn release(&mut self, tag: &str) -> Result<Option<&Release>, AgentError> {
        if !self.known.contains_key(tag) {
            let found = match self.reader {
                Some(reader) => reader.release(tag)?,
                None => None,
            };
            self.known.insert(tag.to_owned(), found);
        }
        Ok(self.known[tag].as_ref())
    }
}

/// An original is its own sha256; any other file only what GitHub computed for it.
fn expected_hash(asset: &RemoteAsset, hash: &str) -> Option<String> {
    let plain_original = asset
        .name
        .strip_prefix(&format!("{hash}."))
        .is_some_and(|rest| !rest.contains('.'));
    if plain_original {
        return Some(hash.to_owned());
    }
    asset
        .digest
        .as_deref()
        .and_then(|digest| digest.strip_prefix("sha256:"))
        .map(str::to_owned)
}

/// What the fork lacks of the sets `chosen` (or the newest one) of `source`. `fork` is `None` while the fork
/// does not exist (a dry run): then it holds nothing.
pub fn plan_mirror(
    source: &GithubReleases,
    fork: Option<&GithubReleases>,
    chosen: &[String],
) -> Result<MirrorPlan, AgentError> {
    let tags = set_tags(source, chosen)?;
    let mut hashes = Vec::new();
    let mut catalogs = Vec::new();
    for tag in &tags {
        let catalog = source
            .catalog(tag)?
            .ok_or_else(|| AgentError::invalid_input(format!("{tag} has no catalog.json")))?;
        check_catalog(&catalog).map_err(AgentError::invalid_input)?;
        for hash in catalog_hashes(&catalog) {
            if !hash.chars().all(|digit| digit.is_ascii_hexdigit()) || hash.is_empty() {
                return Err(AgentError::invalid_input(format!(
                    "{tag}: {hash:?} is not a sha256"
                )));
            }
            if !hashes.contains(&hash) {
                hashes.push(hash);
            }
        }
        catalogs.push((tag.clone(), catalog));
    }
    let mut plan = MirrorPlan {
        sets: tags,
        ..MirrorPlan::default()
    };
    let (mut at_source, mut at_fork) = (Held::new(Some(source)), Held::new(fork));
    let mut created = Vec::new();
    for hash in &hashes {
        let tag = release_tag(hash);
        let wanted: Vec<RemoteAsset> = at_source
            .release(&tag)?
            .map(|release| {
                release
                    .assets
                    .iter()
                    .filter(|asset| asset.name.starts_with(&format!("{hash}.")))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        if wanted.is_empty() {
            plan.missing += 1;
            continue;
        }
        let present: Option<Vec<String>> = at_fork.release(&tag)?.map(|release| {
            release
                .assets
                .iter()
                .map(|asset| asset.name.clone())
                .collect()
        });
        let lacking: Vec<RemoteAsset> = wanted
            .into_iter()
            .filter(|asset| {
                present
                    .as_ref()
                    .is_none_or(|names| !names.contains(&asset.name))
            })
            .collect();
        if lacking.is_empty() {
            continue;
        }
        if present.is_none() && !created.contains(&tag) {
            created.push(tag.clone());
            plan.steps.push(Step::CreateRelease(tag.clone()));
        }
        plan.steps.extend(lacking.into_iter().map(|asset| {
            Step::Mirror(Transfer {
                release: tag.clone(),
                expected: expected_hash(&asset, hash),
                asset,
            })
        }));
    }
    for (tag, catalog) in catalogs {
        if at_fork.release(&tag)?.is_some() {
            continue;
        }
        let size = at_source
            .release(&tag)?
            .and_then(|release| {
                release
                    .assets
                    .iter()
                    .find(|asset| asset.name == CATALOG_ASSET)
            })
            .map_or(0, |asset| asset.size);
        plan.steps.push(Step::PublishCatalog { tag, catalog, size });
    }
    Ok(plan)
}

/// Runs the steps: files are downloaded one at a time into `work`, uploaded, and removed.
pub fn apply_mirror(
    plan: &MirrorPlan,
    fork: &str,
    source: &GithubReleases,
    runner: &dyn GhRunner,
    throttle: &mut Throttle,
    work: &Path,
) -> Result<(), AgentError> {
    for step in &plan.steps {
        match step {
            Step::CreateRelease(tag) => create_release(runner, fork, tag)?,
            Step::Mirror(transfer) => mirror_one(transfer, fork, source, runner, throttle, work)?,
            Step::PublishCatalog { tag, catalog, .. } => {
                let file = work.join(tag).join(CATALOG_ASSET);
                write_json_atomic(&file, catalog)?;
                create_release(runner, fork, tag)?;
                throttle.wait(UPLOAD_HOST);
                upload_asset(runner, fork, tag, &file)?;
            }
        }
    }
    Ok(())
}

fn mirror_one(
    transfer: &Transfer,
    fork: &str,
    source: &GithubReleases,
    runner: &dyn GhRunner,
    throttle: &mut Throttle,
    work: &Path,
) -> Result<(), AgentError> {
    let name = &transfer.asset.name;
    if name.contains(['/', '\\']) || name.starts_with('.') {
        return Err(AgentError::invalid_input(format!(
            "{name:?} is not a file name"
        )));
    }
    let file = work.join(name);
    source.download(
        &transfer.asset.download_url,
        &file,
        transfer.expected.as_deref(),
        MAX_ASSET_BYTES,
    )?;
    throttle.wait(UPLOAD_HOST);
    let uploaded = upload_asset(runner, fork, &transfer.release, &file);
    let _ = std::fs::remove_file(&file);
    uploaded
}
