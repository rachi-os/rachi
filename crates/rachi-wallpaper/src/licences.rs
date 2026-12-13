//! The licence rules of `wall verify --licences`, as data: a finding per entry that breaks them.

use schemars::JsonSchema;
use serde::Serialize;

use crate::sources::Image;

const OPEN_LICENCES: [&str; 2] = ["CC0-1.0", "PDM-1.0"];

/// One problem found in one entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Finding {
    pub id: String,
    pub problem: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct LicenceReport {
    pub checked: usize,
    pub forbidden: Vec<Finding>,
    pub owner_exceptions: usize,
}

fn text(value: &Option<String>) -> &str {
    value.as_deref().unwrap_or("")
}

/// `YYYY-MM-DD` that is a real calendar day.
pub(crate) fn is_iso_date(value: &str) -> bool {
    let parts: Vec<&str> = value.split('-').collect();
    let [year, month, day] = parts.as_slice() else {
        return false;
    };
    let digits = |part: &str, width: usize| {
        part.len() == width && part.bytes().all(|byte| byte.is_ascii_digit())
    };
    if !(digits(year, 4) && digits(month, 2) && digits(day, 2)) {
        return false;
    }
    let (year, month, day): (u32, u32, u32) = (
        year.parse().unwrap_or(0),
        month.parse().unwrap_or(0),
        day.parse().unwrap_or(0),
    );
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    year > 0 && (1..=days).contains(&day)
}

fn is_cc_by(licence: &str) -> bool {
    let bytes = licence.as_bytes();
    licence.starts_with("CC-BY-")
        && bytes.len() == 9
        && bytes[6].is_ascii_digit()
        && bytes[7] == b'.'
        && bytes[8].is_ascii_digit()
}

/// A dated owner exception of an unknown licence (the entry may still lack author or source).
pub fn is_owner_exception(image: &Image) -> bool {
    text(&image.licence) == "unknown" && text(&image.exception) == "owner"
}

fn owner_exception_problem(image: &Image, author: &str) -> Option<String> {
    if text(&image.exception) != "owner" {
        return Some("licence 'unknown' needs exception = \"owner\" with exception_date".into());
    }
    if !is_iso_date(text(&image.exception_date)) {
        return Some("owner exception needs exception_date (YYYY-MM-DD)".into());
    }
    if author.is_empty() || text(&image.source).trim().is_empty() {
        return Some("owner exception needs the author and the source".into());
    }
    None
}

/// Why the entry's licence is not allowed in an open store; `None` when it is.
pub fn licence_problem(image: &Image) -> Option<String> {
    let licence = text(&image.licence);
    let author = text(&image.author).trim();
    if OPEN_LICENCES.contains(&licence) {
        return None;
    }
    if is_cc_by(licence) {
        return author
            .is_empty()
            .then(|| format!("{licence} needs the author"));
    }
    match licence {
        "unknown" => owner_exception_problem(image, author),
        "permission" if author.is_empty() => Some("permission needs the author".into()),
        "permission" if !is_iso_date(text(&image.permission_date)) => {
            Some("permission needs permission_date (YYYY-MM-DD)".into())
        }
        "permission" => None,
        other => Some(format!(
            "licence '{other}' is not allowed (CC0-1.0, PDM-1.0, CC-BY-x.y with author, or permission with author and date)"
        )),
    }
}

/// The label of an entry in a report: its id, else its sha256.
pub fn label(image: &Image) -> String {
    match (&image.id, &image.sha256) {
        (Some(id), _) if !id.is_empty() => id.clone(),
        (_, Some(sha)) if !sha.is_empty() => sha.clone(),
        _ => "?".into(),
    }
}

/// Checks every entry that is not withdrawn. With `open_policy` false (a store with `licences = "any"`)
/// nothing is forbidden.
pub fn check_licences(images: &[Image], open_policy: bool) -> LicenceReport {
    let active: Vec<&Image> = images
        .iter()
        .filter(|image| image.withdrawn.is_none())
        .collect();
    let forbidden = active
        .iter()
        .filter(|_| open_policy)
        .filter_map(|image| {
            licence_problem(image).map(|problem| Finding {
                id: label(image),
                problem,
            })
        })
        .collect();
    let owner_exceptions = active
        .iter()
        .filter(|image| is_owner_exception(image) && licence_problem(image).is_none())
        .count();
    LicenceReport {
        checked: active.len(),
        forbidden,
        owner_exceptions,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sources::{SourcesFile, Withdrawn};

    fn unknown(extra: impl FnOnce(&mut Image)) -> Image {
        let mut image = Image {
            id: Some("a-1".into()),
            licence: Some("unknown".into()),
            author: Some("Ann".into()),
            source: Some("https://example.org/1".into()),
            sha256: Some("a".repeat(64)),
            ..Image::default()
        };
        extra(&mut image);
        image
    }

    fn with_exception(image: &mut Image) {
        image.exception = Some("owner".into());
        image.exception_date = Some("2026-12-13".into());
    }

    #[test]
    fn unknown_without_exception_is_forbidden() {
        let report = check_licences(&[unknown(|_| {})], true);
        assert_eq!(report.forbidden.len(), 1);
        assert_eq!(report.forbidden[0].id, "a-1");
    }

    #[test]
    fn exception_is_accepted_and_counted_separately() {
        let report = check_licences(&[unknown(with_exception)], true);
        assert_eq!((report.forbidden.len(), report.owner_exceptions), (0, 1));
    }

    #[test]
    fn exception_needs_a_date() {
        let image = unknown(|image| image.exception = Some("owner".into()));
        assert_eq!(check_licences(&[image], true).forbidden.len(), 1);
        let bad = unknown(|image| {
            with_exception(image);
            image.exception_date = Some("2026-02-30".into());
        });
        assert_eq!(check_licences(&[bad], true).forbidden.len(), 1);
    }

    #[test]
    fn exception_needs_author_and_source() {
        let image = unknown(|image| {
            with_exception(image);
            image.author = None;
        });
        let report = check_licences(&[image], true);
        assert_eq!(
            report.forbidden[0].problem,
            "owner exception needs the author and the source"
        );
        assert_eq!(report.owner_exceptions, 0);
    }

    #[test]
    fn any_policy_accepts_unknown() {
        assert!(
            check_licences(&[unknown(|_| {})], false)
                .forbidden
                .is_empty()
        );
    }

    #[test]
    fn open_licences_cc_by_and_permission() {
        let make = |licence: &str, author: Option<&str>, permission: Option<&str>| Image {
            licence: Some(licence.into()),
            author: author.map(Into::into),
            permission_date: permission.map(Into::into),
            ..Image::default()
        };
        assert!(licence_problem(&make("CC0-1.0", None, None)).is_none());
        assert!(licence_problem(&make("CC-BY-4.0", Some("Ann"), None)).is_none());
        assert!(licence_problem(&make("CC-BY-4.0", None, None)).is_some());
        assert!(licence_problem(&make("permission", Some("Ann"), Some("2026-01-02"))).is_none());
        assert!(licence_problem(&make("permission", Some("Ann"), None)).is_some());
        assert!(licence_problem(&make("permission", None, Some("2026-01-02"))).is_some());
        assert!(licence_problem(&make("GPL-3.0", Some("Ann"), None)).is_some());
    }

    #[test]
    fn withdrawn_entries_are_not_checked() {
        let image = unknown(|image| {
            image.withdrawn = Some(Withdrawn {
                reason: None,
                date: None,
            })
        });
        assert_eq!(check_licences(&[image], true).checked, 0);
    }

    #[test]
    fn the_real_file_passes_with_forty_owner_exceptions() {
        let text = include_str!("../tests/fixtures/sources.toml");
        let file = SourcesFile::parse(text).unwrap();
        let report = check_licences(file.images(), true);
        assert!(report.forbidden.is_empty(), "{:?}", report.forbidden);
        assert_eq!((report.checked, report.owner_exceptions), (40, 40));
    }

    #[test]
    fn dates_are_calendar_days() {
        assert!(is_iso_date("2024-02-29"));
        assert!(!is_iso_date("2026-02-29"));
        assert!(!is_iso_date("13.12.2026"));
        assert!(!is_iso_date("2026-1-3"));
    }
}
