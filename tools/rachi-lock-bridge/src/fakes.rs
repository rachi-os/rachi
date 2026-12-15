//! Stand-ins for the clock, the disk and the checking child, shared by the tests of the guard and of
//! the conversation. Time moves only when a test says so.

use std::cell::{Cell, RefCell};
use std::io;
use std::rc::Rc;
use std::time::Duration;

use crate::clock::Clock;
use crate::guard::Checker;
use crate::store::{Loaded, Store};

pub const RIGHT: &[u8] = b"right";

#[derive(Clone, Default)]
pub struct TestClock(Rc<Cell<Duration>>);

impl TestClock {
    pub fn at(seconds: u64) -> Self {
        let clock = Self::default();
        clock.0.set(Duration::from_secs(seconds));
        clock
    }

    pub fn advance(&self, by: Duration) {
        self.0.set(self.0.get() + by);
    }

    pub fn advance_secs(&self, seconds: u64) {
        self.advance(Duration::from_secs(seconds));
    }
}

impl Clock for TestClock {
    fn now(&self) -> Duration {
        self.0.get()
    }
}

/// A disk that survives the guard: a second guard opened on a clone sees what the first wrote.
#[derive(Clone, Default)]
pub struct Disk {
    content: Rc<RefCell<Option<Vec<u8>>>>,
    unreadable: Rc<Cell<bool>>,
    read_only: Rc<Cell<bool>>,
}

impl Disk {
    pub fn holding(bytes: &[u8]) -> Self {
        let disk = Self::default();
        *disk.content.borrow_mut() = Some(bytes.to_vec());
        disk
    }

    pub fn content(&self) -> Option<Vec<u8>> {
        self.content.borrow().clone()
    }

    pub fn make_unreadable(&self) {
        self.unreadable.set(true);
    }

    pub fn make_read_only(&self) {
        self.read_only.set(true);
    }
}

impl Store for Disk {
    fn load(&mut self) -> Loaded {
        if self.unreadable.get() {
            return Loaded::Unreadable;
        }
        self.content().map_or(Loaded::Missing, Loaded::Found)
    }

    fn save(&mut self, text: &str) -> io::Result<()> {
        if self.read_only.get() {
            return Err(io::Error::from(io::ErrorKind::PermissionDenied));
        }
        *self.content.borrow_mut() = Some(text.as_bytes().to_vec());
        Ok(())
    }
}

/// A child that says yes to [`RIGHT`] only. It remembers what was on the disk at each question.
pub struct Child {
    pub startable: Rc<Cell<bool>>,
    pub dies_on_the_way: Rc<Cell<bool>>,
    pub asked: Rc<Cell<u32>>,
    pub disk_when_asked: Rc<RefCell<Vec<Option<Vec<u8>>>>>,
    disk: Disk,
}

impl Child {
    pub fn on(disk: &Disk) -> Self {
        Self {
            startable: Rc::new(Cell::new(true)),
            dies_on_the_way: Rc::default(),
            asked: Rc::default(),
            disk_when_asked: Rc::default(),
            disk: disk.clone(),
        }
    }
}

impl Checker for Child {
    fn ready(&mut self) -> bool {
        self.startable.get()
    }

    fn ask(&mut self, password: &[u8]) -> bool {
        self.asked.set(self.asked.get() + 1);
        self.disk_when_asked.borrow_mut().push(self.disk.content());
        !self.dies_on_the_way.get() && password == RIGHT
    }
}
