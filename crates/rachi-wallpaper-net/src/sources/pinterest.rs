//! Pinterest: a pin page. The original image sits in JSON inside the HTML, the preview in `og:image`.

use super::address::Address;
use super::classify::is_pinterest_host;
use super::item::{Item, not_found};
use super::page_scan::PageScan;
use crate::error::HttpError;

const PIN_SIZE_MARKER: &str = "i.pinimg.com/";

fn unescape_json_string(value: &str) -> String {
    serde_json::from_str::<String>(&format!("\"{value}\"")).unwrap_or_else(|_| value.to_owned())
}

fn is_pinterest_address(url: &str) -> bool {
    let host = Address::parse(url)
        .map(|address| address.host())
        .unwrap_or_default();
    ["pinimg.com", "pin.it"]
        .iter()
        .any(|domain| host == *domain || host.ends_with(&format!(".{domain}")))
        || is_pinterest_host(&host)
}

fn skip_spaces(text: &str) -> &str {
    text.trim_start()
}

/// The text after `"key"`, spaces and `:` and spaces.
fn after_key<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let rest = skip_spaces(text.strip_prefix(key)?);
    Some(skip_spaces(rest.strip_prefix(':')?))
}

fn quoted(text: &str) -> Option<&str> {
    let body = text.strip_prefix('"')?;
    let end = body.find('"')?;
    Some(&body[..end]).filter(|found| !found.is_empty())
}

/// `"orig": { … "url": "<value>"`, the braces in between being none.
fn original_url(html: &str) -> Option<String> {
    html.match_indices("\"orig\"").find_map(|(index, key)| {
        let object = after_key(&html[index..], key)?.strip_prefix('{')?;
        let body = &object[..object.find(['{', '}']).unwrap_or(object.len())];
        body.match_indices("\"url\"")
            .find_map(|(at, url_key)| quoted(after_key(&body[at..], url_key)?))
            .map(unescape_json_string)
    })
}

fn pin_links(html: &str) -> Vec<String> {
    html.match_indices("\"link\"")
        .filter_map(|(index, key)| quoted(after_key(&html[index..], key)?))
        .filter(|value| value.starts_with("http:") || value.starts_with("https:"))
        .map(unescape_json_string)
        .collect()
}

/// `i.pinimg.com/736x/…` becomes `i.pinimg.com/originals/…`.
fn to_originals(url: &str) -> String {
    let mut result = String::new();
    let mut rest = url;
    while let Some(index) = rest.find(PIN_SIZE_MARKER) {
        let after = &rest[index + PIN_SIZE_MARKER.len()..];
        let digits = after.chars().take_while(char::is_ascii_digit).count();
        let tail = &after[digits..];
        let trailing = tail
            .strip_prefix('x')
            .map(|size| size.chars().take_while(char::is_ascii_digit).count());
        match trailing {
            Some(count) if digits > 0 && tail[1 + count..].starts_with('/') => {
                result.push_str(&rest[..index + PIN_SIZE_MARKER.len()]);
                result.push_str("originals/");
                rest = &tail[2 + count..];
            }
            _ => {
                result.push_str(&rest[..index + PIN_SIZE_MARKER.len()]);
                rest = after;
            }
        }
    }
    result.push_str(rest);
    result
}

fn pin_id(page_url: &str) -> Option<String> {
    let (_, after) = page_url.split_once("/pin/")?;
    let digits: String = after.chars().take_while(char::is_ascii_digit).collect();
    (!digits.is_empty()).then_some(digits)
}

fn clean_title(raw: &str) -> String {
    let trimmed = raw.trim();
    trimmed
        .strip_suffix("Pinterest")
        .map(str::trim_end)
        .and_then(|rest| rest.strip_suffix(['|', '-']))
        .map_or(trimmed, str::trim_end)
        .to_owned()
}

pub fn parse_pinterest(html: &str, page_url: &str) -> Result<Item, HttpError> {
    let scan = PageScan::parse(html);
    let id = pin_id(page_url).ok_or_else(|| not_found(page_url, "not a pin address"))?;
    let mut candidates: Vec<String> = Vec::new();
    candidates.extend(original_url(html));
    if let Some(preview) = scan.meta.get("og:image").filter(|found| !found.is_empty()) {
        candidates.push(to_originals(preview));
        candidates.push(preview.clone());
    }
    let mut ordered: Vec<String> = Vec::new();
    for candidate in candidates {
        if !ordered.contains(&candidate) {
            ordered.push(candidate);
        }
    }
    if ordered.is_empty() {
        return Err(not_found(
            page_url,
            "Pinterest page: no og:image or original URL found (the pin may be private or removed)",
        ));
    }
    let outbound = scan
        .meta
        .get("og:see_also")
        .cloned()
        .into_iter()
        .chain(pin_links(html))
        .find(|link| link.starts_with("http") && !is_pinterest_address(link));
    let raw_title = scan
        .meta
        .get("og:title")
        .filter(|found| !found.is_empty())
        .unwrap_or(&scan.title);
    let mut item = Item::new(
        "pinterest",
        format!("pin-{id}"),
        page_url.to_owned(),
        ordered[0].clone(),
    );
    item.title = clean_title(raw_title);
    item.outbound_link = outbound;
    item.fallback_urls = ordered[1..].to_vec();
    Ok(item)
}
