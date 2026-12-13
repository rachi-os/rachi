//! The error ids of the wallpaper engine.
//!
//! `input.invalid` and `auth.required` are the shared ids of `rachi-agent`; the ids below are this
//! engine's own. A binary adds [`ALL`] to its catalogue. Ids are added and never renamed.

use std::fmt;
use std::path::Path;

use rachi_agent::{AgentError, DetailField, ErrorSpec, ExitCode};

pub const NET_UNAVAILABLE: ErrorSpec = ErrorSpec {
    id: "net.unavailable",
    code: ExitCode::Failure,
    summary: "The network or the remote service could not be reached; trying again later may help",
    details: &[
        DetailField::optional("url", "The address that failed"),
        DetailField::optional("reason", "What went wrong, not localised"),
    ],
};

pub const HASH_MISMATCH: ErrorSpec = ErrorSpec {
    id: "wallpaper.hash_mismatch",
    code: ExitCode::Failure,
    summary: "A downloaded file does not match its sha256 and was thrown away",
    details: &[
        DetailField::required("path", "The file that was rejected"),
        DetailField::required("expected", "The sha256 the catalogue promised"),
        DetailField::required("actual", "The sha256 of what arrived"),
    ],
};

pub const FINDING: ErrorSpec = ErrorSpec {
    id: "wallpaper.finding",
    code: ExitCode::ProblemsFound,
    summary: "The check ran and found problems in the wallpaper repository",
    details: &[DetailField::optional(
        "count",
        "How many problems were found",
    )],
};

pub const IMAGE_UNUSABLE: ErrorSpec = ErrorSpec {
    id: "wallpaper.image_unusable",
    code: ExitCode::Failure,
    summary: "An image could not be read or processed: not a kept format, or ImageMagick is missing, timed out or refused it",
    details: &[DetailField::required(
        "reason",
        "What went wrong, not localised",
    )],
};

/// The ids this crate declares, in the order they are published.
pub const ALL: &[ErrorSpec] = &[NET_UNAVAILABLE, HASH_MISMATCH, FINDING, IMAGE_UNUSABLE];

pub fn net_unavailable(url: &str, reason: impl fmt::Display) -> AgentError {
    let reason = reason.to_string();
    AgentError::new(NET_UNAVAILABLE, format!("{url} is unreachable: {reason}"))
        .detail("url", url)
        .detail("reason", reason)
}

pub fn hash_mismatch(path: &Path, expected: &str, actual: &str) -> AgentError {
    AgentError::new(
        HASH_MISMATCH,
        format!("{} does not match its sha256", path.display()),
    )
    .detail("path", path.display().to_string())
    .detail("expected", expected)
    .detail("actual", actual)
}

pub fn image_unusable(reason: impl fmt::Display) -> AgentError {
    let reason = reason.to_string();
    AgentError::new(IMAGE_UNUSABLE, reason.clone()).detail("reason", reason)
}

/// A file operation that failed: no id of its own, so `internal.error` that names the path.
pub fn io_failure(path: &Path, cause: impl fmt::Display) -> AgentError {
    AgentError::internal(format!("{}: {cause}", path.display()))
}

#[cfg(test)]
mod tests {
    use rachi_agent::{ErrorCatalog, ids};

    use super::*;

    #[test]
    fn error_ids_match_adr_0031_table() {
        let table = [
            (ids::INPUT_INVALID, "input.invalid", ExitCode::InvalidInput),
            (ids::AUTH_REQUIRED, "auth.required", ExitCode::AuthRequired),
            (NET_UNAVAILABLE, "net.unavailable", ExitCode::Failure),
            (HASH_MISMATCH, "wallpaper.hash_mismatch", ExitCode::Failure),
            (FINDING, "wallpaper.finding", ExitCode::ProblemsFound),
            (
                IMAGE_UNUSABLE,
                "wallpaper.image_unusable",
                ExitCode::Failure,
            ),
        ];
        for (spec, id, code) in table {
            assert_eq!(spec.id, id);
            assert_eq!(spec.code, code, "{id}");
        }
        let catalog = ErrorCatalog::core().with(ALL);
        for (_, id, _) in table {
            assert!(catalog.get(id).is_some(), "{id} is not in the catalogue");
        }
    }

    #[test]
    fn constructors_fill_the_required_details() {
        let error = hash_mismatch(Path::new("a.jpg"), "aa", "bb");
        assert_eq!(error.id(), "wallpaper.hash_mismatch");
        assert!(error.missing_details().is_empty());
        assert!(image_unusable("no magick").missing_details().is_empty());
        assert_eq!(
            net_unavailable("https://x", "down").code(),
            ExitCode::Failure
        );
    }
}
