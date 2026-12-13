//! The image itself: download, check, keep as an object of the store.

use std::fs;
use std::path::Path;

use rachi_agent::AgentError;
use rachi_wallpaper::object_store::{list_object_hashes, object_info, objects_dir};
use rachi_wallpaper::{
    Imaging, ObjectPaths, hamming, has_object, io_failure, is_vertical, object_paths, sniff,
    write_json_atomic,
};
use serde_json::{Value, json};

use super::web::Web;
use super::{FetchOptions, Fetcher, NEAR_DUPLICATE_DISTANCE};
use crate::error::{ErrorKind, FetchError};
use crate::sources::Item;

const THUMB_WIDTH: u32 = 480;
const THUMB_QUALITY: u32 = 75;
const SCREEN_WIDTH: u32 = 1920;
const SCREEN_QUALITY: u32 = 82;

pub(super) enum Stage {
    Skip {
        reason: String,
        remember: bool,
    },
    Stored {
        sha: String,
        image_url: String,
        note: Option<&'static str>,
    },
}

fn skip(reason: impl Into<String>, remember: bool) -> Stage {
    Stage::Skip {
        reason: reason.into(),
        remember,
    }
}

fn remove_all(paths: &ObjectPaths) {
    for path in [&paths.original, &paths.thumb, &paths.screen, &paths.info] {
        let _ = fs::remove_file(path);
    }
}

impl<Network: Web, Tool: Imaging> Fetcher<Network, Tool> {
    pub(super) fn download(
        &mut self,
        item: &Item,
        options: &FetchOptions,
    ) -> Result<Stage, AgentError> {
        let parts = objects_dir(&self.root).join("_part");
        let part = parts.join(format!("{}-{}.part", item.source, item.slug));
        let outcome = self.download_to(item, options, &part);
        let _ = fs::remove_file(&part);
        outcome
    }

    /// The first address of the item that answers; a gone address moves on to the next.
    fn first_answer(&mut self, item: &Item, part: &Path) -> Result<(String, String), AgentError> {
        let mut last = None;
        for url in std::iter::once(&item.image_url).chain(&item.fallback_urls) {
            match self.web.download(url, part) {
                Ok(done) => return Ok((url.clone(), done.sha256)),
                Err(FetchError::Http(error)) if error.kind == ErrorKind::NotFound => {
                    last = Some(FetchError::Http(error));
                }
                Err(error) => return Err(error.into()),
            }
        }
        Err(last.map_or_else(
            || AgentError::internal("no image address"),
            AgentError::from,
        ))
    }

    fn download_to(
        &mut self,
        item: &Item,
        options: &FetchOptions,
        part: &Path,
    ) -> Result<Stage, AgentError> {
        let (used_url, sha) = self.first_answer(item, part)?;
        let sniffed = sniff(part)?;
        let (width, height) = self.imaging.identify(part, sniffed.coder)?;
        if let Some((least_width, least_height)) = options.min_size
            && (width < least_width || height < least_height)
        {
            return Ok(skip(
                format!("{width}x{height} is below {least_width}x{least_height}"),
                false,
            ));
        }
        if is_vertical(width, height) {
            return Ok(skip(format!("filtered: vertical {width}x{height}"), true));
        }
        if self.rejected.has_sha(&sha) {
            return Ok(skip("rejected: same bytes as a rejected image", true));
        }
        if has_object(&self.root, &sha) {
            return Ok(Stage::Stored {
                sha,
                image_url: used_url,
                note: Some("same bytes as an object already in the store"),
            });
        }
        let paths = object_paths(&self.root, &sha, sniffed.extension);
        if let Some(folder) = paths.original.parent() {
            fs::create_dir_all(folder).map_err(|error| io_failure(folder, error))?;
        }
        fs::rename(part, &paths.original).map_err(|error| io_failure(&paths.original, error))?;
        let outcome = self.process_object(&sha, sniffed.coder, (width, height), &paths, options);
        if !matches!(outcome, Ok(None)) {
            remove_all(&paths);
        }
        Ok(outcome?.unwrap_or(Stage::Stored {
            sha,
            image_url: used_url,
            note: None,
        }))
    }

    fn process_object(
        &mut self,
        sha: &str,
        coder: &str,
        (width, height): (u32, u32),
        paths: &ObjectPaths,
        options: &FetchOptions,
    ) -> Result<Option<Stage>, AgentError> {
        self.imaging.make_preview(
            &paths.original,
            coder,
            &paths.thumb,
            THUMB_WIDTH,
            THUMB_QUALITY,
        )?;
        let ahash = self.imaging.average_hash(&paths.thumb)?;
        if self.rejected.near(ahash, NEAR_DUPLICATE_DISTANCE) {
            return Ok(Some(skip(
                "rejected: near-duplicate of a rejected image",
                true,
            )));
        }
        if !options.force
            && let Some((_, other)) = self
                .known_hashes()
                .iter()
                .find(|(known, _)| hamming(ahash, *known) <= NEAR_DUPLICATE_DISTANCE)
        {
            let reason = format!(
                "near-duplicate of object {}",
                other.get(..12).unwrap_or(other)
            );
            return Ok(Some(skip(reason, true)));
        }
        self.imaging.make_preview(
            &paths.original,
            coder,
            &paths.screen,
            SCREEN_WIDTH,
            SCREEN_QUALITY,
        )?;
        let bytes = fs::metadata(&paths.original)
            .map_err(|error| io_failure(&paths.original, error))?
            .len();
        let extension = paths.original.extension().and_then(|text| text.to_str());
        write_json_atomic(
            &paths.info,
            &json!({
                "ext": extension,
                "width": width,
                "height": height,
                "bytes": bytes,
                "ahash": format!("{ahash:016x}"),
            }),
        )?;
        self.known_hashes().push((ahash, sha.to_owned()));
        Ok(None)
    }

    /// Average hash and sha of every object in the store, read once.
    fn known_hashes(&mut self) -> &mut Vec<(u64, String)> {
        let root = &self.root;
        self.hashes.get_or_insert_with(|| {
            list_object_hashes(root)
                .into_keys()
                .filter_map(|sha| {
                    let info = object_info(root, &sha)?;
                    let text = info.get("ahash").and_then(Value::as_str)?;
                    Some((u64::from_str_radix(text, 16).ok()?, sha))
                })
                .collect()
        })
    }
}
