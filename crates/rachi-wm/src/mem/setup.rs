//! Outputs, keymap, the plain config of its own and the login session of the
//! in-memory compositor.
//!
//! The config is `key = value` lines; blank lines and `#` lines are dropped
//! on generation. It is not any compositor's format.

use std::collections::BTreeMap;

use rachi_agent::AgentError;

use super::state::{State, unknown};
use crate::compositor::Result;
use crate::model::WmEvent;
use crate::setup::{
    GeneratedConfig, Issue, IssueLevel, KeymapConfig, OutputsConfig, SessionHandle, SessionOpts,
    WmToml,
};

pub(super) const CONFIG_FILE: &str = "mem.conf";

fn content_lines(text: &str) -> impl Iterator<Item = (usize, &str)> {
    text.lines()
        .enumerate()
        .map(|(index, line)| (index + 1, line.trim()))
        .filter(|(_, line)| !line.is_empty() && !line.starts_with('#'))
}

pub(super) fn generate(source: &WmToml) -> GeneratedConfig {
    let text: String = content_lines(&source.text)
        .map(|(_, line)| format!("{line}\n"))
        .collect();
    GeneratedConfig {
        files: BTreeMap::from([(CONFIG_FILE.to_owned(), text)]),
    }
}

pub(super) fn validate(config: &GeneratedConfig) -> Vec<Issue> {
    let Some(text) = config.files.get(CONFIG_FILE) else {
        return vec![Issue {
            level: IssueLevel::Error,
            message: format!("{CONFIG_FILE} is missing"),
        }];
    };
    let mut seen = Vec::new();
    let mut issues = Vec::new();
    for (number, line) in content_lines(text) {
        match line.split_once('=') {
            Some((key, _)) if !key.trim().is_empty() => {
                let key = key.trim();
                if seen.contains(&key) {
                    issues.push(Issue {
                        level: IssueLevel::Warning,
                        message: format!("line {number}: {key} is set twice"),
                    });
                }
                seen.push(key);
            }
            _ => issues.push(Issue {
                level: IssueLevel::Error,
                message: format!("line {number}: expected key = value"),
            }),
        }
    }
    issues
}

impl State {
    pub(super) fn set_outputs(&mut self, config: &OutputsConfig) -> Result<Vec<WmEvent>> {
        for setting in &config.outputs {
            let output = self
                .outputs
                .iter()
                .find(|output| output.name == setting.name)
                .ok_or_else(|| unknown("output", &setting.name))?;
            if let Some(mode) = setting.mode
                && !output.modes.contains(&mode)
            {
                return Err(AgentError::invalid_input(format!(
                    "{} has no mode {}x{}",
                    setting.name, mode.width, mode.height
                )));
            }
            if setting.scale.is_some_and(|scale| scale <= 0.0) {
                return Err(AgentError::invalid_input("scale must be above 0"));
            }
        }
        for setting in &config.outputs {
            let output = self
                .outputs
                .iter_mut()
                .find(|output| output.name == setting.name)
                .ok_or_else(|| unknown("output", &setting.name))?;
            output.current = setting.mode.unwrap_or(output.current);
            output.scale = setting.scale.unwrap_or(output.scale);
            output.transform = setting.transform.unwrap_or(output.transform);
            output.position = setting.position.unwrap_or(output.position);
            output.enabled = setting.enabled.unwrap_or(output.enabled);
        }
        Ok(vec![WmEvent::OutputsChanged {
            outputs: self.outputs.clone(),
        }])
    }

    pub(super) fn set_keymap(&mut self, config: &KeymapConfig) -> Result<()> {
        if config.layouts.is_empty() {
            return Err(AgentError::invalid_input("a keymap needs a layout"));
        }
        self.keymap = config.layouts.clone();
        Ok(())
    }

    /// Reads the installed config again; an invalid one is refused.
    pub(super) fn reload(&mut self) -> Result<Vec<WmEvent>> {
        if let Some(config) = &self.config
            && let Some(issue) = validate(config)
                .into_iter()
                .find(|issue| issue.level == IssueLevel::Error)
        {
            return Err(AgentError::invalid_input(issue.message));
        }
        self.reloads += 1;
        Ok(vec![WmEvent::ConfigReloaded])
    }

    pub(super) fn start_session(&mut self, opts: &SessionOpts) -> SessionHandle {
        let handle = self.next_session;
        self.next_session += 1;
        self.sessions.insert(handle, opts.env.clone());
        SessionHandle(handle)
    }

    pub(super) fn stop_session(&mut self, handle: SessionHandle) -> Result<()> {
        self.sessions
            .remove(&handle.0)
            .map(|_| ())
            .ok_or_else(|| unknown("session", handle.0))
    }
}
