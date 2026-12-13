//! What every command starts from: the environment of the process, the home, the paths.

use std::collections::HashMap;
use std::path::PathBuf;

use agentctl_core::paths::Paths;
use rachi_agent::AgentError;

pub struct Context {
    pub environment: HashMap<String, String>,
    pub home: PathBuf,
    pub paths: Paths,
}

impl Context {
    pub fn new(environment: HashMap<String, String>) -> Result<Self, AgentError> {
        let home = environment
            .get("HOME")
            .map(PathBuf::from)
            .ok_or_else(|| AgentError::invalid_input("HOME is not set"))?;
        let paths = Paths::from_env(&environment, &home)?;
        Ok(Self {
            environment,
            home,
            paths,
        })
    }
}
