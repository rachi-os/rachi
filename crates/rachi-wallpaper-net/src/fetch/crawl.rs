//! `crawl zastavok`: a category page followed to its picture pages, listing page by listing page, then fetched
//! like any address (`crawl.py`). `robots.txt` is asked for every listing page and every picture page before it
//! is requested; the pace of the requests is the throttle's, per host, from `wall.toml`.

use std::collections::{HashSet, VecDeque};

use rachi_agent::AgentError;
use rachi_wallpaper::queries::CRAWL_SOURCE;
use rachi_wallpaper::{Imaging, Query};

use super::pull::{Flow, PullRun, Pulled};
use super::search::Candidate;
use super::web::Web;
use super::{FetchOptions, FetchResult, Fetcher};
use crate::error::{ErrorKind, HttpError};
use crate::sources::address::Address;
use crate::sources::{ListingPage, parse_zastavok_listing};

/// A crawl never reads more listing pages than this.
pub const MAX_LISTING_PAGES: usize = 10;
const HOST: &str = "zastavok.net";

fn on_zastavok(url: &str) -> bool {
    Address::parse(url)
        .map(|address| address.host())
        .is_some_and(|host| host == HOST || host.ends_with(&format!(".{HOST}")))
}

fn disallowed(url: &str) -> AgentError {
    HttpError::new(
        ErrorKind::RobotsDisallowed,
        url,
        format!("robots.txt of {HOST} disallows this address; nothing was fetched"),
    )
    .into()
}

/// The picture pages of a category in listing order, one listing page read at a time.
pub struct ZastavokWalk {
    next_listing: Option<String>,
    visited: HashSet<String>,
    buffered: VecDeque<ListingPage>,
    minimum: Option<(u32, u32)>,
}

impl ZastavokWalk {
    /// Checks the address before anything is requested: another host is `input.invalid`, a category that
    /// `robots.txt` disallows is an error and nothing is read.
    pub fn start(
        web: &mut impl Web,
        category_url: &str,
        minimum: Option<(u32, u32)>,
    ) -> Result<Self, AgentError> {
        if !on_zastavok(category_url) {
            return Err(AgentError::invalid_input(format!(
                "crawl zastavok needs a {HOST} category or listing address: {category_url}"
            )));
        }
        if !web.robots_allowed(category_url)? {
            return Err(disallowed(category_url));
        }
        Ok(Self {
            next_listing: Some(category_url.to_owned()),
            visited: HashSet::new(),
            buffered: VecDeque::new(),
            minimum,
        })
    }

    fn wanted(&self, page: &ListingPage) -> bool {
        match (self.minimum, page.resolution) {
            (Some((width, height)), Some((found_width, found_height))) => {
                found_width >= width && found_height >= height
            }
            _ => true,
        }
    }

    /// The next picture page; `None` at the end. The first listing page failing is an error, a later one only
    /// ends the walk, a later one that `robots.txt` disallows is an error again.
    pub fn next_page(&mut self, web: &mut impl Web) -> Result<Option<ListingPage>, AgentError> {
        loop {
            if let Some(page) = self.buffered.pop_front() {
                return Ok(Some(page));
            }
            let Some(listing) = self.next_listing.take() else {
                return Ok(None);
            };
            if self.visited.len() >= MAX_LISTING_PAGES || !self.visited.insert(listing.clone()) {
                return Ok(None);
            }
            if !web.robots_allowed(&listing)? {
                return Err(disallowed(&listing));
            }
            let html = match web.get_text(&listing, &[]) {
                Ok(html) => html,
                Err(_) if self.visited.len() > 1 => return Ok(None),
                Err(error) => return Err(error.into()),
            };
            let (pages, next) = parse_zastavok_listing(&html, &listing);
            self.next_listing = next;
            let wanted: Vec<_> = pages.into_iter().filter(|page| self.wanted(page)).collect();
            self.buffered.extend(wanted);
        }
    }
}

impl<Network: Web, Tool: Imaging> Fetcher<Network, Tool> {
    /// Follows `category_url` and fetches the pages it lists until `limit` were followed; a `limit` of 0 requests nothing; a page the index or
    /// the rejections settle is a skipped row and costs nothing. A walk that breaks after some pages is a failed
    /// row of its own at the end.
    pub fn crawl_zastavok(
        &mut self,
        category_url: &str,
        limit: usize,
        options: &FetchOptions,
    ) -> Result<Vec<FetchResult>, AgentError> {
        if limit == 0 {
            return Ok(Vec::new());
        }
        let mut walk = ZastavokWalk::start(&mut self.web, category_url, options.min_size)?;
        let mut results = Vec::new();
        let mut followed = 0;
        while followed < limit && !self.web.cap_reached() {
            let page = match walk.next_page(&mut self.web) {
                Ok(Some(page)) => page,
                Ok(None) => break,
                Err(error) if results.is_empty() => return Err(error),
                Err(error) => {
                    results.push(FetchResult::for_url(category_url).failed(error));
                    break;
                }
            };
            let candidate = Candidate::page(&page.url);
            if self.settled(&candidate).is_none() {
                followed += 1;
            }
            results.push(self.fetch_candidate(&candidate, options));
        }
        Ok(results)
    }

    /// A `[[crawl]]` entry of `pull`: the same walk, each page through the runner of `pull` (state, dry run,
    /// download cap) until `limit` came out new. The outer error is the state file, the inner one the crawl's.
    pub(super) fn pull_crawl(
        &mut self,
        query: &Query,
        limit: usize,
        genre: usize,
        options: &FetchOptions,
        run: &mut PullRun,
    ) -> Result<Result<Flow, AgentError>, AgentError> {
        debug_assert_eq!(query.source, CRAWL_SOURCE);
        let mut walk = match ZastavokWalk::start(&mut self.web, &query.q, options.min_size) {
            Ok(walk) => walk,
            Err(error) => return Ok(Err(error)),
        };
        let mut found = 0;
        while found < limit {
            let page = match walk.next_page(&mut self.web) {
                Ok(Some(page)) => page,
                Ok(None) => break,
                Err(error) => return Ok(Err(error)),
            };
            match self.pull_candidate(&Candidate::page(&page.url), options, genre, run)? {
                Pulled::New => found += 1,
                Pulled::CapReached => return Ok(Ok(Flow::CapReached)),
                Pulled::Other => {}
            }
        }
        Ok(Ok(Flow::Done))
    }
}
