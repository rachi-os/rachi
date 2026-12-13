//! `maint add`: one inbox entry becomes an `[[image]]` block at the end of a store's sources file (`addentry.py`).
//!
//! A store with `licences = "open"` takes an open licence, a dated permission or a dated owner exception, a known
//! genre and at least 4K; a store with `licences = "any"` takes anything.

use std::path::PathBuf;

use rachi_agent::AgentError;
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::Value;

use crate::entries::{Entry, entry_files, filled, find_entry};
use crate::files::write_text_atomic;
use crate::licences::is_iso_date;
use crate::sources::{Image, SourcesFile};
use crate::stores::Store;

pub const GENRES: [&str; 25] = [
    "minimal",
    "abstract",
    "gradient",
    "landscape",
    "night",
    "space",
    "synthwave",
    "scifi",
    "atmosphere",
    "anime-characters",
    "anime-scenery",
    "architecture",
    "autumn",
    "cyberpunk",
    "dark-moody",
    "digital-painting",
    "fantasy",
    "geometric-3d",
    "lofi",
    "macro",
    "night-city",
    "ocean",
    "rain-fog",
    "sunset-sky",
    "winter",
];
pub const MIN_SIZE: (u64, u64) = (3840, 2160);
const UNKNOWN: &str = "unknown";
const PEXELS: &str = "Pexels-License";
const PERMISSION_HELP: &str = "This image has no known licence. A link from a wallpaper site or Pinterest is not a right to the image. \
Find the author's page; if it gives an open licence, pass --licence <SPDX id> (for example CC0-1.0, CC-BY-4.0). \
Otherwise ask the author to allow the work in the RachiOS wallpaper sets, then pass --permission-date YYYY-MM-DD \
(the answer itself is kept privately, outside this repository). See 'Adding a work by someone else' in CONTRIBUTING.md.";

/// What the maintainer says about the entry; everything but the genre can come from the inbox sidecar.
#[derive(Debug, Clone, Default)]
pub struct AddOptions {
    pub genre: String,
    pub licence: Option<String>,
    pub permission_date: Option<String>,
    pub owner_exception: Option<String>,
    pub author: Option<String>,
    pub title: Option<String>,
    pub image_id: Option<String>,
    pub base: bool,
}

/// What `add` wrote (or, with `dry_run`, would write).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct AddReport {
    pub id: String,
    pub store: String,
    pub licence: String,
    pub author: String,
    pub sha256: String,
    /// The `[[image]]` block
    pub entry: String,
    pub dry_run: bool,
}

fn invalid(message: impl Into<String>) -> AgentError {
    AgentError::invalid_input(message)
}

/// `<genre>-<NNN>` one above the highest number the genre has.
pub fn next_id<'a>(genre: &str, existing: impl IntoIterator<Item = &'a str>) -> String {
    let prefix = format!("{genre}-");
    let highest = existing
        .into_iter()
        .filter_map(|id| id.strip_prefix(&prefix))
        .filter(|digits| !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit()))
        .filter_map(|digits| digits.parse::<u64>().ok())
        .max()
        .unwrap_or(0);
    format!("{genre}-{:03}", highest + 1)
}

fn check_date(value: &str, option: &str) -> Result<(), AgentError> {
    if is_iso_date(value) {
        Ok(())
    } else {
        Err(invalid(format!(
            "{option} must look like YYYY-MM-DD and be a real day"
        )))
    }
}

fn check_genre(genre: &str, open_policy: bool) -> Result<(), AgentError> {
    if open_policy && !GENRES.contains(&genre) {
        return Err(invalid(format!(
            "unknown genre {genre}; one of: {}",
            GENRES.join(", ")
        )));
    }
    let slug = genre
        .starts_with(|first: char| first.is_ascii_lowercase() || first.is_ascii_digit())
        && genre
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-');
    if slug {
        Ok(())
    } else {
        Err(invalid(format!(
            "genre {genre}: lowercase letters, digits and - only"
        )))
    }
}

fn alias(licence: &str) -> &str {
    match licence.to_lowercase().as_str() {
        "pexels license" | "pexels-license" => PEXELS,
        _ => licence,
    }
}

/// The licence the entry gets: permission, an owner exception (unknown), what is given, or what the sidecar says.
fn decide_licence(
    entry: &Entry,
    options: &AddOptions,
    open_policy: bool,
) -> Result<String, AgentError> {
    let given = options.licence.as_deref().filter(|text| !text.is_empty());
    let permission = options.permission_date.as_deref();
    let exception = options.owner_exception.as_deref();
    if given.is_some() && permission.is_some() {
        return Err(invalid("give --licence or --permission-date, not both"));
    }
    if let Some(date) = permission {
        check_date(date, "--permission-date")?;
        return Ok("permission".into());
    }
    if let Some(date) = exception {
        check_date(date, "--owner-exception")?;
        if given.is_some_and(|text| !text.eq_ignore_ascii_case(UNKNOWN)) {
            return Err(invalid("--owner-exception is for an unknown licence only"));
        }
        return Ok(UNKNOWN.into());
    }
    let chosen = given
        .or_else(|| filled(entry, "licence"))
        .unwrap_or(UNKNOWN);
    let chosen = alias(chosen);
    if chosen.eq_ignore_ascii_case(UNKNOWN) {
        if open_policy {
            return Err(invalid(PERMISSION_HELP));
        }
        return Ok(UNKNOWN.into());
    }
    Ok(chosen.to_owned())
}

fn size_of(entry: &Entry) -> (u64, u64) {
    let number = |key: &str| entry.get(key).and_then(Value::as_u64).unwrap_or(0);
    (number("width"), number("height"))
}

fn sources_of(root: &std::path::Path, store: &Store) -> Result<(PathBuf, SourcesFile), AgentError> {
    let path = root.join(&store.sources);
    let file = if path.is_file() {
        SourcesFile::read(&path)?
    } else {
        SourcesFile::parse(&format!(
            "# Private list of the {} store; written by `wall add`.\n",
            store.name
        ))?
    };
    Ok((path, file))
}

fn image_of(
    entry: &Entry,
    options: &AddOptions,
    licence: &str,
    author: String,
    image_id: String,
) -> Image {
    let (width, height) = size_of(entry);
    let name = filled(entry, "name").unwrap_or_default();
    let source = filled(entry, "outbound_link")
        .or_else(|| filled(entry, "page_url"))
        .unwrap_or_default();
    Image {
        id: Some(image_id),
        genre: Some(options.genre.clone()),
        title: Some(
            options
                .title
                .clone()
                .filter(|text| !text.is_empty())
                .or_else(|| filled(entry, "title").map(str::to_owned))
                .unwrap_or_else(|| name.to_owned()),
        ),
        licence: Some(licence.to_owned()),
        author: Some(author),
        source: Some(source.to_owned()),
        permission_date: options.permission_date.clone(),
        exception: options.owner_exception.as_ref().map(|_| "owner".to_owned()),
        exception_date: options.owner_exception.clone(),
        base: options.base.then_some(true),
        sha256: filled(entry, "sha256").map(str::to_owned),
        width: u32::try_from(width).ok(),
        height: u32::try_from(height).ok(),
        ..Image::default()
    }
}

/// Appends the entry `name` to the sources file of `store`; with `dry_run` nothing is written.
pub fn add_entry(
    root: &std::path::Path,
    store: &Store,
    name: &str,
    options: &AddOptions,
    dry_run: bool,
) -> Result<AddReport, AgentError> {
    let entry = find_entry(root, name)
        .ok_or_else(|| invalid(format!("no inbox entry named {name} (see `maint inbox`)")))?;
    let open_policy = store.open_policy();
    check_genre(&options.genre, open_policy)?;
    let licence = decide_licence(&entry, options, open_policy)?;
    let author = options
        .author
        .clone()
        .filter(|text| !text.is_empty())
        .or_else(|| filled(&entry, "author").map(str::to_owned))
        .ok_or_else(|| invalid("the author is unknown; pass --author"))?;
    if !entry_files(root, &entry).original.is_file() {
        return Err(invalid(
            "the original is missing from local/objects; fetch it again",
        ));
    }
    let (width, height) = size_of(&entry);
    if open_policy && (width < MIN_SIZE.0 || height < MIN_SIZE.1) {
        return Err(invalid(format!(
            "{width}x{height} is below the minimum {}x{}",
            MIN_SIZE.0, MIN_SIZE.1
        )));
    }
    let (path, file) = sources_of(root, store)?;
    let sha = filled(&entry, "sha256").unwrap_or_default();
    if file
        .images()
        .iter()
        .any(|image| image.sha256.as_deref() == Some(sha))
    {
        return Err(invalid(format!(
            "this image (same sha256) is already in {}",
            store.sources
        )));
    }
    let taken = |id: &str| {
        file.images()
            .iter()
            .any(|image| image.id.as_deref() == Some(id))
    };
    if let Some(id) = &options.image_id
        && taken(id)
    {
        return Err(invalid(format!(
            "id {id} is already used; replacing an image is not supported"
        )));
    }
    let image_id = options.image_id.clone().unwrap_or_else(|| {
        next_id(
            &options.genre,
            file.images().iter().filter_map(|image| image.id.as_deref()),
        )
    });
    let image = image_of(&entry, options, &licence, author, image_id);
    let grown = file.with_appended(&image)?;
    if !dry_run {
        write_text_atomic(&path, grown.text())?;
    }
    Ok(AddReport {
        id: image.id.clone().unwrap_or_default(),
        store: store.name.clone(),
        licence,
        author: image.author.clone().unwrap_or_default(),
        sha256: sha.to_owned(),
        entry: image.to_block(),
        dry_run,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_inbox::{Scratch, Shape};

    fn options(genre: &str) -> AddOptions {
        AddOptions {
            genre: genre.into(),
            ..AddOptions::default()
        }
    }

    fn scratch_with(shape: &Shape) -> Scratch {
        let scratch = Scratch::new();
        scratch.inbox(shape);
        scratch
    }

    #[test]
    fn add_refuses_unknown_licence() {
        let scratch = scratch_with(&Shape {
            licence: "unknown",
            ..Shape::new("landscape-a", "landscape")
        });
        let before = scratch.sources_text();
        for licence in [None, Some("unknown".to_owned())] {
            let asked = AddOptions {
                licence,
                ..options("landscape")
            };
            let error = add_entry(
                scratch.root(),
                &Store::built_in(),
                "landscape-a",
                &asked,
                false,
            )
            .unwrap_err();
            assert_eq!(error.id(), "input.invalid");
            assert!(error.to_string().contains("CONTRIBUTING.md"));
        }
        assert_eq!(scratch.sources_text(), before);
    }

    #[test]
    fn add_owner_exception_records_date() {
        let scratch = scratch_with(&Shape {
            licence: "unknown",
            ..Shape::new("landscape-a", "landscape")
        });
        let asked = AddOptions {
            owner_exception: Some("2026-12-13".into()),
            ..options("landscape")
        };
        let report = add_entry(
            scratch.root(),
            &Store::built_in(),
            "landscape-a",
            &asked,
            false,
        )
        .unwrap();
        assert_eq!(report.licence, "unknown");
        let file = SourcesFile::parse(&scratch.sources_text()).unwrap();
        let image = &file.images()[0];
        assert_eq!(image.exception.as_deref(), Some("owner"));
        assert_eq!(image.exception_date.as_deref(), Some("2026-12-13"));
        assert_eq!(image.author.as_deref(), Some("Ann"));
        assert_eq!(image.source.as_deref(), Some("https://example.org/1"));
        assert!(
            crate::licences::check_licences(file.images(), true)
                .forbidden
                .is_empty()
        );
    }

    #[test]
    fn add_owner_exception_refuses_bad_date_and_known_licence() {
        let scratch = scratch_with(&Shape::new("landscape-a", "landscape"));
        for (date, licence) in [("13.12.2026", None), ("2026-12-13", Some("CC0-1.0"))] {
            let asked = AddOptions {
                owner_exception: Some(date.into()),
                licence: licence.map(str::to_owned),
                ..options("landscape")
            };
            let outcome = add_entry(
                scratch.root(),
                &Store::built_in(),
                "landscape-a",
                &asked,
                false,
            );
            assert_eq!(outcome.unwrap_err().id(), "input.invalid");
        }
    }

    #[test]
    fn add_refuses_small_image() {
        let scratch = scratch_with(&Shape {
            size: (1920, 1080),
            ..Shape::new("landscape-a", "landscape")
        });
        let error = add_entry(
            scratch.root(),
            &Store::built_in(),
            "landscape-a",
            &options("landscape"),
            false,
        )
        .unwrap_err();
        assert!(error.to_string().contains("below the minimum"));
        assert!(!scratch.sources_text().contains("[[image]]"));
    }

    #[test]
    fn add_next_id_per_genre() {
        let scratch = Scratch::new();
        for (name, genre) in [("a", "night"), ("b", "night"), ("c", "space")] {
            scratch.inbox(&Shape::new(name, genre));
        }
        let store = Store::built_in();
        let mut ids = Vec::new();
        for (name, genre) in [("a", "night"), ("b", "night"), ("c", "space")] {
            let report = add_entry(scratch.root(), &store, name, &options(genre), false).unwrap();
            ids.push(report.id);
        }
        assert_eq!(ids, ["night-001", "night-002", "space-001"]);
        assert_eq!(
            next_id("night", ["night-009", "night-x", "space-5"]),
            "night-010"
        );
    }

    #[test]
    fn add_permission_date_writes_permission() {
        let scratch = scratch_with(&Shape::new("a", "night"));
        let asked = AddOptions {
            permission_date: Some("2026-12-01".into()),
            ..options("night")
        };
        let report = add_entry(scratch.root(), &Store::built_in(), "a", &asked, false).unwrap();
        assert_eq!(report.licence, "permission");
        assert!(
            scratch
                .sources_text()
                .contains("permission_date = \"2026-12-01\"")
        );
    }

    #[test]
    fn add_dry_run_writes_nothing_and_a_duplicate_is_refused() {
        let scratch = scratch_with(&Shape::new("a", "night"));
        let store = Store::built_in();
        let before = scratch.sources_text();
        let report = add_entry(scratch.root(), &store, "a", &options("night"), true).unwrap();
        assert!(report.dry_run && report.entry.starts_with("[[image]]"));
        assert_eq!(scratch.sources_text(), before);
        add_entry(scratch.root(), &store, "a", &options("night"), false).unwrap();
        let again = add_entry(scratch.root(), &store, "a", &options("night"), false);
        assert!(again.unwrap_err().to_string().contains("already in"));
    }

    #[test]
    fn add_private_store_takes_unknown_any_genre_any_size() {
        let scratch = scratch_with(&Shape {
            size: (1000, 500),
            licence: "unknown",
            ..Shape::new("a", "Whatever")
        });
        let private = Store {
            name: "private".into(),
            repo: "fake/x".into(),
            sources: "local/sources-private.toml".into(),
            visibility: crate::stores::Visibility::Private,
            licences: crate::stores::Policy::Any,
        };
        let report =
            add_entry(scratch.root(), &private, "a", &options("cyberpunk"), false).unwrap();
        assert_eq!(
            (report.id.as_str(), report.licence.as_str()),
            ("cyberpunk-001", "unknown")
        );
        let written =
            std::fs::read_to_string(scratch.root().join("local/sources-private.toml")).unwrap();
        assert!(written.starts_with("# Private list of the private store"));
        assert!(!written.contains("exception"));
        assert!(!scratch.sources_text().contains("[[image]]"));
    }

    #[test]
    fn add_bad_genre_and_missing_entry() {
        let scratch = scratch_with(&Shape::new("a", "night"));
        let store = Store::built_in();
        let bad = add_entry(scratch.root(), &store, "a", &options("nonsense"), false);
        assert!(bad.unwrap_err().to_string().contains("unknown genre"));
        let missing = add_entry(scratch.root(), &store, "ghost", &options("night"), false);
        assert_eq!(missing.unwrap_err().id(), "input.invalid");
    }
}
