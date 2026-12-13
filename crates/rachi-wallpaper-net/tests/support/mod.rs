#![allow(dead_code)]

pub mod server;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use rachi_wallpaper::Throttle as ThrottleConfig;
use rachi_wallpaper_net::{Clock, Throttle};

/// A clock that only moves when somebody sleeps; every sleep is recorded.
#[derive(Default)]
pub struct FakeClock {
    pub now: Cell<f64>,
    pub unix_now: Cell<f64>,
    pub sleeps: RefCell<Vec<f64>>,
}

impl Clock for FakeClock {
    fn monotonic(&self) -> f64 {
        self.now.get()
    }

    fn unix(&self) -> f64 {
        self.unix_now.get() + self.now.get()
    }

    fn sleep(&self, seconds: f64) {
        self.sleeps.borrow_mut().push(seconds);
        self.now.set(self.now.get() + seconds);
    }
}

pub fn config(jitter: f64, hosts: &[(&str, f64)]) -> ThrottleConfig {
    ThrottleConfig {
        default: 2.0,
        jitter,
        max_downloads: 200,
        hosts: hosts
            .iter()
            .map(|(host, seconds)| ((*host).to_owned(), *seconds))
            .collect(),
    }
}

/// A repeating pattern of unit numbers, deterministic.
pub fn cycling_unit() -> Box<dyn FnMut() -> f64> {
    let mut step = 0_u32;
    Box::new(move || {
        step += 1;
        f64::from(step * 37 % 101) / 101.0
    })
}

pub fn throttle(clock: &Rc<FakeClock>, jitter: f64, hosts: &[(&str, f64)], slow: bool) -> Throttle {
    Throttle::new(config(jitter, hosts), slow, clock.clone(), cycling_unit())
}

pub fn http(
    clock: &Rc<FakeClock>,
    hosts: &[(&str, f64)],
    options: rachi_wallpaper_net::HttpOptions,
) -> rachi_wallpaper_net::Http {
    rachi_wallpaper_net::Http::new(throttle(clock, 0.0, hosts, false), options)
}

pub fn quick_options() -> rachi_wallpaper_net::HttpOptions {
    rachi_wallpaper_net::HttpOptions {
        backoff: vec![10.0, 30.0, 90.0],
        ..rachi_wallpaper_net::HttpOptions::default()
    }
}
