//! Summoning on the compositor in memory, with a launcher that opens a window instead of a process.

use std::cell::RefCell;
use std::path::Path;

use rachi_agent::AgentError;
use rachi_summon::launch::Launch;
use rachi_summon::{Action, DesktopEntry, Launcher, Started, perform, plan};
use rachi_wm::{Compositor, MemCompositor};

/// Every start is a process (`1000`, `1001`, ...) that maps one window of the entry's app id.
struct WindowOpeningLauncher<'a> {
    compositor: &'a MemCompositor,
    app_id: &'a str,
    started: RefCell<Vec<Vec<String>>>,
}

impl Launcher for WindowOpeningLauncher<'_> {
    fn start(&self, launch: &Launch) -> Result<u32, AgentError> {
        let mut started = self.started.borrow_mut();
        started.push(launch.argv.clone());
        self.compositor.spawn_window(self.app_id, "new");
        Ok(1000 + u32::try_from(started.len()).unwrap() - 1)
    }
}

fn entry(extra: &str) -> DesktopEntry {
    DesktopEntry::parse(
        "org.example.Files",
        Path::new("/x/org.example.Files.desktop"),
        &format!("[Desktop Entry]\nName=Files\nExec=files --view %U\n{extra}"),
    )
    .unwrap()
}

fn summon(
    entry: &DesktopEntry,
    compositor: &MemCompositor,
    launcher: &WindowOpeningLauncher,
    new_window: bool,
) -> Started {
    let windows = compositor.windows().unwrap();
    let action = plan(entry, &windows, new_window).unwrap();
    perform(&action, compositor, launcher).unwrap()
}

#[test]
fn summon_twice_gives_one_process_and_focused_window() {
    let compositor = MemCompositor::new();
    let launcher = WindowOpeningLauncher {
        compositor: &compositor,
        app_id: "org.example.Files",
        started: RefCell::default(),
    };
    let files = entry("");
    assert_eq!(
        summon(&files, &compositor, &launcher, false),
        Started::Process(1000)
    );
    compositor.spawn_window("org.other.Terminal", "focus stolen");
    let windows = compositor.windows().unwrap();
    let files_window = windows
        .iter()
        .find(|window| window.app_id.as_deref() == Some("org.example.Files"))
        .unwrap()
        .id;
    assert!(
        windows
            .iter()
            .any(|window| window.state.focused && window.id != files_window)
    );

    assert_eq!(
        summon(&files, &compositor, &launcher, false),
        Started::Focused(files_window)
    );
    assert_eq!(launcher.started.borrow().len(), 1, "one process");
    assert_eq!(launcher.started.borrow()[0], ["files", "--view"]);
    let after = compositor.windows().unwrap();
    assert_eq!(after.len(), 2);
    let focused: Vec<_> = after.iter().filter(|window| window.state.focused).collect();
    assert_eq!(focused.len(), 1);
    assert_eq!(focused[0].id, files_window);
}

#[test]
fn summon_multiwindow_app_starts_second() {
    let compositor = MemCompositor::new();
    let launcher = WindowOpeningLauncher {
        compositor: &compositor,
        app_id: "org.example.Files",
        started: RefCell::default(),
    };
    let files = entry("X-Rachi-MultiWindow=true\n");
    summon(&files, &compositor, &launcher, false);
    assert_eq!(
        summon(&files, &compositor, &launcher, false),
        Started::Process(1001)
    );
    assert_eq!(launcher.started.borrow().len(), 2);
    assert_eq!(compositor.windows().unwrap().len(), 2);
}

#[test]
fn new_window_starts_a_second_copy_of_a_single_window_app() {
    let compositor = MemCompositor::new();
    compositor.spawn_window("org.example.files", "case differs");
    let files = entry("");
    let windows = compositor.windows().unwrap();
    assert!(matches!(
        plan(&files, &windows, false).unwrap(),
        Action::Focus(_)
    ));
    assert!(matches!(
        plan(&files, &windows, true).unwrap(),
        Action::Start(_)
    ));
}

#[test]
fn the_window_class_of_the_entry_matches_too_and_other_apps_do_not() {
    let compositor = MemCompositor::new();
    compositor.spawn_window("Other", "x");
    let files = entry("StartupWMClass=FilesClass\n");
    let windows = compositor.windows().unwrap();
    assert!(matches!(
        plan(&files, &windows, false).unwrap(),
        Action::Start(_)
    ));
    compositor.spawn_window("filesclass", "y");
    let windows = compositor.windows().unwrap();
    assert!(matches!(
        plan(&files, &windows, false).unwrap(),
        Action::Focus(_)
    ));
}
