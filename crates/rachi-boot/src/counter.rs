//! The boot counter: how many more times an unconfirmed system is started
//! before the last good snapshot takes its place.
//!
//! The state is the name of an empty file in one directory of the boot
//! partition, `current+<left>`, so every change is one rename and a power cut
//! leaves the old name or the new one.

/// Relative to the boot partition.
pub const DIRECTORY: &str = "EFI/rachi/bootcount";
/// What a confirmed system starts from.
pub const TRIES: u32 = 3;

const PREFIX: &str = "current+";

pub fn file_name(left: u32) -> String {
    format!("{PREFIX}{left}")
}

fn left_in(name: &str) -> Option<u32> {
    let digits = name.strip_prefix(PREFIX)?;
    if !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let left = digits.parse().ok()?;
    // One value has one name: `current+03` is nobody's.
    (file_name(left) == name).then_some(left)
}

/// What the directory says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Counter {
    /// `None` when there is no counter yet.
    pub left: Option<u32>,
    /// Names to be removed: a second counter and what is no counter at all.
    pub stale: Vec<String>,
}

impl Counter {
    /// Of several counters the lowest counts. A rename that was torn while
    /// counting a start is then a counted one, and one torn while confirming
    /// is not yet a confirmed one.
    pub fn read<Name: AsRef<str>>(names: impl IntoIterator<Item = Name>) -> Self {
        let mut counter = Self::default();
        let mut other = Vec::new();
        for name in names {
            let name = name.as_ref();
            match left_in(name) {
                Some(left) => other.push(left),
                None if name.starts_with(PREFIX) => counter.stale.push(name.to_owned()),
                None => {}
            }
        }
        other.sort_unstable();
        let mut sorted = other.into_iter();
        counter.left = sorted.next();
        counter.stale.extend(sorted.map(file_name));
        counter
    }

    /// The file there is now.
    pub fn file(&self) -> Option<String> {
        self.left.map(file_name)
    }

    /// What a start makes of it.
    pub fn start(&self) -> Start {
        match self.left.unwrap_or(TRIES) {
            0 => Start::Exhausted,
            left => Start::Counted { left: left - 1 },
        }
    }

    /// The name a confirmed start leaves; `None` when it is there already.
    pub fn confirmed(&self) -> Option<String> {
        (self.left != Some(TRIES)).then(|| file_name(TRIES))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Start {
    /// The usual system starts, and this many unconfirmed starts are left
    /// after it.
    Counted { left: u32 },
    /// The usual system had its tries. Nothing is written.
    Exhausted,
}
