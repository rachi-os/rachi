//! What the daemon is told to do and where it keeps that: the rules of `input.toml` and the consent.
//!
//! Consent is a file of its own, not a key of `input.toml` (19.2: «включение — явное согласие в
//! хабе»): the rules are about keyboards, consent is about whether keys may be read at all, and the
//! hub grants and withdraws it through the same polkit-guarded interface. The file exists while the
//! consent is given. Every change bumps a generation, which the loop compares to notice it.

use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};

use rachi_agent::AgentError;
use rachi_input_core::InputConfig;
use rachi_paths::SystemPaths;

/// What the loop works with at one moment.
#[derive(Clone)]
pub struct Snapshot {
    pub generation: u64,
    pub config: InputConfig,
    pub consent: bool,
}

struct State {
    snapshot: Snapshot,
    text: String,
}

/// Called after every change that the loop must notice.
pub type ChangeHook = Box<dyn Fn() + Send + Sync>;

pub struct Settings {
    paths: SystemPaths,
    state: Mutex<State>,
    hook: Mutex<Option<ChangeHook>>,
}

fn io_failure(path: &Path, cause: io::Error) -> AgentError {
    AgentError::internal(format!("{}: {cause}", path.display()))
}

fn write_atomically(path: &Path, text: &str) -> Result<(), AgentError> {
    let directory = path
        .parent()
        .ok_or_else(|| AgentError::internal(format!("{} has no directory", path.display())))?;
    fs::create_dir_all(directory).map_err(|cause| io_failure(directory, cause))?;
    let temporary = path.with_extension("tmp");
    let written = fs::File::create(&temporary)
        .and_then(|mut file| {
            file.write_all(text.as_bytes())
                .and_then(|()| file.sync_all())
        })
        .and_then(|()| fs::rename(&temporary, path));
    written.map_err(|cause| {
        let _ = fs::remove_file(&temporary);
        io_failure(path, cause)
    })
}

impl Settings {
    /// Reads both files; a missing rules file is an empty one, a missing consent file is no consent.
    /// A rules file that is not valid is an error: the daemon does not guess.
    pub fn load(paths: SystemPaths) -> Result<Self, AgentError> {
        let config_path = paths.input_config();
        let text = match fs::read_to_string(&config_path) {
            Ok(text) => text,
            Err(cause) if cause.kind() == io::ErrorKind::NotFound => String::new(),
            Err(cause) => return Err(io_failure(&config_path, cause)),
        };
        let config = InputConfig::parse(&text).map_err(|cause| {
            AgentError::invalid_input(cause.to_string())
                .detail("argument", config_path.display().to_string())
        })?;
        let consent = paths.input_consent().exists();
        Ok(Self {
            paths,
            state: Mutex::new(State {
                snapshot: Snapshot {
                    generation: 0,
                    config,
                    consent,
                },
                text,
            }),
            hook: Mutex::new(None),
        })
    }

    /// The hook runs after each change of rules or consent, so that a loop that waits for devices
    /// wakes and applies it at once. One hook: a second replaces the first.
    pub fn on_change(&self, hook: ChangeHook) {
        *self.hook.lock().unwrap_or_else(PoisonError::into_inner) = Some(hook);
    }

    fn changed(&self) {
        if let Some(hook) = &*self.hook.lock().unwrap_or_else(PoisonError::into_inner) {
            hook();
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn snapshot(&self) -> Snapshot {
        self.state().snapshot.clone()
    }

    pub fn config_text(&self) -> String {
        self.state().text.clone()
    }

    /// Validates `text` with `rachi-input-core`, writes it atomically and takes it into use. A text
    /// that is refused changes nothing.
    pub fn replace_config(&self, text: &str) -> Result<(), AgentError> {
        let config = InputConfig::parse(text).map_err(|cause| {
            AgentError::invalid_input(cause.to_string()).detail("argument", "input.toml")
        })?;
        let mut state = self.state();
        write_atomically(&self.paths.input_config(), text)?;
        state.text = text.to_owned();
        state.snapshot.config = config;
        state.snapshot.generation += 1;
        drop(state);
        self.changed();
        Ok(())
    }

    pub fn set_consent(&self, granted: bool) -> Result<(), AgentError> {
        let mut state = self.state();
        let path = self.paths.input_consent();
        if granted {
            write_atomically(&path, "granted\n")?;
        } else if let Err(cause) = fs::remove_file(&path)
            && cause.kind() != io::ErrorKind::NotFound
        {
            return Err(io_failure(&path, cause));
        }
        if state.snapshot.consent != granted {
            state.snapshot.consent = granted;
            state.snapshot.generation += 1;
            drop(state);
            self.changed();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RULES: &str = "[[keyboard]]\nmatch = { vendor = \"046d\", product = \"c52b\" }\nlayouts = [\"us\", \"ru\"]\n";

    fn settings() -> (tempfile::TempDir, Settings) {
        let root = tempfile::tempdir().unwrap();
        let loaded = Settings::load(SystemPaths::new(root.path())).unwrap();
        (root, loaded)
    }

    #[test]
    fn nothing_on_disk_means_no_rules_and_no_consent() {
        let (_root, settings) = settings();
        let snapshot = settings.snapshot();
        assert!(snapshot.config.keyboards.is_empty());
        assert!(!snapshot.consent);
    }

    #[test]
    fn a_valid_text_is_written_and_taken_into_use() {
        let (root, settings) = settings();
        settings.replace_config(RULES).unwrap();
        let on_disk = fs::read_to_string(root.path().join("etc/rachi/input.toml")).unwrap();
        assert_eq!(on_disk, RULES);
        assert_eq!(settings.snapshot().config.keyboards.len(), 1);
        assert_eq!(settings.snapshot().generation, 1);
        assert!(!root.path().join("etc/rachi/input.tmp").exists());
    }

    #[test]
    fn a_refused_text_changes_nothing() {
        let (root, settings) = settings();
        settings.replace_config(RULES).unwrap();
        let error = settings
            .replace_config("[[keyboard]]\nlayouts = []\n")
            .unwrap_err();
        assert_eq!(error.id(), "input.invalid");
        assert_eq!(settings.config_text(), RULES);
        let on_disk = fs::read_to_string(root.path().join("etc/rachi/input.toml")).unwrap();
        assert_eq!(on_disk, RULES);
    }

    #[test]
    fn a_change_calls_the_hook_and_a_repeat_does_not() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicU32, Ordering};
        let (_root, settings) = settings();
        let calls = Arc::new(AtomicU32::new(0));
        let counted = Arc::clone(&calls);
        settings.on_change(Box::new(move || {
            counted.fetch_add(1, Ordering::SeqCst);
        }));
        settings.set_consent(true).unwrap();
        settings.set_consent(true).unwrap();
        settings.replace_config(RULES).unwrap();
        assert!(settings.replace_config("nonsense = 1").is_err());
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn consent_is_a_file_that_survives_a_restart() {
        let (root, settings) = settings();
        settings.set_consent(true).unwrap();
        let again = Settings::load(SystemPaths::new(root.path())).unwrap();
        assert!(again.snapshot().consent);
        again.set_consent(false).unwrap();
        again.set_consent(false).unwrap();
        assert!(
            !Settings::load(SystemPaths::new(root.path()))
                .unwrap()
                .snapshot()
                .consent
        );
    }
}
