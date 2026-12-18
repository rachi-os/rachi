//! The state machine of the in-memory compositor, through the trait.

use rachi_agent::{AgentError, ExitCode};
use rachi_caps::wm;
use rachi_wm::*;

fn assert_code_6(error: &AgentError) {
    assert_eq!(error.id(), "module.unsupported");
    assert_eq!(error.code(), ExitCode::Unsupported);
}

fn assert_invalid(error: &AgentError) {
    assert_eq!(error.id(), "input.invalid");
}

const MAIN: WorkspaceId = WorkspaceId(1);
const SECOND: WorkspaceId = WorkspaceId(2);

fn next_event(stream: &mut EventStream) -> WmEvent {
    stream.next().expect("an event").expect("not an error")
}

#[test]
fn caps_are_the_chosen_ones() {
    let mem = MemCompositor::new();
    let caps = mem.caps();
    for cap in [
        wm::LAYOUT_TILING,
        wm::LAYOUT_FLOATING,
        wm::LAYOUT_DWINDLE,
        wm::WINDOW_ACTIONS,
    ] {
        assert!(caps.has(cap), "{cap}");
    }
    for cap in [
        wm::LAYOUT_SCROLLING,
        wm::ALWAYS_ON_TOP,
        wm::PIP,
        wm::SCRATCHPAD,
    ] {
        assert!(!caps.has(cap), "{cap}");
    }
    assert_eq!(mem.module(), "wm.mem");
    assert_eq!(mem.ensure_contract(), Ok(()));
}

#[test]
fn a_new_compositor_has_workspaces_an_output_and_no_windows() {
    let mem = MemCompositor::new();
    let workspaces = mem.workspaces().unwrap();
    assert_eq!(workspaces.len(), 2);
    assert!(workspaces[0].active && !workspaces[1].active);
    assert_eq!((workspaces[0].index, workspaces[1].index), (1, 2));
    assert_eq!(mem.windows().unwrap(), vec![]);
    assert_eq!(mem.outputs().unwrap().len(), 1);
}

#[test]
fn spawned_window_is_listed_focused_and_announced() {
    let mem = MemCompositor::new();
    let mut events = mem.events().unwrap();
    let id = mem.spawn_window("org.test.app", "title");
    let windows = mem.windows().unwrap();
    assert_eq!(windows.len(), 1);
    assert_eq!(windows[0].id, id);
    assert_eq!(windows[0].workspace, Some(MAIN));
    assert!(windows[0].state.focused);
    assert_eq!(mem.workspaces().unwrap()[0].windows, vec![id]);
    assert!(matches!(next_event(&mut events), WmEvent::WindowOpened { window } if window.id == id));
    assert_eq!(
        next_event(&mut events),
        WmEvent::WindowFocused { id: Some(id) }
    );
}

#[test]
fn every_subscriber_gets_every_event_and_a_dropped_one_is_forgotten() {
    let mem = MemCompositor::new();
    let mut first = mem.events().unwrap();
    let dropped = mem.events().unwrap();
    let mut second = mem.events().unwrap();
    drop(dropped);
    let id = mem.spawn_window("app", "t");
    for stream in [&mut first, &mut second] {
        assert!(matches!(next_event(stream), WmEvent::WindowOpened { .. }));
        assert_eq!(next_event(stream), WmEvent::WindowFocused { id: Some(id) });
    }
}

#[test]
fn closing_sends_closed_and_hands_focus_on() {
    let mem = MemCompositor::new();
    let first = mem.spawn_window("one", "t");
    let second = mem.spawn_window("two", "t");
    let mut events = mem.events().unwrap();
    mem.close_window(second);
    assert_eq!(
        next_event(&mut events),
        WmEvent::WindowClosed { id: second }
    );
    assert_eq!(
        next_event(&mut events),
        WmEvent::WindowFocused { id: Some(first) }
    );
    let windows = mem.windows().unwrap();
    assert_eq!(windows.len(), 1);
    assert!(windows[0].state.focused);
}

#[test]
fn closing_the_last_window_leaves_no_focus() {
    let mem = MemCompositor::new();
    let id = mem.spawn_window("one", "t");
    let mut events = mem.events().unwrap();
    mem.close_window(id);
    assert_eq!(next_event(&mut events), WmEvent::WindowClosed { id });
    assert_eq!(next_event(&mut events), WmEvent::WindowFocused { id: None });
}

#[test]
fn focus_window_follows_it_to_its_workspace() {
    let mem = MemCompositor::new();
    let other = mem.spawn_window_on(SECOND, "other", "t");
    mem.spawn_window("here", "t");
    let mut events = mem.events().unwrap();
    mem.focus(FocusTarget::Window(other)).unwrap();
    let windows = mem.windows().unwrap();
    assert!(
        windows
            .iter()
            .all(|window| window.state.focused == (window.id == other))
    );
    assert!(mem.workspaces().unwrap()[1].active);
    assert!(
        matches!(next_event(&mut events), WmEvent::WorkspaceChanged { workspace } if workspace.id == SECOND)
    );
    assert_eq!(
        next_event(&mut events),
        WmEvent::WindowFocused { id: Some(other) }
    );
}

#[test]
fn focus_workspace_activates_it_and_focuses_its_window() {
    let mem = MemCompositor::new();
    let other = mem.spawn_window_on(SECOND, "other", "t");
    mem.focus(FocusTarget::Workspace(SECOND)).unwrap();
    assert!(mem.workspaces().unwrap()[1].active);
    assert!(
        mem.windows()
            .unwrap()
            .iter()
            .any(|window| window.id == other && window.state.focused)
    );
}

#[test]
fn focus_on_something_unknown_is_invalid_input() {
    let mem = MemCompositor::new();
    assert_invalid(&mem.focus(FocusTarget::Window(WindowId(99))).unwrap_err());
    assert_invalid(
        &mem.focus(FocusTarget::Workspace(WorkspaceId(99)))
            .unwrap_err(),
    );
    assert_invalid(
        &mem.focus(FocusTarget::Output("nowhere".into()))
            .unwrap_err(),
    );
    assert_eq!(mem.focus(FocusTarget::Output("MEM-1".into())), Ok(()));
}

#[test]
fn window_action_moves_to_a_workspace() {
    let mem = MemCompositor::new();
    let id = mem.spawn_window("app", "t");
    let mut events = mem.events().unwrap();
    mem.window_action(id, WindowAction::MoveToWorkspace { workspace: SECOND })
        .unwrap();
    assert_eq!(mem.windows().unwrap()[0].workspace, Some(SECOND));
    assert_eq!(mem.workspaces().unwrap()[1].windows, vec![id]);
    assert!(
        matches!(next_event(&mut events), WmEvent::WindowMoved { window } if window.workspace == Some(SECOND))
    );
    let error = mem
        .window_action(
            id,
            WindowAction::MoveToWorkspace {
                workspace: WorkspaceId(9),
            },
        )
        .unwrap_err();
    assert_invalid(&error);
}

#[test]
fn window_action_fullscreen_and_float_toggle() {
    let mem = MemCompositor::new();
    let id = mem.spawn_window("app", "t");
    mem.window_action(id, WindowAction::Fullscreen).unwrap();
    mem.window_action(id, WindowAction::Float).unwrap();
    let state = mem.windows().unwrap()[0].state;
    assert!(state.fullscreen && state.floating);
    mem.window_action(id, WindowAction::Fullscreen).unwrap();
    mem.window_action(id, WindowAction::Float).unwrap();
    let state = mem.windows().unwrap()[0].state;
    assert!(!state.fullscreen && !state.floating);
}

#[test]
fn window_action_close_removes_the_window() {
    let mem = MemCompositor::new();
    let id = mem.spawn_window("app", "t");
    mem.window_action(id, WindowAction::Close).unwrap();
    assert_eq!(mem.windows().unwrap(), vec![]);
    assert_invalid(&mem.window_action(id, WindowAction::Close).unwrap_err());
}

#[test]
fn actions_without_their_cap_are_code_6_and_change_nothing() {
    let mem = MemCompositor::new();
    let id = mem.spawn_window("app", "t");
    let before = mem.windows().unwrap();
    for action in [
        WindowAction::AlwaysOnTop,
        WindowAction::Pip,
        WindowAction::Scratchpad,
    ] {
        assert_code_6(&mem.window_action(id, action).unwrap_err());
    }
    assert_eq!(mem.windows().unwrap(), before);
}

#[test]
fn apply_layout_scrolling_on_mem_is_unsupported() {
    let mem = MemCompositor::new();
    let error = mem
        .apply_layout(MAIN, LayoutMode::Scrolling, &LayoutOpts::default())
        .unwrap_err();
    assert_code_6(&error);
    assert_eq!(error.details()["cap"], "layout.scrolling");
    assert_eq!(mem.layout_of(MAIN).unwrap().0, LayoutMode::Tiling);
}

#[test]
fn layout_opts_unsupported_field_is_code_6() {
    let mem = MemCompositor::new();
    let opts = LayoutOpts {
        columns: Some(3),
        gaps: Some(4),
        ..LayoutOpts::default()
    };
    for mode in [LayoutMode::Tiling, LayoutMode::Floating] {
        assert_code_6(&mem.apply_layout(MAIN, mode, &opts).unwrap_err());
    }
    assert_eq!(mem.layout_of(MAIN).unwrap().1, LayoutOpts::default());
}

#[test]
fn dwindle_is_accepted_because_the_cap_is_there() {
    let mem = MemCompositor::new();
    let opts = LayoutOpts {
        variant: Some(TilingVariant::Dwindle),
        gaps: Some(8),
        borders: Some(2),
        ratio: Some(0.6),
        master_count: Some(1),
        ..LayoutOpts::default()
    };
    let mut events = mem.events().unwrap();
    mem.apply_layout(SECOND, LayoutMode::Tiling, &opts).unwrap();
    assert_eq!(mem.layout_of(SECOND), Some((LayoutMode::Tiling, opts)));
    assert_eq!(
        next_event(&mut events),
        WmEvent::LayoutChanged {
            workspace: SECOND,
            mode: LayoutMode::Tiling
        }
    );
}

#[test]
fn bad_layout_input_is_invalid_not_unsupported() {
    let mem = MemCompositor::new();
    for ratio in [0.0, 1.0, -0.5, f64::NAN] {
        let opts = LayoutOpts {
            ratio: Some(ratio),
            ..LayoutOpts::default()
        };
        assert_invalid(
            &mem.apply_layout(MAIN, LayoutMode::Tiling, &opts)
                .unwrap_err(),
        );
    }
    let variant = LayoutOpts {
        variant: Some(TilingVariant::MasterStack),
        ..LayoutOpts::default()
    };
    assert_invalid(
        &mem.apply_layout(MAIN, LayoutMode::Floating, &variant)
            .unwrap_err(),
    );
    assert_invalid(
        &mem.apply_layout(WorkspaceId(9), LayoutMode::Tiling, &LayoutOpts::default())
            .unwrap_err(),
    );
}

#[test]
fn set_outputs_changes_what_is_named_and_leaves_the_rest() {
    let mem = MemCompositor::new();
    let mut events = mem.events().unwrap();
    let setting = OutputSetting {
        name: "MEM-1".into(),
        scale: Some(2.0),
        position: Some(Point { x: 10, y: 20 }),
        enabled: Some(false),
        ..OutputSetting::default()
    };
    mem.set_outputs(&OutputsConfig {
        outputs: vec![setting],
    })
    .unwrap();
    let output = &mem.outputs().unwrap()[0];
    assert_eq!(output.scale, 2.0);
    assert_eq!(output.position, Point { x: 10, y: 20 });
    assert!(!output.enabled);
    assert_eq!(output.transform, Transform::Normal);
    assert!(matches!(
        next_event(&mut events),
        WmEvent::OutputsChanged { .. }
    ));
}

#[test]
fn set_outputs_refuses_whole_when_one_setting_is_bad() {
    let mem = MemCompositor::new();
    let good = OutputSetting {
        name: "MEM-1".into(),
        scale: Some(2.0),
        ..OutputSetting::default()
    };
    for bad in [
        OutputSetting {
            name: "nowhere".into(),
            ..OutputSetting::default()
        },
        OutputSetting {
            name: "MEM-1".into(),
            scale: Some(0.0),
            ..OutputSetting::default()
        },
        OutputSetting {
            name: "MEM-1".into(),
            mode: Some(Mode {
                width: 1,
                height: 1,
                refresh_millihertz: 1,
            }),
            ..OutputSetting::default()
        },
    ] {
        let error = mem
            .set_outputs(&OutputsConfig {
                outputs: vec![good.clone(), bad],
            })
            .unwrap_err();
        assert_invalid(&error);
        assert_eq!(mem.outputs().unwrap()[0].scale, 1.0);
    }
}

#[test]
fn set_keymap_keeps_the_layouts_and_needs_one() {
    let mem = MemCompositor::new();
    let keymap = KeymapConfig {
        layouts: vec!["us".into(), "ru".into()],
        options: None,
    };
    mem.set_keymap(&keymap).unwrap();
    assert_eq!(mem.keymap(), vec!["us", "ru"]);
    assert_invalid(&mem.set_keymap(&KeymapConfig::default()).unwrap_err());
    assert_eq!(mem.keymap(), vec!["us", "ru"]);
}

#[test]
fn config_is_generated_validated_and_reloaded() {
    let mem = MemCompositor::new();
    let source = WmToml {
        text: "# note\n\n gap = 4 \nborder = 1\n".into(),
        layouts: String::new(),
        ..Default::default()
    };
    let config = mem.generate_config(&source).unwrap();
    assert_eq!(config.files["mem.conf"], "gap = 4\nborder = 1\n");
    assert_eq!(mem.validate_config(&config).unwrap(), vec![]);
    mem.install_config(config);
    let mut events = mem.events().unwrap();
    mem.reload().unwrap();
    assert_eq!(next_event(&mut events), WmEvent::ConfigReloaded);
    assert_eq!(mem.reload_count(), 1);
}

#[test]
fn validate_reports_lines_and_reload_refuses_an_invalid_config() {
    let mem = MemCompositor::new();
    let config = mem
        .generate_config(&WmToml {
            text: "gap = 1\nnonsense\ngap = 2\n".into(),
            layouts: String::new(),
            ..Default::default()
        })
        .unwrap();
    let issues = mem.validate_config(&config).unwrap();
    assert_eq!(issues.len(), 2);
    assert!(
        issues
            .iter()
            .any(|issue| issue.level == IssueLevel::Warning && issue.message.contains("line 3"))
    );
    assert!(
        issues
            .iter()
            .any(|issue| issue.level == IssueLevel::Error && issue.message.contains("line 2"))
    );
    let missing = mem.validate_config(&GeneratedConfig::default()).unwrap();
    assert_eq!(missing[0].level, IssueLevel::Error);
    mem.install_config(config);
    assert_invalid(&mem.reload().unwrap_err());
    assert_eq!(mem.reload_count(), 0);
}

#[test]
fn window_session_roundtrip() {
    let mem = MemCompositor::new();
    mem.spawn_window("org.a", "one");
    let floating = mem.spawn_window_on(SECOND, "org.b", "two");
    mem.window_action(floating, WindowAction::Float).unwrap();
    mem.apply_layout(MAIN, LayoutMode::Floating, &LayoutOpts::default())
        .unwrap();
    let session = mem.save_session().unwrap();
    assert_eq!(session.schema_version, 1);
    assert_eq!(session.windows.len(), 2);
    assert_eq!(session.windows[0].workspace.as_deref(), Some("main"));
    assert_eq!(session.windows[0].mode, LayoutMode::Floating);
    assert_eq!(session.windows[1].mode, LayoutMode::Floating);
    let json = serde_json::to_string(&session).unwrap();
    let back: WindowSession = serde_json::from_str(&json).unwrap();
    assert_eq!(back, session);

    let fresh = MemCompositor::new();
    let report = fresh.restore_session(&back).unwrap();
    assert_eq!(report.restored, vec!["org.a", "org.b"]);
    assert!(report.skipped.is_empty());
    let windows = fresh.windows().unwrap();
    assert_eq!(windows[0].workspace, Some(MAIN));
    assert_eq!(windows[1].workspace, Some(SECOND));
    assert!(windows[1].state.floating);
    assert_eq!(fresh.save_session().unwrap(), session);
}

#[test]
fn restore_skips_what_it_cannot_place() {
    let mem = MemCompositor::new();
    let saved = |app_id: &str, workspace: Option<&str>, mode| SessionWindow {
        app_id: app_id.into(),
        command: None,
        workspace: workspace.map(str::to_owned),
        output: None,
        mode,
        geometry: None,
    };
    let session = WindowSession {
        schema_version: 1,
        windows: vec![
            saved("ok", None, LayoutMode::Tiling),
            saved("lost", Some("gone"), LayoutMode::Tiling),
            saved("scroll", Some("main"), LayoutMode::Scrolling),
        ],
    };
    let report = mem.restore_session(&session).unwrap();
    assert_eq!(report.restored, vec!["ok"]);
    let skipped: Vec<&str> = report
        .skipped
        .iter()
        .map(|window| window.app_id.as_str())
        .collect();
    assert_eq!(skipped, vec!["lost", "scroll"]);
    assert_eq!(mem.windows().unwrap().len(), 1);
}

#[test]
fn session_has_no_titles() {
    let mem = MemCompositor::new();
    mem.spawn_window("org.a", "SECRET-MARKER-7f3");
    mem.spawn_window("", "SECRET-MARKER-7f3");
    let json = serde_json::to_string(&mem.save_session().unwrap()).unwrap();
    assert!(!json.contains("SECRET-MARKER-7f3"), "{json}");
    assert!(!json.contains("title"), "{json}");
    let fresh = MemCompositor::new();
    fresh.restore_session(&mem.save_session().unwrap()).unwrap();
    assert!(
        fresh
            .windows()
            .unwrap()
            .iter()
            .all(|window| window.title.is_none())
    );
}

#[test]
fn start_and_stop_session() {
    let mem = MemCompositor::new();
    let first = mem.start_session(&SessionOpts::default()).unwrap();
    let second = mem.start_session(&SessionOpts::default()).unwrap();
    assert_ne!(first, second);
    assert_eq!(mem.running_sessions(), 2);
    mem.stop_session(first).unwrap();
    assert_eq!(mem.running_sessions(), 1);
    assert_invalid(&mem.stop_session(first).unwrap_err());
}

#[test]
fn setup_and_session_without_their_caps_are_code_6() {
    let bare = MemCompositor::with_caps(Caps::of(&[wm::LAYOUT_TILING]));
    assert_code_6(&bare.set_keymap(&KeymapConfig::default()).unwrap_err());
    assert_code_6(&bare.set_outputs(&OutputsConfig::default()).unwrap_err());
    assert_code_6(&bare.save_session().unwrap_err());
    let full = MemCompositor::new();
    assert!(full.save_session().is_ok());
}

fn geometry_of(mem: &MemCompositor, id: WindowId) -> Rect {
    mem.windows()
        .unwrap()
        .into_iter()
        .find(|window| window.id == id)
        .and_then(|window| window.geometry)
        .expect("a tiled window has a place")
}

#[test]
fn tiled_windows_open_in_columns_and_consume_or_expel_moves_them() {
    let mem = MemCompositor::new();
    let first = mem.spawn_window("app", "one");
    let second = mem.spawn_window("app", "two");
    assert_eq!(geometry_of(&mem, first).x, 0);
    assert_eq!(geometry_of(&mem, second).x, 960);
    mem.window_action(second, WindowAction::ConsumeOrExpelLeft)
        .unwrap();
    assert_eq!(geometry_of(&mem, second).x, 0);
    assert_eq!(geometry_of(&mem, second).y, 540);
    mem.window_action(second, WindowAction::ConsumeOrExpelLeft)
        .unwrap();
    assert_eq!(geometry_of(&mem, second).y, 0);
    assert_eq!(geometry_of(&mem, first).x, 960);
}

#[test]
fn column_width_and_window_height_are_shares_of_the_output() {
    let mem = MemCompositor::new();
    let first = mem.spawn_window("app", "one");
    let second = mem.spawn_window("app", "two");
    mem.window_action(second, WindowAction::ConsumeOrExpelLeft)
        .unwrap();
    mem.window_action(first, WindowAction::SetColumnWidth { proportion: 0.25 })
        .unwrap();
    mem.window_action(first, WindowAction::SetWindowHeight { proportion: 0.75 })
        .unwrap();
    let top = geometry_of(&mem, first);
    assert_eq!((top.width, top.height), (480, 810));
    assert_eq!(geometry_of(&mem, second).height, 270);
}

#[test]
fn column_actions_refuse_a_floating_window_and_a_bad_proportion() {
    let mem = MemCompositor::new();
    let id = mem.spawn_window("app", "one");
    for bad in [0.0, 1.5] {
        let action = WindowAction::SetColumnWidth { proportion: bad };
        assert_invalid(&mem.window_action(id, action).unwrap_err());
    }
    mem.window_action(id, WindowAction::Float).unwrap();
    for action in [
        WindowAction::ConsumeOrExpelLeft,
        WindowAction::SetColumnWidth { proportion: 0.5 },
        WindowAction::SetWindowHeight { proportion: 0.5 },
    ] {
        assert_invalid(&mem.window_action(id, action).unwrap_err());
    }
}

#[test]
fn column_actions_without_window_actions_are_code_6() {
    let mem = MemCompositor::with_caps(Caps::of(&[]));
    let id = mem.spawn_window("app", "one");
    assert_code_6(
        &mem.window_action(id, WindowAction::ConsumeOrExpelLeft)
            .unwrap_err(),
    );
}
