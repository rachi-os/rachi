//! Running the cases and telling the outcome as JSON, one object per case.

use std::panic::{AssertUnwindSafe, catch_unwind};

use rachi_wm::contract::{CASES, Fixture};
use serde_json::{Value, json};

#[derive(Debug, PartialEq, Eq)]
pub enum Status {
    Passed,
    Skipped,
    Failed,
}

impl Status {
    fn word(&self) -> &'static str {
        match self {
            Self::Passed => "passed",
            Self::Skipped => "skipped",
            Self::Failed => "failed",
        }
    }
}

#[derive(Debug)]
pub struct Outcome {
    pub name: &'static str,
    pub status: Status,
    pub message: String,
}

impl Outcome {
    pub fn to_json(&self) -> Value {
        json!({ "name": self.name, "status": self.status.word(), "message": self.message })
    }
}

/// Runs every case but the skipped ones, in order; a case that panics fails and the next one goes on.
pub fn run(fixture: &dyn Fixture, skip: &[String]) -> Vec<Outcome> {
    CASES
        .iter()
        .map(|(name, case)| {
            if skip.iter().any(|skipped| skipped == name) {
                return outcome(name, Status::Skipped, "skipped by --skip");
            }
            match catch_unwind(AssertUnwindSafe(|| case(fixture))) {
                Ok(()) => outcome(name, Status::Passed, ""),
                Err(payload) => outcome(name, Status::Failed, &panic_message(payload.as_ref())),
            }
        })
        .collect()
}

pub fn any_failed(outcomes: &[Outcome]) -> bool {
    outcomes
        .iter()
        .any(|result| result.status == Status::Failed)
}

fn outcome(name: &'static str, status: Status, message: &str) -> Outcome {
    Outcome {
        name,
        status,
        message: message.to_owned(),
    }
}

fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    payload
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| payload.downcast_ref::<&str>().copied())
        .unwrap_or("the case panicked")
        .to_owned()
}
