//! zastavok.net: a wallpaper page (the largest download link) and a category listing.

use std::collections::HashSet;

use super::address::{Address, join, normalise};
use super::item::{Item, not_found};
use super::page_scan::PageScan;
use crate::error::HttpError;

const NEXT_TEXTS: [&str; 8] = [
    "»",
    "›",
    "next",
    "далее",
    "вперёд",
    "вперед",
    "следующая",
    "следующая страница",
];
const RESOLUTION_SEPARATORS: [char; 4] = ['x', 'х', '×', '*'];

/// One wallpaper page seen in a listing, with the resolution its link says, when it says one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListingPage {
    pub url: String,
    pub resolution: Option<(u32, u32)>,
}

fn digit_run(characters: &[char], from: usize) -> usize {
    characters[from..]
        .iter()
        .take_while(|character| character.is_ascii_digit())
        .count()
}

fn resolution_at(characters: &[char], start: usize) -> Option<(u32, u32)> {
    let first_run = digit_run(characters, start);
    let first_length = first_run.min(5);
    if first_length < 3 || first_run > 5 {
        return None;
    }
    let mut index = start + first_length;
    while characters
        .get(index)
        .is_some_and(|character| character.is_whitespace())
    {
        index += 1;
    }
    if !characters
        .get(index)
        .is_some_and(|character| RESOLUTION_SEPARATORS.contains(character))
    {
        return None;
    }
    index += 1;
    while characters
        .get(index)
        .is_some_and(|character| character.is_whitespace())
    {
        index += 1;
    }
    let second_length = digit_run(characters, index).min(5);
    if second_length < 3 {
        return None;
    }
    let number = |from: usize, length: usize| -> Option<u32> {
        characters[from..from + length]
            .iter()
            .collect::<String>()
            .parse()
            .ok()
    };
    Some((number(start, first_length)?, number(index, second_length)?))
}

/// The first `WIDTHxHEIGHT` (3 to 5 digits each; `x`, `х`, `×` or `*` between) in the text.
pub fn find_resolution(text: &str) -> Option<(u32, u32)> {
    let characters: Vec<char> = text.chars().collect();
    (0..characters.len()).find_map(|start| resolution_at(&characters, start))
}

fn page_number(path: &str) -> Option<String> {
    let characters: Vec<char> = path.chars().collect();
    let mut found = None;
    let mut index = 0;
    while index < characters.len() {
        if characters[index] == '/' {
            let digits = digit_run(&characters, index + 1);
            let end = index + 1 + digits;
            let terminated = end == characters.len() || matches!(characters[end], '-' | '.' | '/');
            if digits >= 3 && terminated {
                found = Some(characters[index + 1..end].iter().collect::<String>());
                index = end;
                continue;
            }
        }
        index += 1;
    }
    found
}

fn last_number(path: &str) -> Option<String> {
    path.split(|character: char| !character.is_ascii_digit())
        .rfind(|run| !run.is_empty())
        .map(str::to_owned)
}

/// `zastavok-<number>` of a wallpaper page address.
pub fn zastavok_slug(url: &str) -> String {
    let path = Address::parse(url)
        .map(|address| address.path)
        .unwrap_or_default();
    format!(
        "zastavok-{}",
        page_number(&path).unwrap_or_else(|| "0".to_owned())
    )
}

fn clean_title(raw: &str) -> String {
    let trimmed = raw.trim();
    let cut = match trimmed.find("скачать обои") {
        Some(position) => {
            let before = trimmed[..position].trim_end();
            before.strip_suffix(',').unwrap_or(before)
        }
        None => trimmed,
    };
    let without_prefix = cut
        .strip_prefix("Обои")
        .filter(|rest| rest.starts_with(char::is_whitespace))
        .unwrap_or(cut)
        .trim();
    if without_prefix.is_empty() {
        trimmed.to_owned()
    } else {
        without_prefix.to_owned()
    }
}

pub fn parse_zastavok(html: &str, page_url: &str) -> Result<Item, HttpError> {
    let scan = PageScan::parse(html);
    let mut best: Option<(u32, u32, &str)> = None;
    for anchor in &scan.anchors {
        let Some((width, height)) =
            find_resolution(&anchor.href).or_else(|| find_resolution(&anchor.text))
        else {
            continue;
        };
        if best.is_none_or(|(best_width, best_height, _)| {
            u64::from(width) * u64::from(height) > u64::from(best_width) * u64::from(best_height)
        }) {
            best = Some((width, height, &anchor.href));
        }
    }
    let fallback = scan
        .meta
        .get("og:image")
        .or_else(|| scan.links.get("image_src"))
        .filter(|found| !found.is_empty())
        .map(|found| join(page_url, found));
    let (image_url, width, height) = match (best, &fallback) {
        (Some((width, height, href)), _) => (join(page_url, href), Some(width), Some(height)),
        (None, Some(found)) => (found.clone(), None, None),
        (None, None) => {
            return Err(not_found(
                page_url,
                "zastavok.net page: no download link or og:image found",
            ));
        }
    };
    let title = clean_title(
        scan.meta
            .get("og:title")
            .filter(|found| !found.is_empty())
            .unwrap_or(&scan.title),
    );
    let path = Address::parse(page_url)
        .map(|address| address.path)
        .unwrap_or_default();
    let page_id = page_number(&path)
        .or_else(|| last_number(&path))
        .unwrap_or_else(|| "0".to_owned());
    let mut item = Item::new(
        "zastavok",
        format!("zastavok-{page_id}"),
        page_url.to_owned(),
        image_url.clone(),
    );
    item.title = title;
    item.width = width;
    item.height = height;
    item.fallback_urls = fallback
        .into_iter()
        .filter(|found| *found != image_url)
        .collect();
    Ok(item)
}

fn is_wallpaper_path(path: &str) -> bool {
    let Some(rest) = path.strip_prefix('/') else {
        return false;
    };
    let Some((section, file)) = rest.split_once('/') else {
        return false;
    };
    if section.is_empty() || file.contains('/') {
        return false;
    }
    let Some(stem) = file
        .strip_suffix(".html")
        .or_else(|| file.strip_suffix(".htm"))
    else {
        return false;
    };
    let digits = stem.chars().take_while(char::is_ascii_digit).count();
    digits >= 3 && (digits == stem.len() || stem[digits..].starts_with('-'))
}

/// `base` with a trailing `/<number>/` made `/`, and that number (1 when there is none).
fn listing_base(path: &str) -> (String, u32) {
    let without_slash = path.strip_suffix('/');
    if let Some((head, last)) = without_slash.and_then(|trimmed| trimmed.rsplit_once('/'))
        && !last.is_empty()
        && last.chars().all(|character| character.is_ascii_digit())
    {
        return (format!("{head}/"), last.parse().unwrap_or(1));
    }
    (path.to_owned(), 1)
}

fn numbered_page(path: &str, base_path: &str) -> Option<u32> {
    let number = path.strip_prefix(base_path)?.strip_suffix('/')?;
    (!number.is_empty() && number.chars().all(|character| character.is_ascii_digit()))
        .then(|| number.parse().ok())
        .flatten()
}

fn is_next_link(anchor: &super::page_scan::Anchor) -> bool {
    let relation = anchor
        .attributes
        .get("rel")
        .map(|found| found.to_lowercase());
    let class = anchor
        .attributes
        .get("class")
        .map(|found| found.to_lowercase());
    relation.as_deref() == Some("next")
        || NEXT_TEXTS.contains(&anchor.text.trim().to_lowercase().as_str())
        || class.is_some_and(|found| found.split_whitespace().any(|word| word == "next"))
}

/// The wallpaper pages of a category page in page order, and the next listing page when there is one.
pub fn parse_zastavok_listing(html: &str, page_url: &str) -> (Vec<ListingPage>, Option<String>) {
    let scan = PageScan::parse(html);
    let page = Address::parse(page_url);
    let host = page.as_ref().map(Address::host);
    let page_path = page.map(|address| address.path).unwrap_or_default();
    let current = normalise(page_url);
    let (base_path, current_number) = listing_base(&page_path);
    let mut pages = Vec::new();
    let mut seen = HashSet::new();
    let mut next_page: Option<String> = None;
    let mut numbered: Vec<(u32, String)> = Vec::new();
    for anchor in &scan.anchors {
        let url = join(page_url, &anchor.href);
        let Some(address) = Address::parse(&url) else {
            continue;
        };
        if Some(address.host()) != host {
            continue;
        }
        if is_next_link(anchor) {
            if normalise(&url) != current && next_page.is_none() {
                next_page = Some(url);
            }
            continue;
        }
        if let Some(number) =
            numbered_page(&address.path, &base_path).filter(|found| *found > current_number)
        {
            numbered.push((number, url));
            continue;
        }
        let normalised = normalise(&url);
        if is_wallpaper_path(&address.path) && normalised != current && seen.insert(normalised) {
            let resolution =
                find_resolution(&anchor.href).or_else(|| find_resolution(&anchor.text));
            pages.push(ListingPage { url, resolution });
        }
    }
    if next_page.is_none() {
        next_page = numbered
            .into_iter()
            .min_by_key(|(number, _)| *number)
            .map(|(_, url)| url);
    }
    (pages, next_page)
}
