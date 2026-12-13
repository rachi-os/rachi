//! `search`: the candidates of a source search, and what a fetcher does with one (`fetch.py`, `candidates`).

use rachi_agent::AgentError;
use rachi_wallpaper::{Imaging, Query};

use super::resolve::{json_of, resolve, resolve_wallhaven};
use super::web::Web;
use super::{FetchOptions, FetchResult, Fetcher, Known};
use crate::sources::{
    Item, PexelsKey, WallhavenSearch, item_key, normalise_url, parse_pexels_search,
    parse_wallhaven_search, pexels_search_url, zastavok_slug,
};

/// A search never reads more result pages than this.
pub const MAX_SEARCH_PAGES: u32 = 6;

#[derive(Debug)]
enum Origin {
    Wallhaven(String),
    Item(Box<Item>),
    /// A picture page of a crawl: resolved like an address the user passed.
    Page(String),
}

/// One search result: known by its key before anything is requested for it.
#[derive(Debug)]
pub struct Candidate {
    pub source: String,
    pub slug: String,
    pub key: String,
    origin: Origin,
}

impl Candidate {
    fn wallhaven(id: &str) -> Self {
        Self {
            source: "wallhaven".to_owned(),
            slug: format!("wallhaven-{id}"),
            key: format!("wallhaven:{id}"),
            origin: Origin::Wallhaven(id.to_owned()),
        }
    }

    fn pexels(item: Item) -> Self {
        Self {
            source: item.source.clone(),
            slug: item.slug.clone(),
            key: item_key(&item),
            origin: Origin::Item(Box::new(item)),
        }
    }

    /// A zastavok.net picture page found by a crawl.
    pub(super) fn page(url: &str) -> Self {
        Self {
            source: "zastavok".to_owned(),
            slug: zastavok_slug(url),
            key: format!("zastavok:{}", normalise_url(url)),
            origin: Origin::Page(url.to_owned()),
        }
    }

    /// The item to fetch: Wallhaven needs its detail request, Pexels already has it.
    pub fn resolve(&self, web: &mut impl Web) -> Result<Item, AgentError> {
        match &self.origin {
            Origin::Wallhaven(id) => resolve_wallhaven(web, id),
            Origin::Item(item) => Ok((**item).clone()),
            Origin::Page(url) => resolve(web, None, url),
        }
    }
}

/// The first `limit` candidates of a Wallhaven or Pexels search, reading result pages only as far as needed.
pub fn search_candidates(
    web: &mut impl Web,
    pexels_key: Option<&str>,
    query: &Query,
    limit: usize,
) -> Result<Vec<Candidate>, AgentError> {
    if limit == 0 {
        return Ok(Vec::new());
    }
    match query.source.as_str() {
        "wallhaven" => wallhaven_candidates(web, query, limit),
        "pexels" => pexels_candidates(web, pexels_key, query, limit),
        other => Err(AgentError::invalid_input(format!(
            "unknown search source: {other}"
        ))),
    }
}

fn wallhaven_candidates(
    web: &mut impl Web,
    query: &Query,
    limit: usize,
) -> Result<Vec<Candidate>, AgentError> {
    let search = WallhavenSearch::for_query(query);
    let mut found = Vec::new();
    let (mut page, mut last_page) = (1, 1);
    while page <= last_page.min(MAX_SEARCH_PAGES) && found.len() < limit {
        let (ids, last) = parse_wallhaven_search(&json_of(web, &search.url(page), &[])?)?;
        if ids.is_empty() {
            break;
        }
        last_page = last;
        found.extend(ids.iter().map(|id| Candidate::wallhaven(id)));
        page += 1;
    }
    found.truncate(limit);
    Ok(found)
}

fn pexels_candidates(
    web: &mut impl Web,
    pexels_key: Option<&str>,
    query: &Query,
    limit: usize,
) -> Result<Vec<Candidate>, AgentError> {
    let key = PexelsKey::from_value(pexels_key.map(str::to_owned))?;
    let mut found = Vec::new();
    for page in 1..=MAX_SEARCH_PAGES {
        if found.len() >= limit {
            break;
        }
        let url = pexels_search_url(&query.q, page);
        let items = parse_pexels_search(&json_of(web, &url, &[key.header()])?)?;
        if items.is_empty() {
            break;
        }
        found.extend(items.into_iter().map(Candidate::pexels));
    }
    found.truncate(limit);
    Ok(found)
}

impl<Network: Web, Tool: Imaging> Fetcher<Network, Tool> {
    /// Why a search result needs no request: the index or the owner's rejections already settle it.
    pub(super) fn settled(&self, candidate: &Candidate) -> Option<&'static str> {
        if matches!(
            self.lookup(&candidate.key),
            Some(Known::Entry { .. } | Known::Skipped(_))
        ) {
            return Some("already known");
        }
        self.rejected
            .has_slug(&candidate.source, &candidate.slug)
            .then_some("rejected")
    }

    /// Fetches one search result: what the index or the rejections already settle costs no request.
    pub fn fetch_candidate(
        &mut self,
        candidate: &Candidate,
        options: &FetchOptions,
    ) -> FetchResult {
        let own = FetchResult::for_candidate(&candidate.source, &candidate.slug);
        if let Some(reason) = self.settled(candidate) {
            return own.skipped(reason);
        }
        match candidate.resolve(&mut self.web) {
            Ok(item) => self.fetch_item(&item, options),
            Err(error) => own.failed(error),
        }
    }
}
