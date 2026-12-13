//! Politeness towards hosts: a minimum interval per host with jitter, a slowdown when a source says
//! few requests remain, and a pause for a host that keeps answering 429. Pure logic over a [`Clock`].

use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

use rachi_wallpaper::Throttle as ThrottleConfig;

use crate::clock::Clock;

pub const PAUSE_AFTER_CONSECUTIVE_429: u32 = 3;
pub const PAUSE_SECONDS: f64 = 600.0;
const LOW_REMAINING: i64 = 3;
const DEFAULT_SLOWDOWN: f64 = 30.0;
const MIN_SLOWDOWN: f64 = 5.0;
const MAX_SLOWDOWN: f64 = 120.0;
const UNIX_TIME_FLOOR: f64 = 1_000_000_000.0;

/// Numbers in `[0, 1)`; the jitter of the gaps is drawn from it.
pub type UnitSource = Box<dyn FnMut() -> f64>;

/// A small xorshift generator seeded from the time: jitter needs spread, not secrecy.
pub fn clock_seeded_source() -> UnitSource {
    let seed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0x9E37_79B9_7F4A_7C15, |elapsed| elapsed.as_nanos() as u64)
        | 1;
    let mut state = seed;
    Box::new(move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 11) as f64 / (1_u64 << 53) as f64
    })
}

pub struct Throttle {
    config: ThrottleConfig,
    factor: f64,
    clock: Rc<dyn Clock>,
    unit: UnitSource,
    next_allowed: BTreeMap<String, f64>,
    strikes: BTreeMap<String, u32>,
    paused_until: BTreeMap<String, f64>,
    pub notes: Vec<String>,
}

impl Throttle {
    /// `slow` doubles every interval.
    pub fn new(config: ThrottleConfig, slow: bool, clock: Rc<dyn Clock>, unit: UnitSource) -> Self {
        Self {
            config,
            factor: if slow { 2.0 } else { 1.0 },
            clock,
            unit,
            next_allowed: BTreeMap::new(),
            strikes: BTreeMap::new(),
            paused_until: BTreeMap::new(),
            notes: Vec::new(),
        }
    }

    pub fn clock(&self) -> &Rc<dyn Clock> {
        &self.clock
    }

    pub fn max_downloads(&self) -> u32 {
        self.config.max_downloads
    }

    /// Seconds between two requests to `host`: the longest configured name that is the host or a parent
    /// domain of it, else the default.
    pub fn interval(&self, host: &str) -> f64 {
        let base = self
            .config
            .hosts
            .iter()
            .filter(|(name, _)| host == name.as_str() || host.ends_with(&format!(".{name}")))
            .max_by_key(|(name, _)| name.len())
            .map_or(self.config.default, |(_, seconds)| *seconds);
        base * self.factor
    }

    pub fn pause(&mut self, host: &str, seconds: f64, note: String) {
        self.paused_until
            .insert(host.to_owned(), self.clock.monotonic() + seconds);
        self.notes.push(note);
    }

    /// Seconds the host is still paused; a pause that ended is forgotten together with its strikes.
    pub fn paused_for(&mut self, host: &str) -> f64 {
        let Some(until) = self.paused_until.get(host).copied() else {
            return 0.0;
        };
        let remaining = until - self.clock.monotonic();
        if remaining <= 0.0 {
            self.paused_until.remove(host);
            self.strikes.insert(host.to_owned(), 0);
            return 0.0;
        }
        remaining
    }

    /// Blocks until a request to `host` is allowed, then books the next slot.
    pub fn wait(&mut self, host: &str) {
        let now = self.clock.monotonic();
        let ready = self.next_allowed.get(host).copied().unwrap_or(now);
        if ready > now {
            self.clock.sleep(ready - now);
        }
        let spread = (self.unit)().mul_add(2.0, -1.0) * self.config.jitter;
        let gap = self.interval(host) * (1.0 + spread);
        self.next_allowed
            .insert(host.to_owned(), self.clock.monotonic() + gap);
    }

    /// Pushes the next slot of `host` at least `seconds` from now.
    pub fn delay(&mut self, host: &str, seconds: f64) {
        let earliest = self.clock.monotonic() + seconds;
        let slot = self.next_allowed.entry(host.to_owned()).or_insert(0.0);
        *slot = slot.max(earliest);
    }

    /// Slows down when the source says few requests remain. `header` reads a response header by name.
    pub fn observe_headers(&mut self, host: &str, header: &dyn Fn(&str) -> Option<String>) {
        let Some(remaining) =
            header_number(header, &["X-RateLimit-Remaining", "X-Ratelimit-Remaining"])
        else {
            return;
        };
        if remaining as i64 > LOW_REMAINING {
            return;
        }
        let reset =
            header_number(header, &["X-RateLimit-Reset", "X-Ratelimit-Reset"]).map(|value| {
                if value > UNIX_TIME_FLOOR {
                    value - self.clock.unix()
                } else {
                    value
                }
            });
        let pause = reset.map_or(DEFAULT_SLOWDOWN, |seconds| {
            seconds.clamp(MIN_SLOWDOWN, MAX_SLOWDOWN)
        });
        self.delay(host, pause);
        self.notes.push(format!(
            "{host}: only {} requests left, waiting about {} s",
            remaining as i64, pause as i64
        ));
    }

    pub fn record_ok(&mut self, host: &str) {
        self.strikes.insert(host.to_owned(), 0);
    }

    /// A 429. Returns true when the host has just been paused.
    pub fn record_limited(&mut self, host: &str) -> bool {
        let strikes = self.strikes.entry(host.to_owned()).or_insert(0);
        *strikes += 1;
        let strikes = *strikes;
        if strikes < PAUSE_AFTER_CONSECUTIVE_429 {
            return false;
        }
        self.paused_until
            .insert(host.to_owned(), self.clock.monotonic() + PAUSE_SECONDS);
        self.notes.push(format!(
            "{host}: {strikes} rate-limit answers in a row, paused for {} minutes",
            (PAUSE_SECONDS / 60.0) as u64
        ));
        true
    }
}

fn header_number(header: &dyn Fn(&str) -> Option<String>, names: &[&str]) -> Option<f64> {
    let value = names.iter().find_map(|name| header(name))?;
    value.trim().parse::<f64>().ok()
}
