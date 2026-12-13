//! Ported from ccswitch's `test_sessions.py`: fake transcripts and processes in
//! temp dirs, never the real Claude Code folders.

use std::collections::{HashMap, HashSet};
use std::fs;

use serde_json::{Value, json};
use tempfile::TempDir;

use super::*;

const SESSION_ID: &str = "11111111-2222-3333-4444-555555555555";
const OWN_PID: u32 = 4242;

fn limit_entry() -> Value {
    json!({
        "type": "assistant",
        "uuid": "e1",
        "timestamp": "2099-01-01T00:00:00.000Z",
        "isApiErrorMessage": true,
        "error": "rate_limit",
        "message": {
            "model": "<synthetic>",
            "content": [{"type": "text", "text": "You've hit your session limit · resets 2am (Asia/Bangkok)"}],
        },
    })
}

fn login_entry() -> Value {
    json!({
        "type": "assistant",
        "uuid": "l1",
        "timestamp": "2099-01-01T00:00:00.000Z",
        "isApiErrorMessage": true,
        "error": "authentication_failed",
        "message": {
            "model": "<synthetic>",
            "content": [{"type": "text", "text": "Login expired · Please run /login"}],
        },
    })
}

/// Processes the test decides on.
#[derive(Default)]
struct FakeProcesses {
    alive: HashSet<u32>,
    list: Vec<Process>,
    parents: HashMap<u32, u32>,
}

impl Processes for FakeProcesses {
    fn alive(&self, pid: u32) -> bool {
        self.alive.contains(&pid)
    }
    fn list(&self) -> Vec<Process> {
        self.list.clone()
    }
    fn parent(&self, pid: u32) -> u32 {
        self.parents.get(&pid).copied().unwrap_or(0)
    }
}

struct FakeWindows(Vec<Window>);

impl Windows for FakeWindows {
    fn windows(&self) -> Vec<Window> {
        self.0.clone()
    }
}

fn running() -> FakeProcesses {
    FakeProcesses {
        alive: HashSet::from([OWN_PID]),
        ..FakeProcesses::default()
    }
}

fn launcher() -> Launcher {
    Launcher {
        claude: "claude".into(),
        terminal: Terminal::Foot,
    }
}

fn window_of(pid: u32, address: &str, title: &str) -> Window {
    Window {
        pid,
        address: address.into(),
        title: title.into(),
    }
}

fn dirs_in(root: &TempDir) -> SessionDirs {
    SessionDirs::new(&root.path().join("claude"))
}

/// One session file and its transcript: a prompt, `entries`, a trailing summary.
fn write_session(dirs: &SessionDirs, kind: &str, entries: &[Value], pid: u32) {
    fs::create_dir_all(&dirs.sessions).unwrap();
    let info = json!({
        "pid": pid, "sessionId": SESSION_ID, "cwd": "/home/u/proj", "kind": kind,
        "jobId": "11111111", "status": "idle", "name": "demo", "updatedAt": 1,
    });
    fs::write(dirs.sessions.join("1.json"), info.to_string()).unwrap();
    let project = dirs.projects.join("-home-u-proj");
    fs::create_dir_all(&project).unwrap();
    let mut lines = vec![json!({"type": "user", "uuid": "u0", "message": {"content": "hi"}})];
    lines.extend_from_slice(entries);
    lines.push(json!({"type": "summary", "summary": "x"}));
    let text: String = lines.iter().map(|line| format!("{line}\n")).collect();
    fs::write(project.join(format!("{SESSION_ID}.jsonl")), text).unwrap();
}

fn only_session(dirs: &SessionDirs) -> Session {
    let mut found = list_sessions(dirs, &running());
    assert_eq!(found.len(), 1);
    found.remove(0)
}

fn argv_of(step: &Step) -> &[String] {
    match step {
        Step::Run { argv, .. } | Step::Spawn { argv, .. } => argv,
        other => panic!("no argv in {other:?}"),
    }
}

fn strings(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|part| part.to_string()).collect()
}

fn bg_session() -> Session {
    Session {
        session_id: "s".repeat(36),
        job_id: "11111111".into(),
        kind: Kind::Bg,
        cwd: "/p".into(),
        name: "demo".into(),
        live: true,
        ..Session::default()
    }
}

// test_limit_stop_detected
#[test]
fn limit_stop_detected() {
    let root = TempDir::new().unwrap();
    let dirs = dirs_in(&root);
    write_session(&dirs, "bg", &[limit_entry()], OWN_PID);
    let stop = only_session(&dirs).limit_stop.unwrap();
    assert_eq!(stop.uuid, "e1");
    assert!(stop.text.contains("session limit"));
    assert_eq!(stop.at, "2099-01-01T00:00:00.000Z");
}

// test_normal_reply_is_not_a_stop
#[test]
fn normal_reply_is_not_a_stop() {
    let reply = json!({
        "type": "assistant", "uuid": "a1",
        "message": {"model": "claude", "content": [{"type": "text", "text": "I checked the rate limit handling"}]},
    });
    let root = TempDir::new().unwrap();
    let dirs = dirs_in(&root);
    write_session(&dirs, "bg", &[limit_entry(), reply], OWN_PID);
    assert_eq!(only_session(&dirs).limit_stop, None);
}

// test_dead_sessions_hidden
#[test]
fn dead_sessions_are_hidden() {
    let root = TempDir::new().unwrap();
    let dirs = dirs_in(&root);
    write_session(&dirs, "bg", &[limit_entry()], 4_194_304 + 12_345);
    assert!(list_sessions(&dirs, &running()).is_empty());
}

// test_continue_plan_bg
#[test]
fn continue_plan_of_a_background_job() {
    let session = Session {
        job_id: "j1".into(),
        session_id: "s1".into(),
        pid: 42,
        ..bg_session()
    };
    let steps = continue_plan(&session, "go on", &launcher());
    let lines: Vec<String> = steps.iter().map(Step::describe).collect();
    assert_eq!(
        lines,
        [
            "claude stop j1",
            "wait for pid 42",
            "claude --bg --resume s1 'go on'"
        ]
    );
}

// test_continue_plan_interactive
#[test]
fn continue_plan_of_an_interactive_conversation() {
    let session = Session {
        job_id: String::new(),
        session_id: "s1".into(),
        pid: 42,
        kind: Kind::Interactive,
        ..bg_session()
    };
    let steps = continue_plan(&session, "go", &launcher());
    assert_eq!(steps[0], Step::Terminate { pid: 42 });
    assert_eq!(steps[1], Step::WaitExit { pid: 42 });
    let argv = argv_of(&steps[2]);
    assert!(matches!(steps[2], Step::Spawn { .. }));
    assert_eq!(
        argv[argv.len() - 4..],
        strings(&["claude", "--resume", "s1", "go"])[..]
    );
    assert_eq!(argv[..3], strings(&["foot", "-D", "/p"])[..]);
}

// test_session_describes_gist_activity_and_last_run
#[test]
fn session_describes_gist_activity_and_last_run() {
    let command = json!({
        "type": "user", "uuid": "u1",
        "message": {"content": "<command-name>/grilling</command-name> <command-args>plan the app</command-args>"},
    });
    let title = json!({"type": "ai-title", "aiTitle": "app plan"});
    let root = TempDir::new().unwrap();
    let dirs = dirs_in(&root);
    write_session(&dirs, "bg", &[command.clone(), title], OWN_PID);
    let item = only_session(&dirs);
    assert_eq!(item.gist, "hi");
    assert_eq!(item.name, "demo");
    assert_eq!(prompt_text(&command), "/grilling plan the app");
    assert_eq!(item.activity, Activity::Idle);
    assert!(item.last_active_at > 1);
}

// test_job_state_wins_for_gist_and_activity
#[test]
fn job_state_wins_for_gist_and_activity() {
    let root = TempDir::new().unwrap();
    let dirs = dirs_in(&root);
    write_session(&dirs, "bg", &[], OWN_PID);
    let job = dirs.jobs.join("11111111");
    fs::create_dir_all(&job).unwrap();
    let state = json!({"tempo": "active", "intent": "build the widget", "detail": "Reading files"});
    fs::write(job.join("state.json"), state.to_string()).unwrap();
    let item = only_session(&dirs);
    assert_eq!(
        (item.activity, item.gist.as_str(), item.detail.as_str()),
        (Activity::Working, "build the widget", "Reading files")
    );
}

// test_closed_session_resumes_in_background
#[test]
fn closed_session_resumes_in_background() {
    let root = TempDir::new().unwrap();
    let dirs = dirs_in(&root);
    write_session(&dirs, "bg", &[limit_entry()], 4_194_304 + 12_345);
    let record = OfflineRecord {
        cwd: "/home/u/proj".into(),
        job_id: String::new(),
    };
    let item = offline(&dirs, SESSION_ID, Some(&record)).unwrap();
    assert!(!item.live);
    let lines: Vec<String> = continue_plan(&item, "go", &launcher())
        .iter()
        .map(Step::describe)
        .collect();
    assert_eq!(lines, [format!("claude --bg --resume {SESSION_ID} go")]);
}

// test_open_focuses_existing_window_or_opens_terminal
#[test]
fn open_focuses_existing_window_or_opens_terminal() {
    let launcher = Launcher {
        claude: "claude".into(),
        terminal: Terminal::XdgExec("term".into()),
    };
    let mut processes = FakeProcesses {
        list: vec![Process {
            pid: 500,
            argv: strings(&["claude", "attach", "11111111"]),
        }],
        parents: HashMap::from([(500, 501), (501, 7)]),
        ..FakeProcesses::default()
    };
    let clients = FakeWindows(vec![window_of(7, "0xterm", "◐ other chat")]);
    let bg = bg_session();
    let focus_term = vec![Step::FocusWindow {
        address: "0xterm".into(),
    }];

    // `claude attach` runs inside the terminal pid 7
    assert_eq!(
        open_plan(&bg, false, &clients, &processes, &launcher).unwrap(),
        focus_term
    );
    let [fresh] = &open_plan(&bg, true, &clients, &processes, &launcher).unwrap()[..] else {
        panic!("one step")
    };
    assert_eq!(
        argv_of(fresh),
        strings(&["term", "--dir=/p", "claude", "attach", "11111111"])
    );

    // viewed inside another claude: found by the window title
    processes.list.clear();
    let titled = FakeWindows(vec![window_of(9, "0xother", "✳ demo")]);
    assert_eq!(
        open_plan(&bg, false, &titled, &processes, &launcher).unwrap(),
        vec![Step::FocusWindow {
            address: "0xother".into()
        }]
    );
    let none = FakeWindows(vec![]);
    assert!(matches!(
        open_plan(&bg, false, &none, &processes, &launcher).unwrap()[0],
        Step::Spawn { .. }
    ));

    let closed = Session {
        live: false,
        ..bg.clone()
    };
    let [resume] = &open_plan(&closed, false, &none, &processes, &launcher).unwrap()[..] else {
        panic!("one step")
    };
    assert_eq!(
        argv_of(resume),
        [
            &strings(&["term", "--dir=/p", "claude", "--resume"])[..],
            &["s".repeat(36)]
        ]
        .concat()
    );

    // an interactive one is focused even when a new window was asked for
    let interactive = Session {
        kind: Kind::Interactive,
        pid: 6,
        name: String::new(),
        ..bg
    };
    processes.parents = HashMap::from([(6, 7)]);
    assert_eq!(
        open_plan(&interactive, true, &clients, &processes, &launcher).unwrap(),
        focus_term
    );
    assert_eq!(
        open_plan(&interactive, false, &none, &processes, &launcher),
        Err(OpenError::WindowNotFound)
    );
}

// test_login_stop_is_not_a_limit
#[test]
fn login_stop_is_not_a_limit() {
    assert_eq!(login_stop(Some(&login_entry())).unwrap().uuid, "l1");
    assert_eq!(limit_stop(Some(&login_entry())), None);
    assert_eq!(login_stop(Some(&limit_entry())), None);
    let root = TempDir::new().unwrap();
    let dirs = dirs_in(&root);
    write_session(&dirs, "bg", &[login_entry()], OWN_PID);
    let item = only_session(&dirs);
    assert_eq!(item.activity, Activity::Login);
    assert_eq!(item.limit_stop, None);
}

// Beyond the Python tests: the pieces the ported ones only touch in passing.

#[test]
fn the_tail_read_is_bounded_and_skips_a_cut_line() {
    let root = TempDir::new().unwrap();
    let dirs = dirs_in(&root);
    write_session(&dirs, "bg", &[], OWN_PID);
    let path = find_transcript(&dirs, SESSION_ID, "").unwrap();
    let filler = json!({"type": "user", "message": {"content": "x".repeat(1000)}}).to_string();
    let mut text = String::from("{\"type\":\"user\",\"uuid\":\"only-in-the-head\"}\n");
    for _ in 0..(TAIL_BYTES / 1000 + 50) {
        text.push_str(&filler);
        text.push('\n');
    }
    text.push_str(&json!({"type": "assistant", "uuid": "last"}).to_string());
    fs::write(&path, text).unwrap();
    assert_eq!(last_entry(&path).unwrap()["uuid"], "last");
    assert_eq!(first_prompt(&path), "x".repeat(1000));
}

#[test]
fn transcripts_are_found_by_slug_or_by_search() {
    let root = TempDir::new().unwrap();
    let dirs = dirs_in(&root);
    write_session(&dirs, "bg", &[], OWN_PID);
    let expected = dirs
        .projects
        .join("-home-u-proj")
        .join(format!("{SESSION_ID}.jsonl"));
    assert_eq!(
        find_transcript(&dirs, SESSION_ID, "/home/u/proj"),
        Some(expected.clone())
    );
    assert_eq!(
        find_transcript(&dirs, SESSION_ID, "/elsewhere"),
        Some(expected)
    );
    assert_eq!(find_transcript(&dirs, "missing", ""), None);
    assert_eq!(find_transcript(&dirs, "../escape", ""), None);
    assert_eq!(find_transcript(&dirs, "", ""), None);
}

#[test]
fn tail_facts_gather_title_prompt_and_last_message() {
    let root = TempDir::new().unwrap();
    let dirs = dirs_in(&root);
    let lines = [
        json!({"type": "custom-title", "customTitle": "my title"}),
        json!({"type": "user", "message": {"content": [{"type": "text", "text": "  do   the thing "}]}}),
        json!({"type": "assistant", "uuid": "a9", "message": {"content": "ok"}}),
    ];
    write_session(&dirs, "bg", &lines, OWN_PID);
    let path = find_transcript(&dirs, SESSION_ID, "").unwrap();
    let facts = tail_facts(&path);
    assert_eq!(facts.title, "my title");
    assert_eq!(facts.last_prompt, "do the thing");
    assert_eq!(facts.entry.unwrap()["uuid"], "a9");
}

#[test]
fn prompts_skip_wrappers_and_tool_results() {
    let user = |content: Value| json!({"type": "user", "message": {"content": content}});
    assert_eq!(
        prompt_text(&user(json!("<system-reminder>x</system-reminder>"))),
        ""
    );
    assert_eq!(
        prompt_text(&user(json!("[Request interrupted by user]"))),
        ""
    );
    assert_eq!(
        prompt_text(&user(json!([{"type": "tool_result", "content": "x"}]))),
        ""
    );
    assert_eq!(
        prompt_text(&json!({"type": "user", "isMeta": true, "message": {"content": "hi"}})),
        ""
    );
    assert_eq!(
        prompt_text(&json!({"type": "assistant", "message": {"content": "hi"}})),
        ""
    );
}

#[test]
fn activity_order_and_blocked_limit() {
    let stop = Stop::default();
    assert_eq!(
        activity("busy", "", "", Some(&stop), Some(&stop)),
        Activity::Limit
    );
    assert_eq!(
        activity("busy", "", "", None, Some(&stop)),
        Activity::Working
    );
    assert_eq!(
        activity("idle", "blocked", "You hit your weekly limit", None, None),
        Activity::Limit
    );
    assert_eq!(
        activity("idle", "blocked", "needs input", None, None),
        Activity::Waiting
    );
    assert_eq!(activity("waiting", "", "", None, None), Activity::Waiting);
    assert!(Activity::Working < Activity::Limit && Activity::Waiting < Activity::Idle);
}

#[test]
fn clip_collapses_and_cuts() {
    assert_eq!(clip("  a \n b ", 160), "a b");
    assert_eq!(clip("abcdefghij", 5), "abcd…");
}

#[test]
fn live_sessions_are_listed_working_first() {
    let root = TempDir::new().unwrap();
    let dirs = dirs_in(&root);
    write_session(&dirs, "bg", &[], OWN_PID);
    fs::write(dirs.sessions.join("notes.txt"), "not a session").unwrap();
    fs::write(dirs.sessions.join("2.json"), "{broken").unwrap();
    let info = json!({"pid": 77, "sessionId": "other", "kind": "interactive", "status": "busy"});
    fs::write(dirs.sessions.join("3.json"), info.to_string()).unwrap();
    let processes = FakeProcesses {
        alive: HashSet::from([OWN_PID, 77]),
        ..FakeProcesses::default()
    };
    let found = list_sessions(&dirs, &processes);
    let order: Vec<(&str, Activity)> = found
        .iter()
        .map(|item| (item.session_id.as_str(), item.activity))
        .collect();
    assert_eq!(
        order,
        [("other", Activity::Working), (SESSION_ID, Activity::Idle)]
    );
    assert_eq!(found[0].kind, Kind::Interactive);
}

#[test]
fn offline_takes_the_directory_from_the_transcript() {
    let root = TempDir::new().unwrap();
    let dirs = dirs_in(&root);
    write_session(
        &dirs,
        "bg",
        &[json!({"type": "user", "cwd": "/home/u/proj", "message": {"content": "a"}})],
        OWN_PID,
    );
    let item = offline(&dirs, SESSION_ID, None).unwrap();
    assert_eq!(
        (item.cwd.as_str(), item.pid, item.status.as_str()),
        ("/home/u/proj", 0, "")
    );
    assert_eq!(offline(&dirs, "missing", None), None);
}

#[test]
fn steps_quote_what_a_shell_would() {
    let step = Step::Run {
        argv: strings(&["claude", "it's", "a b", ""]),
        cwd: String::new(),
    };
    assert_eq!(step.describe(), "claude 'it'\"'\"'s' 'a b' ''");
}

#[test]
fn launcher_reads_its_environment_only() {
    let env = HashMap::from([("AGENTCTL_CLAUDE".to_string(), "/opt/claude".to_string())]);
    assert_eq!(
        Launcher::detect(&env),
        Launcher {
            claude: "/opt/claude".into(),
            terminal: Terminal::Foot
        }
    );
    assert_eq!(Launcher::detect(&HashMap::new()).claude, "claude");
}

#[test]
fn procfs_knows_the_running_test() {
    let own = std::process::id();
    assert!(ProcFs.alive(own));
    assert!(!ProcFs.alive(0));
    assert!(ProcFs.parent(own) > 0);
    assert!(ProcFs.list().iter().any(|process| process.pid == own));
}
