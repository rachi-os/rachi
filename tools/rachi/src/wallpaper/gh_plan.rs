//! A plan of `gh` calls, shared by the commands that create repositories: what is run, and how it reads.

use rachi_agent::AgentError;
use rachi_wallpaper_net::GhRunner;

/// One step of a plan: `gh` arguments and their short description.
pub struct Operation {
    pub arguments: Vec<String>,
    pub description: String,
}

pub fn text(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|part| (*part).to_owned()).collect()
}

pub fn execute(runner: &dyn GhRunner, operations: &[Operation]) -> Result<(), AgentError> {
    for operation in operations {
        let output = runner.run(&operation.arguments)?;
        if !output.success() {
            return Err(AgentError::internal(format!(
                "{} failed (code {}): {}",
                operation.description,
                output.code,
                output.stderr.trim()
            )));
        }
    }
    Ok(())
}
