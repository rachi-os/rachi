//! Why the layout did what it did: every action travels with its reason, and
//! the last decisions stay in a bounded journal that the daemon can expose to
//! the devmode inspector (21).

use std::collections::VecDeque;

use super::floating::Action;

/// How many decisions the journal keeps; the oldest drop first.
pub const JOURNAL_CAPACITY: usize = 256;

/// An action and the words that explain it: the event and the rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decision {
    pub action: Action,
    pub reason: String,
}

/// One journal line: the decision, the event that caused it and its number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JournalEntry {
    pub sequence: u64,
    pub event: &'static str,
    pub decision: Decision,
}

/// A ring of the latest decisions.
#[derive(Clone, Debug, Default)]
pub struct Journal {
    entries: VecDeque<JournalEntry>,
    next_sequence: u64,
}

impl Journal {
    pub(super) fn record(&mut self, event: &'static str, decision: Decision) {
        if self.entries.len() == JOURNAL_CAPACITY {
            self.entries.pop_front();
        }
        self.entries.push_back(JournalEntry {
            sequence: self.next_sequence,
            event,
            decision,
        });
        self.next_sequence += 1;
    }

    /// The kept entries, oldest first.
    pub fn entries(&self) -> impl Iterator<Item = &JournalEntry> {
        self.entries.iter()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}
