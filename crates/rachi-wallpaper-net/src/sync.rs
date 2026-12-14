//! `repo sync` of one repository: its sets, their previews and (on request) originals into the local store.
//!
//! The files come from the releases `objects-<first hex digit>` of the mirror first, then of the source.
//! A file already on this machine, from any repository, is never fetched again; a file whose sha256 differs
//! from the promise is thrown away and reported, the run goes on.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use rachi_agent::AgentError;
use rachi_wallpaper::catalog::{catalog_hashes, check_catalog};
use rachi_wallpaper::local_share::downloaded_hashes;
use rachi_wallpaper::write_json_atomic;

use crate::error::{ErrorKind, FetchError};
use crate::github::{GithubReleases, Release, RemoteAsset};

const MAX_ORIGINAL_BYTES: u64 = 256 * 1024 * 1024;
const MAX_PREVIEW_BYTES: u64 = 32 * 1024 * 1024;
const PREVIEW_SUFFIX: &str = ".screen.webp";

/// Where one repository's files go.
pub struct Places {
    pub sets_dir: PathBuf,
    pub objects_dir: PathBuf,
    pub previews_dir: PathBuf,
}

pub struct SyncOptions {
    /// Set tags to take; none means the newest set
    pub sets: Vec<String>,
    pub originals: bool,
    pub dry_run: bool,
}

#[derive(Debug, Default)]
pub struct SyncOutcome {
    pub sets: Vec<String>,
    pub previews: usize,
    pub originals: usize,
    /// Files that were already on this machine
    pub present: usize,
    /// Files neither the mirror nor the source holds
    pub missing: usize,
    /// With `dry_run`: the file names that would be downloaded
    pub would_download: Vec<String>,
    /// One `wallpaper.hash_mismatch` per file thrown away
    pub mismatches: Vec<AgentError>,
}

/// What to fetch from the objects releases: one file by its name and the sha256 it must have, if known.
struct Wanted {
    asset_prefix: String,
    suffix: Option<&'static str>,
}

pub fn sync_repo(
    source: &GithubReleases,
    mirror: Option<&GithubReleases>,
    places: &Places,
    options: &SyncOptions,
) -> Result<SyncOutcome, AgentError> {
    let mut outcome = SyncOutcome::default();
    let mut hashes = Vec::new();
    for tag in set_tags(source, &options.sets)? {
        let catalog = source
            .catalog(&tag)?
            .ok_or_else(|| AgentError::invalid_input(format!("{tag} has no catalog.json")))?;
        check_catalog(&catalog).map_err(AgentError::invalid_input)?;
        for hash in catalog_hashes(&catalog) {
            if !is_hex(&hash) {
                return Err(AgentError::invalid_input(format!(
                    "{tag}: {hash:?} is not a sha256"
                )));
            }
            if !hashes.contains(&hash) {
                hashes.push(hash);
            }
        }
        if !options.dry_run {
            write_json_atomic(&places.sets_dir.join(format!("{tag}.json")), &catalog)?;
        }
        outcome.sets.push(tag);
    }
    let mut releases = Releases::new(source, mirror);
    let held = downloaded_hashes(&places.objects_dir);
    for hash in &hashes {
        fetch_preview(hash, places, options, &mut releases, &mut outcome)?;
        if options.originals && held.contains(hash) {
            outcome.present += 1;
        } else if options.originals {
            fetch_original(hash, places, options, &mut releases, &mut outcome)?;
        }
    }
    Ok(outcome)
}

/// The sets to take: the chosen tags, or the newest set of the repository.
pub fn set_tags(source: &GithubReleases, chosen: &[String]) -> Result<Vec<String>, AgentError> {
    if !chosen.is_empty() {
        return Ok(chosen.to_vec());
    }
    let newest = source
        .latest_set_tag()?
        .ok_or_else(|| AgentError::invalid_input("the repository has no set release"))?;
    Ok(vec![newest])
}

fn is_hex(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|digit| digit.is_ascii_hexdigit())
}

fn fetch_preview(
    hash: &str,
    places: &Places,
    options: &SyncOptions,
    releases: &mut Releases<'_>,
    outcome: &mut SyncOutcome,
) -> Result<(), AgentError> {
    let destination = places.previews_dir.join(format!("{hash}{PREVIEW_SUFFIX}"));
    if destination.exists() {
        outcome.present += 1;
        return Ok(());
    }
    let wanted = Wanted {
        asset_prefix: format!("{hash}{PREVIEW_SUFFIX}"),
        suffix: None,
    };
    let done = fetch(
        hash,
        &wanted,
        &destination,
        MAX_PREVIEW_BYTES,
        options,
        releases,
        outcome,
    )?;
    if done == Fetched::Stored {
        outcome.previews += 1;
    }
    Ok(())
}

fn fetch_original(
    hash: &str,
    places: &Places,
    options: &SyncOptions,
    releases: &mut Releases<'_>,
    outcome: &mut SyncOutcome,
) -> Result<(), AgentError> {
    let wanted = Wanted {
        asset_prefix: format!("{hash}."),
        suffix: Some(PREVIEW_SUFFIX),
    };
    let done = fetch(
        hash,
        &wanted,
        &places.objects_dir,
        MAX_ORIGINAL_BYTES,
        options,
        releases,
        outcome,
    )?;
    if done == Fetched::Stored {
        outcome.originals += 1;
    }
    Ok(())
}

#[derive(Debug, PartialEq, Eq)]
enum Fetched {
    Stored,
    Skipped,
}

/// Tries the mirror then the source for the asset `wanted`; `destination` is a file, or for an original the
/// folder that gets `<sha256>.<ext>`.
fn fetch(
    hash: &str,
    wanted: &Wanted,
    destination: &Path,
    max_bytes: u64,
    options: &SyncOptions,
    releases: &mut Releases<'_>,
    outcome: &mut SyncOutcome,
) -> Result<Fetched, AgentError> {
    let mut mismatch = None;
    let mut failure = None;
    for (reader, release) in releases.candidates(hash)? {
        let Some(asset) = release
            .assets
            .iter()
            .find(|asset| matches_asset(asset, wanted))
        else {
            continue;
        };
        let Some(target) = target_of(asset, hash, wanted, destination) else {
            continue;
        };
        if options.dry_run {
            outcome.would_download.push(asset.name.clone());
            return Ok(Fetched::Skipped);
        }
        let expected = expected_hash(asset, hash, wanted);
        match reader.download(&asset.download_url, &target, expected.as_deref(), max_bytes) {
            Ok(()) => return Ok(Fetched::Stored),
            Err(FetchError::Store(error)) if error.id() == "wallpaper.hash_mismatch" => {
                mismatch = Some(error);
            }
            Err(error) => failure = Some(error),
        }
    }
    if let Some(error) = mismatch {
        outcome.mismatches.push(error);
        return Ok(Fetched::Skipped);
    }
    match failure {
        Some(FetchError::Http(error)) if error.kind == ErrorKind::NotFound => {}
        Some(error) => return Err(error.into()),
        None => {}
    }
    outcome.missing += 1;
    Ok(Fetched::Skipped)
}

fn matches_asset(asset: &RemoteAsset, wanted: &Wanted) -> bool {
    let name = asset.name.as_str();
    match wanted.suffix {
        None => name == wanted.asset_prefix,
        Some(excluded) => {
            name.starts_with(&wanted.asset_prefix)
                && !name.ends_with(excluded)
                && is_extension(&name[wanted.asset_prefix.len()..])
        }
    }
}

fn is_extension(text: &str) -> bool {
    !text.is_empty() && text.len() <= 8 && text.chars().all(|letter| letter.is_ascii_alphanumeric())
}

fn target_of(
    asset: &RemoteAsset,
    hash: &str,
    wanted: &Wanted,
    destination: &Path,
) -> Option<PathBuf> {
    match wanted.suffix {
        None => Some(destination.to_owned()),
        Some(_) => {
            let extension = asset.name.strip_prefix(&format!("{hash}."))?;
            Some(destination.join(format!("{hash}.{extension}")))
        }
    }
}

/// An original must be its own sha256; a preview only what GitHub computed for the asset.
fn expected_hash(asset: &RemoteAsset, hash: &str, wanted: &Wanted) -> Option<String> {
    match wanted.suffix {
        Some(_) => Some(hash.to_owned()),
        None => asset
            .digest
            .as_deref()
            .and_then(|digest| digest.strip_prefix("sha256:"))
            .map(str::to_owned),
    }
}

/// The objects releases of the mirror and of the source, each read once.
struct Releases<'a> {
    readers: Vec<&'a GithubReleases>,
    known: BTreeMap<(usize, String), Option<Release>>,
}

impl<'a> Releases<'a> {
    fn new(source: &'a GithubReleases, mirror: Option<&'a GithubReleases>) -> Self {
        Self {
            readers: mirror.into_iter().chain([source]).collect(),
            known: BTreeMap::new(),
        }
    }

    /// The objects release that would hold `hash` at the mirror, then at the source (when it exists).
    fn candidates(&mut self, hash: &str) -> Result<Vec<(&'a GithubReleases, Release)>, AgentError> {
        let tag = format!("objects-{}", hash[..1].to_ascii_lowercase());
        let mut found = Vec::new();
        for (index, reader) in self.readers.iter().enumerate() {
            let key = (index, tag.clone());
            if !self.known.contains_key(&key) {
                self.known.insert(key.clone(), reader.release(&tag)?);
            }
            if let Some(Some(release)) = self.known.get(&key) {
                found.push((*reader, release.clone()));
            }
        }
        Ok(found)
    }
}
