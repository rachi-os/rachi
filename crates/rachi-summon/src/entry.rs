//! A desktop entry as `rachi summon` needs it.
//!
//! The id is the desktop id: the file name without `.desktop`; a subdirectory of `applications`
//! stands for `-` in the id (`vendor-edit` is `vendor/edit.desktop`), as the launcher's apps
//! provider names it. The provider (`rachi-launcherd`) lists entries and never reads `Exec`; this
//! module is the one that does, so the two do not share a parser (a tool is not a dependency).
//!
//! Multi-window: `X-Rachi-MultiWindow=true`, or `SingleMainWindow=false` of the Desktop Entry
//! Specification 1.5. Both absent means one window (05.1: a repeated press focuses).

use std::fs;
use std::path::{Path, PathBuf};

use rachi_agent::AgentError;

use crate::exec::{self, Fields};
use crate::launch::Launch;

const MAX_FILE_BYTES: u64 = 64 * 1024;
const MAX_DEPTH: usize = 3;
const SUFFIX: &str = ".desktop";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DesktopEntry {
    /// The desktop id without `.desktop`.
    pub id: String,
    pub path: PathBuf,
    pub name: String,
    pub exec: String,
    pub icon: Option<String>,
    pub startup_wm_class: Option<String>,
    pub working_dir: Option<PathBuf>,
    pub multi_window: bool,
    terminal: bool,
}

fn refused(message: String, id: &str) -> AgentError {
    AgentError::invalid_input(message)
        .detail("argument", "id")
        .detail("value", id)
}

impl DesktopEntry {
    /// # Errors
    /// An entry that is not an application, is hidden, runs in a terminal or has no `Exec`.
    pub fn parse(id: &str, path: &Path, text: &str) -> Result<Self, AgentError> {
        let mut in_entry = false;
        let mut entry = Self {
            id: id.to_owned(),
            path: path.to_owned(),
            name: id.to_owned(),
            exec: String::new(),
            icon: None,
            startup_wm_class: None,
            working_dir: None,
            multi_window: false,
            terminal: false,
        };
        let mut is_application = true;
        let mut hidden = false;
        for line in text.lines().map(str::trim) {
            if line.starts_with('[') {
                in_entry = line == "[Desktop Entry]";
                continue;
            }
            let Some((key, value)) = line.split_once('=').filter(|_| in_entry) else {
                continue;
            };
            let value = value.trim();
            match key.trim() {
                "Type" => is_application = value == "Application",
                "Hidden" => hidden = value == "true",
                "Name" => value.clone_into(&mut entry.name),
                "Exec" => value.clone_into(&mut entry.exec),
                "Icon" if !value.is_empty() => entry.icon = Some(value.to_owned()),
                "StartupWMClass" if !value.is_empty() => {
                    entry.startup_wm_class = Some(value.to_owned());
                }
                "Path" if !value.is_empty() => entry.working_dir = Some(PathBuf::from(value)),
                "Terminal" => entry.terminal = value == "true",
                "X-Rachi-MultiWindow" => entry.multi_window = value == "true",
                "SingleMainWindow" if value == "false" => entry.multi_window = true,
                _ => {}
            }
        }
        if !is_application || hidden {
            return Err(refused(
                format!("{id} is not an application that can start"),
                id,
            ));
        }
        if entry.terminal {
            return Err(refused(
                format!("{id} runs in a terminal; summon does not know which one"),
                id,
            ));
        }
        if entry.exec.is_empty() {
            return Err(refused(format!("{id} has no Exec line"), id));
        }
        Ok(entry)
    }

    /// Finds `id` (with or without `.desktop`) in the `applications` directories, most important first.
    ///
    /// # Errors
    /// No such entry, or an entry that cannot be read or started.
    pub fn find(directories: &[PathBuf], id: &str) -> Result<Self, AgentError> {
        let id = id.strip_suffix(SUFFIX).unwrap_or(id);
        if id.is_empty() || id.contains('/') || id.starts_with('.') {
            return Err(refused(format!("{id:?} is not a desktop id"), id));
        }
        let path = directories
            .iter()
            .find_map(|directory| locate(directory, id, 0))
            .ok_or_else(|| refused(format!("no desktop entry for {id}"), id))?;
        let too_big = fs::metadata(&path).is_ok_and(|meta| meta.len() > MAX_FILE_BYTES);
        let text = fs::read_to_string(&path)
            .ok()
            .filter(|_| !too_big)
            .ok_or_else(|| refused(format!("{} cannot be read", path.display()), id))?;
        Self::parse(id, &path, &text)
    }

    /// The window of this app carries `app_id`: the desktop id or `StartupWMClass`, ignoring case.
    pub fn owns_app_id(&self, app_id: &str) -> bool {
        app_id.eq_ignore_ascii_case(&self.id)
            || self
                .startup_wm_class
                .as_deref()
                .is_some_and(|class| class.eq_ignore_ascii_case(app_id))
    }

    /// # Errors
    /// The `Exec` line cannot be turned into arguments.
    pub fn launch(&self) -> Result<Launch, AgentError> {
        let fields = Fields {
            icon: self.icon.as_deref(),
            name: &self.name,
            path: &self.path.to_string_lossy(),
        };
        Ok(Launch {
            argv: exec::argv(&self.exec, &fields)?,
            working_dir: self.working_dir.clone(),
        })
    }
}

fn locate(directory: &Path, id: &str, depth: usize) -> Option<PathBuf> {
    let file = directory.join(format!("{id}{SUFFIX}"));
    if file.is_file() {
        return Some(file);
    }
    if depth >= MAX_DEPTH {
        return None;
    }
    id.match_indices('-').find_map(|(position, _)| {
        let subdirectory = directory.join(&id[..position]);
        if subdirectory.is_dir() {
            locate(&subdirectory, &id[position + 1..], depth + 1)
        } else {
            None
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(extra: &str) -> Result<DesktopEntry, AgentError> {
        DesktopEntry::parse(
            "fox",
            Path::new("/tmp/fox.desktop"),
            &format!("[Desktop Entry]\nType=Application\nName=Fox\nExec=fox %U\n{extra}"),
        )
    }

    #[test]
    fn the_keys_are_read_from_the_main_group_only() {
        let parsed = DesktopEntry::parse(
            "fox",
            Path::new("/x/fox.desktop"),
            "[Desktop Entry]\nName=Fox\nExec=fox\nIcon=f\nStartupWMClass=Firefox\n\
             [Desktop Action new]\nName=Other\nExec=other\n",
        )
        .unwrap();
        assert_eq!(parsed.name, "Fox");
        assert_eq!(parsed.exec, "fox");
        assert_eq!(parsed.icon.as_deref(), Some("f"));
        assert!(parsed.owns_app_id("firefox"));
        assert!(parsed.owns_app_id("FOX"));
        assert!(!parsed.owns_app_id("foxy"));
    }

    #[test]
    fn multi_window_is_marked_by_two_keys_and_defaults_to_one_window() {
        assert!(!entry("").unwrap().multi_window);
        assert!(entry("X-Rachi-MultiWindow=true\n").unwrap().multi_window);
        assert!(entry("SingleMainWindow=false\n").unwrap().multi_window);
        assert!(!entry("SingleMainWindow=true\n").unwrap().multi_window);
    }

    #[test]
    fn hidden_links_terminal_apps_and_entries_without_exec_are_refused() {
        assert!(entry("Hidden=true\n").is_err());
        assert!(entry("Terminal=true\n").is_err());
        assert!(entry("Type=Link\n").is_err());
        assert!(DesktopEntry::parse("a", Path::new("a"), "[Desktop Entry]\nName=A\n").is_err());
    }

    #[test]
    fn find_follows_the_directory_order_and_the_dash_of_a_subdirectory() {
        let user = tempfile::tempdir().unwrap();
        let system = tempfile::tempdir().unwrap();
        let text = |exec: &str| format!("[Desktop Entry]\nName=N\nExec={exec}\n");
        fs::write(user.path().join("fox.desktop"), text("user-fox")).unwrap();
        fs::write(system.path().join("fox.desktop"), text("system-fox")).unwrap();
        fs::create_dir(system.path().join("vendor")).unwrap();
        fs::write(system.path().join("vendor/edit.desktop"), text("edit")).unwrap();
        let dirs = [user.path().to_owned(), system.path().to_owned()];
        assert_eq!(DesktopEntry::find(&dirs, "fox").unwrap().exec, "user-fox");
        assert_eq!(
            DesktopEntry::find(&dirs, "fox.desktop").unwrap().exec,
            "user-fox"
        );
        assert_eq!(
            DesktopEntry::find(&dirs, "vendor-edit").unwrap().exec,
            "edit"
        );
        assert!(DesktopEntry::find(&dirs, "missing").is_err());
        assert!(DesktopEntry::find(&dirs, "../fox").is_err());
    }
}
