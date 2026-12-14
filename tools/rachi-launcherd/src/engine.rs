//! One search at a time over the providers, each on its own worker with a deadline.
//!
//! [`Engine::start`] returns at once. Every provider that serves the mode of the query runs on a worker
//! thread; a second thread waits for it for at most the deadline and then sends one event for that
//! provider: its ranked rows, `Unavailable` when the deadline passed (the late answer is thrown away) or
//! the error it gave. When the last provider is settled, `Done` follows.
//!
//! A newer `start` replaces the older query. Events are sent under the lock that holds the number of the
//! current query, so after `start` has returned no event of an older query is sent, ever.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use rachi_launcher_core::{
    FrecencyError, FrecencyStore, Item, MAX_RESULTS, Provider, ProviderError, Query, rank_items,
};

pub type SharedProvider = Arc<dyn Provider + Send + Sync>;
/// Milliseconds since the Unix epoch.
pub type Clock = Arc<dyn Fn() -> u64 + Send + Sync>;
/// Where the events of a query go.
pub type Sink = Arc<dyn Fn(QueryEvent) + Send + Sync>;

/// How long one provider may take before it is reported `Unavailable`.
pub const DEFAULT_DEADLINE: Duration = Duration::from_millis(1500);

#[derive(Clone, Debug, PartialEq)]
pub enum QueryEvent {
    /// The ranked rows of one provider, at most [`MAX_RESULTS`].
    Results {
        query_id: String,
        provider: String,
        items: Vec<Item>,
    },
    /// The provider could not answer in time or at all.
    Unavailable {
        query_id: String,
        provider: String,
        reason: String,
    },
    /// The provider tried and failed.
    Failed {
        query_id: String,
        provider: String,
        reason: String,
    },
    /// Every provider of the query is settled.
    Done { query_id: String },
}

fn locked<Held>(mutex: &Mutex<Held>) -> MutexGuard<'_, Held> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub struct Engine {
    providers: Vec<SharedProvider>,
    frecency: Arc<Mutex<FrecencyStore>>,
    clock: Clock,
    deadline: Duration,
    current: Arc<Mutex<u64>>,
}

/// One query in flight.
struct Run {
    generation: u64,
    current: Arc<Mutex<u64>>,
    query_id: String,
    query: Query,
    sink: Sink,
    frecency: Arc<Mutex<FrecencyStore>>,
    clock: Clock,
    unsettled: AtomicUsize,
}

impl Run {
    fn emit(&self, event: QueryEvent) {
        let current = locked(&self.current);
        if *current == self.generation {
            (self.sink)(event);
        }
    }

    fn is_current(&self) -> bool {
        *locked(&self.current) == self.generation
    }

    fn settle(&self, event: QueryEvent) {
        self.emit(event);
        if self.unsettled.fetch_sub(1, Ordering::AcqRel) == 1 {
            self.emit(QueryEvent::Done {
                query_id: self.query_id.clone(),
            });
        }
    }

    fn event_of(
        &self,
        provider: &str,
        answer: Result<Result<Vec<Item>, ProviderError>, RecvTimeoutError>,
        deadline: Duration,
    ) -> QueryEvent {
        let query_id = self.query_id.clone();
        let provider = provider.to_owned();
        match answer {
            Ok(Ok(items)) => QueryEvent::Results {
                query_id,
                provider,
                items: self.rank(items),
            },
            Ok(Err(ProviderError::Unavailable(reason))) => QueryEvent::Unavailable {
                query_id,
                provider,
                reason,
            },
            Ok(Err(ProviderError::Failed(reason))) => QueryEvent::Failed {
                query_id,
                provider,
                reason,
            },
            Err(RecvTimeoutError::Timeout) => QueryEvent::Unavailable {
                query_id,
                provider,
                reason: format!("no answer within {} ms", deadline.as_millis()),
            },
            Err(RecvTimeoutError::Disconnected) => QueryEvent::Failed {
                query_id,
                provider,
                reason: "the worker ended without an answer".to_owned(),
            },
        }
    }

    fn rank(&self, items: Vec<Item>) -> Vec<Item> {
        let frecency = locked(&self.frecency);
        let mut ranked = rank_items(&self.query, items, &frecency, (self.clock)());
        ranked.truncate(MAX_RESULTS);
        ranked
    }
}

impl Engine {
    pub fn new(
        providers: Vec<SharedProvider>,
        frecency: FrecencyStore,
        clock: Clock,
        deadline: Duration,
    ) -> Self {
        Self {
            providers,
            frecency: Arc::new(Mutex::new(frecency)),
            clock,
            deadline,
            current: Arc::new(Mutex::new(0)),
        }
    }

    /// The names of the providers, in order.
    pub fn provider_names(&self) -> Vec<String> {
        self.providers
            .iter()
            .map(|provider| provider.name().to_owned())
            .collect()
    }

    /// Starts the search for `raw` and makes it the current one: the events of the one before are
    /// dropped from now on.
    pub fn start(&self, query_id: &str, raw: &str, sink: Sink) {
        let query = Query::parse(raw);
        let chosen: Vec<&SharedProvider> = self
            .providers
            .iter()
            .filter(|provider| provider.modes().contains(&query.mode))
            .collect();
        let generation = {
            let mut current = locked(&self.current);
            *current += 1;
            *current
        };
        let run = Arc::new(Run {
            generation,
            current: Arc::clone(&self.current),
            query_id: query_id.to_owned(),
            query: query.clone(),
            sink,
            frecency: Arc::clone(&self.frecency),
            clock: Arc::clone(&self.clock),
            unsettled: AtomicUsize::new(chosen.len()),
        });
        if chosen.is_empty() {
            run.emit(QueryEvent::Done {
                query_id: query_id.to_owned(),
            });
        }
        for provider in chosen {
            self.spawn(&run, provider, &query);
        }
    }

    fn spawn(&self, run: &Arc<Run>, provider: &SharedProvider, query: &Query) {
        let (sender, receiver) = mpsc::channel();
        let (worker_provider, worker_query) = (Arc::clone(provider), query.clone());
        // A worker that cannot start drops the sender: the waiter reports it as failed.
        let _ = thread::Builder::new()
            .name(format!("launcher-{}", provider.name()))
            .spawn(move || {
                let answer =
                    catch_unwind(AssertUnwindSafe(|| worker_provider.query(&worker_query)))
                        .unwrap_or_else(|_| {
                            Err(ProviderError::Failed("the provider panicked".to_owned()))
                        });
                let _ = sender.send(answer);
            });
        let (run, name, deadline) = (Arc::clone(run), provider.name().to_owned(), self.deadline);
        let waiter = thread::Builder::new()
            .name(format!("launcher-wait-{name}"))
            .spawn(move || {
                let answer = receiver.recv_timeout(deadline);
                if run.is_current() {
                    let event = run.event_of(&name, answer, deadline);
                    run.settle(event);
                }
            });
        // A waiter that cannot start leaves the query without `Done`; the next query replaces it.
        drop(waiter);
    }

    /// Counts the choice of `action_id` and writes the frecency file.
    pub fn record_use(&self, action_id: &str) -> Result<(), FrecencyError> {
        locked(&self.frecency).record_use(action_id, (self.clock)())
    }
}
