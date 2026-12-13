//! `pull`: the queries of `queries.toml` run through the fetcher, resumable, one failure never stops the rest
//! (`pull.py`). The progress is `local/state.json`: `queries.<key>` is `{done, at}`, `failed.<id>` is `{error, at}`.

use std::collections::BTreeSet;
use std::path::Path;

use rachi_agent::AgentError;
use rachi_wallpaper::clock::now_text;
use rachi_wallpaper::object_store::{read_state, write_state};
use rachi_wallpaper::queries::CRAWL_SOURCE;
use rachi_wallpaper::{Imaging, Query};
use serde_json::{Map, Value, json};

use super::search::{Candidate, search_candidates};
use super::size::check_size;
use super::web::Web;
use super::{FetchOptions, FetchResult, Fetcher, Status};
use crate::sources::PEXELS_KEY_VARIABLE;

/// A query looks at most this many times its limit of candidates before it gives up.
const MAX_EXAMINED_FACTOR: usize = 8;
/// The first request for candidates asks for this many times the limit; a short count asks again for twice as
/// many, up to [`MAX_EXAMINED_FACTOR`], so that a query full of known pictures does not read every page at once.
const FIRST_WINDOW_FACTOR: usize = 2;

#[derive(Debug, Clone, Default)]
pub struct PullOptions {
    /// Plan only: nothing is requested for a picture, written or remembered.
    pub dry_run: bool,
    /// Lowers the limit of every query to this.
    pub limit_cap: Option<u32>,
    /// Run again the queries an earlier run finished.
    pub again: bool,
}

/// What the queries of one genre came to; a row is a fetch result with its `id` (`<source>/<slug>`), or a failed
/// query with its key as `id`.
#[derive(Debug, Default)]
pub struct GenreSummary {
    pub new: Vec<Value>,
    pub skipped: Vec<Value>,
    pub failed: Vec<Value>,
}

#[derive(Debug, Default)]
pub struct PullSummary {
    /// In the order the genres first appeared in the queries.
    pub genres: Vec<(String, GenreSummary)>,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Flow {
    Done,
    Failed,
    CapReached,
}

/// What became of one candidate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Pulled {
    New,
    Other,
    CapReached,
}

pub(super) struct PullRun<'a> {
    root: &'a Path,
    pub(super) options: &'a PullOptions,
    state: Map<String, Value>,
    planned: BTreeSet<String>,
    summary: PullSummary,
}

impl<'a> PullRun<'a> {
    fn start(root: &'a Path, options: &'a PullOptions) -> Self {
        let mut state = read_state(root);
        if options.again {
            state.insert("queries".into(), json!({}));
        }
        Self {
            root,
            options,
            state,
            planned: BTreeSet::new(),
            summary: PullSummary::default(),
        }
    }

    fn genre(&mut self, genre: &str) -> usize {
        let known = self
            .summary
            .genres
            .iter()
            .position(|(name, _)| name == genre);
        known.unwrap_or_else(|| {
            self.summary
                .genres
                .push((genre.to_owned(), GenreSummary::default()));
            self.summary.genres.len() - 1
        })
    }

    fn finished(&self, key: &str) -> bool {
        self.state
            .get("queries")
            .and_then(|queries| queries.get(key))
            .is_some_and(|entry| entry["done"] == json!(true))
    }

    fn row(&mut self, genre: usize, status: Status, row: Value) {
        let bucket = &mut self.summary.genres[genre].1;
        match status {
            Status::New => bucket.new.push(row),
            Status::Skipped => bucket.skipped.push(row),
            Status::Failed => bucket.failed.push(row),
        }
    }

    fn section(&mut self, name: &str) -> &mut Map<String, Value> {
        let value = self
            .state
            .entry(name.to_owned())
            .or_insert_with(|| json!({}));
        if !value.is_object() {
            *value = json!({});
        }
        value.as_object_mut().expect("an object was just ensured")
    }

    fn save(&self) -> Result<(), AgentError> {
        if self.options.dry_run {
            return Ok(());
        }
        write_state(self.root, &self.state)
    }

    fn remember_result(&mut self, id: &str, result: &FetchResult) -> Result<(), AgentError> {
        let failed = self.section("failed");
        match (&result.failure, result.status) {
            (Some(error), Status::Failed) => {
                failed.insert(
                    id.to_owned(),
                    json!({"error": error.message(), "at": now_text()}),
                );
            }
            _ => {
                failed.remove(id);
            }
        }
        self.save()
    }

    /// A search that cannot run is a row of its own, except Pexels without its key: that is only a note.
    fn query_failed(&mut self, query: &Query, error: &AgentError, genre: usize) -> Flow {
        let key = query.key();
        if query.source == "pexels" && error.message().contains(PEXELS_KEY_VARIABLE) {
            self.summary
                .notes
                .push(format!("{key}: skipped, {PEXELS_KEY_VARIABLE} is not set"));
        } else {
            let row = json!({"id": key, "error": error.message(), "code": u8::from(error.code())});
            self.row(genre, Status::Failed, row);
        }
        Flow::Failed
    }

    fn finish_query(&mut self, key: &str) -> Result<(), AgentError> {
        self.section("queries")
            .insert(key.to_owned(), json!({"done": true, "at": now_text()}));
        self.save()
    }
}

fn with_id(result: &FetchResult, id: &str) -> Value {
    let mut row = result.to_json();
    row["id"] = json!(id);
    row
}

impl<Network: Web, Tool: Imaging> Fetcher<Network, Tool> {
    /// Runs `queries` in order. An unreadable state file is an empty one; a state file that cannot be written is
    /// the only error, everything else is a row or a note in the summary.
    pub fn pull(
        &mut self,
        queries: &[Query],
        options: &PullOptions,
    ) -> Result<PullSummary, AgentError> {
        let root = self.root.clone();
        let mut run = PullRun::start(&root, options);
        for query in queries {
            if matches!(self.pull_query(query, &mut run)?, Flow::CapReached) {
                break;
            }
        }
        Ok(run.summary)
    }

    fn pull_query(&mut self, query: &Query, run: &mut PullRun) -> Result<Flow, AgentError> {
        let genre = run.genre(&query.genre);
        let key = query.key();
        if run.finished(&key) && !run.options.dry_run {
            run.summary.notes.push(format!(
                "{key}: finished in an earlier run (use --again to repeat)"
            ));
            return Ok(Flow::Done);
        }
        let limit = run
            .options
            .limit_cap
            .map_or(query.limit, |cap| cap.min(query.limit)) as usize;
        let flow = match self.pull_candidates(query, limit, genre, run)? {
            Err(error) => run.query_failed(query, &error, genre),
            Ok(flow) => flow,
        };
        if matches!(flow, Flow::Done) && !run.options.dry_run {
            run.finish_query(&key)?;
        }
        Ok(flow)
    }

    /// The outer error is the state file; the inner one is the query's own (a search that failed, a bad size).
    fn pull_candidates(
        &mut self,
        query: &Query,
        limit: usize,
        genre: usize,
        run: &mut PullRun,
    ) -> Result<Result<Flow, AgentError>, AgentError> {
        let minimum = match query
            .atleast
            .as_deref()
            .map(|text| check_size(text, "atleast"))
            .transpose()
        {
            Ok(minimum) => minimum,
            Err(error) => return Ok(Err(error)),
        };
        let options = FetchOptions {
            force: false,
            min_size: minimum,
            genre: Some(query.genre.clone()).filter(|name| !name.is_empty()),
        };
        if query.source == CRAWL_SOURCE {
            return self.pull_crawl(query, limit, genre, &options, run);
        }
        let ceiling = limit * MAX_EXAMINED_FACTOR;
        let (mut found, mut examined) = (0, 0);
        let mut window = limit * FIRST_WINDOW_FACTOR;
        loop {
            let wanted = window.min(ceiling);
            let pexels_key = self.pexels_key.clone();
            let candidates =
                match search_candidates(&mut self.web, pexels_key.as_deref(), query, wanted) {
                    Ok(candidates) => candidates,
                    Err(error) => return Ok(Err(error)),
                };
            for candidate in candidates.iter().skip(examined) {
                if found >= limit {
                    break;
                }
                examined += 1;
                let flow = self.pull_candidate(candidate, &options, genre, run)?;
                found += usize::from(flow == Pulled::New);
                if flow == Pulled::CapReached {
                    return Ok(Ok(Flow::CapReached));
                }
            }
            if found >= limit || candidates.len() < wanted || wanted >= ceiling {
                return Ok(Ok(Flow::Done));
            }
            window *= 2;
        }
    }
}

impl<Network: Web, Tool: Imaging> Fetcher<Network, Tool> {
    pub(super) fn pull_candidate(
        &mut self,
        candidate: &Candidate,
        options: &FetchOptions,
        genre: usize,
        run: &mut PullRun,
    ) -> Result<Pulled, AgentError> {
        let id = format!("{}/{}", candidate.source, candidate.slug);
        let skipped = |reason: &str| json!({"id": id, "reason": reason});
        if let Some(reason) = self.settled(candidate) {
            run.row(genre, Status::Skipped, skipped(reason));
            return Ok(Pulled::Other);
        }
        if run.options.dry_run {
            if !run.planned.insert(candidate.key.clone()) {
                let row = skipped("already planned by another query");
                run.row(genre, Status::Skipped, row);
                return Ok(Pulled::Other);
            }
            run.row(genre, Status::New, skipped("would fetch"));
            return Ok(Pulled::New);
        }
        let result = self.fetch_candidate(candidate, options);
        run.row(genre, result.status, with_id(&result, &id));
        run.remember_result(&id, &result)?;
        if self.web.cap_reached() {
            run.summary
                .notes
                .push("stopped: the cap of downloads per run is reached".to_owned());
            return Ok(Pulled::CapReached);
        }
        Ok(if result.status == Status::New {
            Pulled::New
        } else {
            Pulled::Other
        })
    }
}
