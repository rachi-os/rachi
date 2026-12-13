//! An address the user passed, resolved to an [`Item`]: the one request (or none) that tells where the image is.

use rachi_agent::AgentError;
use serde_json::Value;

use super::web::{Web, not_json};
use crate::error::{ErrorKind, HttpError};
use crate::sources::Item;
use crate::sources::{
    PexelsKey, SourceKind, classify_url, parse_direct, parse_pexels_photo, parse_pinterest,
    parse_wallhaven_wallpaper, parse_zastavok, pexels_photo_url, wallhaven_detail_url,
};

pub(super) fn json_of(
    web: &mut impl Web,
    url: &str,
    headers: &[(&str, &str)],
) -> Result<Value, HttpError> {
    serde_json::from_str(&web.get_text(url, headers)?).map_err(|_| not_json(url))
}

/// The wallpaper behind a Wallhaven id: one request to the detail address.
pub(super) fn resolve_wallhaven(web: &mut impl Web, id: &str) -> Result<Item, AgentError> {
    Ok(parse_wallhaven_wallpaper(&json_of(
        web,
        &wallhaven_detail_url(id),
        &[],
    )?)?)
}

pub fn resolve(
    web: &mut impl Web,
    pexels_key: Option<&str>,
    url: &str,
) -> Result<Item, AgentError> {
    let (kind, key) = classify_url(url)?;
    Ok(match kind {
        SourceKind::Wallhaven => resolve_wallhaven(web, &key)?,
        SourceKind::Pexels => {
            let pexels = PexelsKey::from_value(pexels_key.map(str::to_owned))?;
            let header = pexels.header();
            parse_pexels_photo(&json_of(web, &pexels_photo_url(&key), &[header])?)?
        }
        SourceKind::Zastavok => {
            if !web.robots_allowed(&key)? {
                return Err(HttpError::new(
                    ErrorKind::RobotsDisallowed,
                    &key,
                    "robots.txt of zastavok.net disallows this address",
                )
                .into());
            }
            parse_zastavok(&web.get_text(&key, &[])?, &key)?
        }
        SourceKind::Pinterest => {
            let page_url = format!("https://www.pinterest.com/pin/{key}/");
            parse_pinterest(&web.get_text(&page_url, &[])?, &page_url)?
        }
        SourceKind::Direct => parse_direct(&key),
    })
}
