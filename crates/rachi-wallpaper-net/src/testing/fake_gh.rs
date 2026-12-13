use std::cell::RefCell;

use rachi_agent::AgentError;

use crate::gh::{GhOutput, GhRunner};

/// A `gh` that records its calls and answers success; one call can be made to fail.
#[derive(Default)]
pub struct FakeGh {
    calls: RefCell<Vec<Vec<String>>>,
    failing: Option<String>,
}

impl FakeGh {
    pub fn new() -> Self {
        Self::default()
    }

    /// Every call whose arguments contain `word` answers exit code 1 with `gh: failed` on stderr.
    pub fn failing_on(word: &str) -> Self {
        Self {
            failing: Some(word.to_owned()),
            ..Self::default()
        }
    }

    pub fn calls(&self) -> Vec<Vec<String>> {
        self.calls.borrow().clone()
    }
}

impl GhRunner for FakeGh {
    fn run(&self, arguments: &[String]) -> Result<GhOutput, AgentError> {
        self.calls.borrow_mut().push(arguments.to_vec());
        let fails = self
            .failing
            .as_ref()
            .is_some_and(|word| arguments.iter().any(|argument| argument.contains(word)));
        Ok(GhOutput {
            code: i32::from(fails),
            stdout: String::new(),
            stderr: if fails {
                "gh: failed".into()
            } else {
                String::new()
            },
        })
    }
}
