//! `classify_url`: which source an address the user passed belongs to, and the source's own key of it.

use super::address::Address;
use super::item::not_found;
use crate::error::HttpError;

pub const IMAGE_EXTENSIONS: [&str; 9] = [
    ".jpg", ".jpeg", ".png", ".webp", ".gif", ".avif", ".bmp", ".tif", ".tiff",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceKind {
    Wallhaven,
    Pexels,
    Zastavok,
    Pinterest,
    Direct,
}

impl SourceKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Wallhaven => "wallhaven",
            Self::Pexels => "pexels",
            Self::Zastavok => "zastavok",
            Self::Pinterest => "pinterest",
            Self::Direct => "direct",
        }
    }
}

pub(crate) fn has_image_extension(path: &str) -> bool {
    let lower = path.to_lowercase();
    IMAGE_EXTENSIONS
        .iter()
        .any(|extension| lower.ends_with(extension))
}

fn is_id(text: &str) -> bool {
    !text.is_empty()
        && text
            .chars()
            .all(|character| character.is_ascii_lowercase() || character.is_ascii_digit())
}

fn without_one_slash(text: &str) -> &str {
    text.strip_suffix('/').unwrap_or(text)
}

fn wallhaven_page_id(path: &str) -> Option<&str> {
    let rest = path
        .strip_prefix("/w/")
        .or_else(|| path.strip_prefix("/api/v1/w/"))?;
    Some(without_one_slash(rest)).filter(|id| is_id(id))
}

fn wallhaven_file_id(path: &str) -> Option<String> {
    path.match_indices("wallhaven-")
        .find_map(|(index, marker)| {
            let rest = &path[index + marker.len()..];
            let (id, extension) = rest.split_once('.')?;
            let valid_extension = !extension.is_empty()
                && extension
                    .chars()
                    .all(|character| character.is_ascii_lowercase());
            (is_id(id) && valid_extension).then(|| id.to_owned())
        })
}

fn after_locale(path: &str) -> &str {
    let bytes = path.as_bytes();
    let has_locale = bytes.len() >= 6
        && bytes[0] == b'/'
        && bytes[1].is_ascii_lowercase()
        && bytes[2].is_ascii_lowercase()
        && bytes[3] == b'-'
        && bytes[4].is_ascii_lowercase()
        && bytes[5].is_ascii_lowercase();
    if has_locale { &path[6..] } else { path }
}

fn pexels_photo_id(path: &str) -> Option<String> {
    let rest = without_one_slash(after_locale(path).strip_prefix("/photo/")?);
    if rest.contains('/') {
        return None;
    }
    let digits = rest.len()
        - rest
            .trim_end_matches(|character: char| character.is_ascii_digit())
            .len();
    if digits == 0 {
        return None;
    }
    let before = &rest[..rest.len() - digits];
    (before.is_empty() || before.ends_with('-')).then(|| rest[rest.len() - digits..].to_owned())
}

fn pinterest_pin_id(path: &str) -> Option<String> {
    let rest = without_one_slash(after_locale(path).strip_prefix("/pin/")?);
    (!rest.is_empty() && rest.chars().all(|character| character.is_ascii_digit()))
        .then(|| rest.to_owned())
}

pub(crate) fn is_pinterest_host(host: &str) -> bool {
    host.match_indices("pinterest.").any(|(index, marker)| {
        let tail = &host[index + marker.len()..];
        (index == 0 || host[..index].ends_with('.'))
            && !tail.is_empty()
            && tail
                .chars()
                .all(|character| character.is_ascii_lowercase() || character == '.')
    })
}

fn on_host(host: &str, domain: &str) -> bool {
    host == domain || host.ends_with(&format!(".{domain}"))
}

/// `(kind, key)`: the id for the sources that have one, the address itself for zastavok and direct
/// images. An address nothing can be done with is `NotFound`.
pub fn classify_url(url: &str) -> Result<(SourceKind, String), HttpError> {
    let trimmed = url.trim();
    let address = Address::parse(trimmed)
        .filter(|address| matches!(address.scheme.to_lowercase().as_str(), "http" | "https"))
        .filter(|address| !address.host().is_empty())
        .ok_or_else(|| not_found(url, "not an http(s) URL"))?;
    let host = address.host();
    let path = address.path.as_str();
    match host.as_str() {
        "wallhaven.cc" | "www.wallhaven.cc" => {
            return wallhaven_page_id(path)
                .map(|id| (SourceKind::Wallhaven, id.to_owned()))
                .ok_or_else(|| {
                    not_found(
                        url,
                        "unsupported Wallhaven URL (use a wallpaper page or w/<id>)",
                    )
                });
        }
        "w.wallhaven.cc" => {
            if let Some(id) = wallhaven_file_id(path) {
                return Ok((SourceKind::Wallhaven, id));
            }
        }
        "pexels.com" | "www.pexels.com" => {
            return pexels_photo_id(path)
                .map(|id| (SourceKind::Pexels, id))
                .ok_or_else(|| not_found(url, "unsupported Pexels URL (use a photo page)"));
        }
        "pin.it" => {
            return Err(not_found(
                url,
                "pin.it short links are not followed; pass the full pinterest.com/pin/<id> URL",
            ));
        }
        _ => {}
    }
    if on_host(&host, "zastavok.net") {
        if has_image_extension(path) {
            return Ok((SourceKind::Direct, trimmed.to_owned()));
        }
        if !path.chars().any(|character| character.is_ascii_digit()) {
            return Err(not_found(
                url,
                "unsupported zastavok.net URL (use a wallpaper page)",
            ));
        }
        return Ok((SourceKind::Zastavok, trimmed.to_owned()));
    }
    if is_pinterest_host(&host) {
        return pinterest_pin_id(path)
            .map(|id| (SourceKind::Pinterest, id))
            .ok_or_else(|| {
                not_found(
                    url,
                    "unsupported Pinterest URL (use a pin page, no boards or search)",
                )
            });
    }
    if has_image_extension(path) {
        return Ok((SourceKind::Direct, trimmed.to_owned()));
    }
    Err(not_found(url, "unsupported URL"))
}
