//! `ui_frame_budget`, the part of CI (09.4): an input gets its frame within
//! 50 ms at the effect level `none` with software rendering.
//!
//! The probe is `apps/rachi-shell/tests/FrameProbe.qml`: an item that changes
//! its colour when it is clicked and says when the frame with the change left
//! its window (`swapped`) and when the frame after it did (`next`). It runs
//! in two places:
//!
//! - headless (`frame-probe.qml`, Quickshell offscreen, not ignored): clicks
//!   come from Qt Test through Qt's own event path. There is no compositor
//!   and no GL here (Qt Quick draws with its software backend), so what is
//!   measured is the handler, the scene graph and the drawing of Qt alone.
//!   This is where the probe is seen to fail on a fake slow frame.
//! - in the session of the live image (`frame-probe-layer.qml`, the scenario
//!   `ui_frame_budget`, ignored like every VM scenario): the clicks are the
//!   machine's pointer, pressed by the hypervisor.
//!
//! What the scenario's interval covers, from its start to its end: the
//! guest's kernel stamps the event of the pointer; libinput and niri hand it
//! to the window (`stamp` is that kernel time, in the event itself); Qt runs
//! the handler, the scene graph draws with llvmpipe and the window commits
//! the frame; niri takes that frame into a frame of the output and lets the
//! window draw again; the window commits the frame after it (`next`). Qt's
//! Wayland platform holds the swap of a frame back until the compositor has
//! sent the frame callback of the one before (`waitForFrameSync` in
//! `QWaylandGLContext::swapBuffers`, read in Qt's source, not proven by an
//! experiment here; it gives up after 100 ms, which misses the budget, not
//! meets it). The end is therefore later than the moment the compositor had
//! the frame with the change in its own frame: the interval is the larger one.
//!
//! What it does NOT cover: the way from the hypervisor's command to the
//! guest's kernel (the virtual USB tablet is polled); the scan-out, which a
//! virtual display does not have (nothing here is «on glass»); and a real
//! item of the shell: the placeholder shell draws nothing and takes no input,
//! so the probe is a window of its own Quickshell beside the shell, not an
//! item inside the shell's process.
//!
//! The other half of `ui_frame_budget`, the cold start of `rachi-hub` within
//! 800 ms, is NOT RUN: `rachi-hub` does not exist. The scenario prints that
//! line; nothing here passes on its behalf.
//!
//! The scenario needs a test image, QEMU and OVMF, so it is ignored by
//! default; `scripts/vmtest-live.sh` runs it.

mod common;

use std::io::{BufRead, BufReader};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread::{self, sleep};
use std::time::{Duration, Instant};

use rachi_vmtest::{Agent, ShellKind, vmtest};
use serde_json::Value;

use common::session::{SESSION_USER, Session, enable_shell, in_session, wait_for_session};
use common::{Scenario, ask, live_machine_of, power_off, shell};

/// The budget of 09.4. It is the requirement: a run that misses it fails, the number stays.
const BUDGET_MS: f64 = 50.0;
/// Each run of the probe is a new process; this many are made.
const RUNS: usize = 3;
/// The first inputs of a run are not counted: the first frames compile shaders and fill caches.
const WARM_UP: usize = 5;
/// Inputs counted per run.
const MEASURED: usize = 30;
/// An input counts when its window had been at rest this long (see `quiet` in the probe).
const AT_REST_MS: f64 = 100.0;
/// How many of the counted inputs of a run may be dropped for a window that was drawing.
const MAY_BE_DROPPED: usize = MEASURED / 5;
/// The share of the inputs of a run that must be within the budget.
const SHARE: f64 = 0.9;

/// One input, as the probe reported it; every field is in milliseconds.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Sample {
    stamp: f64,
    handled: f64,
    swapped: f64,
    next: f64,
    quiet: f64,
}

/// A line of the probe without its `PROBE ` mark.
fn parse(line: &str) -> Option<Sample> {
    let mut fields = line.strip_prefix("frame ")?.split(' ');
    let mut field = |name: &str| -> Option<f64> {
        let (key, value) = fields.next()?.split_once('=')?;
        (key == name).then(|| value.parse().ok())?
    };
    field("sample")?;
    Some(Sample {
        stamp: field("stamp")?,
        handled: field("handled")?,
        swapped: field("swapped")?,
        next: field("next")?,
        quiet: field("quiet")?,
    })
}

/// The smallest value that at least `share` of the values do not exceed (nearest rank).
fn percentile(values: &[f64], share: f64) -> f64 {
    assert!(!values.is_empty(), "no value to rank");
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let rank = (share * sorted.len() as f64).ceil() as usize;
    sorted[rank.clamp(1, sorted.len()) - 1]
}

/// What one run of the probe came to.
#[derive(Debug, PartialEq)]
struct Run {
    counted: usize,
    dropped: usize,
    median: f64,
    /// The value [`SHARE`] of the inputs stayed within: what the budget is compared with.
    ranked: f64,
    worst: f64,
}

/// The run of `samples` measured by `interval`: the warm-up left out, then the inputs into a
/// window that was drawing.
fn run_of(samples: &[Sample], interval: impl Fn(&Sample) -> f64) -> Result<Run, String> {
    if samples.len() < WARM_UP + MEASURED {
        return Err(format!(
            "{} inputs reported, {} needed",
            samples.len(),
            WARM_UP + MEASURED
        ));
    }
    let measured = &samples[WARM_UP..WARM_UP + MEASURED];
    let values: Vec<f64> = measured
        .iter()
        .filter(|sample| sample.quiet >= AT_REST_MS)
        .map(interval)
        .collect();
    let dropped = MEASURED - values.len();
    if dropped > MAY_BE_DROPPED {
        return Err(format!(
            "{dropped} of {MEASURED} inputs came into a window that was drawing: nothing was measured"
        ));
    }
    Ok(Run {
        counted: values.len(),
        dropped,
        median: percentile(&values, 0.5),
        ranked: percentile(&values, SHARE),
        worst: values.iter().copied().fold(f64::MIN, f64::max),
    })
}

/// The number the budget is compared with: the middle one of the runs' ranked values. One run
/// of three may be spoiled by a neighbour on a shared machine; two may not.
fn verdict(runs: &[Run]) -> f64 {
    let ranked: Vec<f64> = runs.iter().map(|run| run.ranked).collect();
    percentile(&ranked, 0.5)
}

/// Prints the runs and returns the verdict with whether it is within the budget.
fn judge(what: &str, runs: &[Run]) -> (f64, bool) {
    for (number, run) in runs.iter().enumerate() {
        println!(
            "ui_frame_budget: {what}: run {}: median {:.1} ms, {}% within {:.1} ms, worst {:.1} ms ({} inputs, {} dropped)",
            number + 1,
            run.median,
            SHARE * 100.0,
            run.ranked,
            run.worst,
            run.counted,
            run.dropped
        );
    }
    let value = verdict(runs);
    let within = value <= BUDGET_MS;
    println!(
        "ui_frame_budget: {what}: {value:.1} ms against the budget of {BUDGET_MS} ms: {}",
        if within { "within" } else { "MISSED" }
    );
    (value, within)
}

fn handled_to_next(sample: &Sample) -> f64 {
    sample.next - sample.handled
}

fn repository_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

fn probe_file(name: &str) -> PathBuf {
    repository_root().join("apps/rachi-shell/tests").join(name)
}

fn quickshell_missing() -> bool {
    let present = Command::new("quickshell")
        .arg("--version")
        .output()
        .is_ok_and(|output| output.status.success());
    if !present {
        assert_ne!(
            std::env::var("REQUIRE_QT").as_deref(),
            Ok("1"),
            "REQUIRE_QT=1, a missing Quickshell is a failure"
        );
        eprintln!("frame: SKIPPED, quickshell not found");
    }
    !present
}

/// Quickshell offscreen with the probe; killed when dropped, also on a panic.
struct Headless {
    child: Child,
    lines: Receiver<String>,
    _runtime: tempfile::TempDir,
}

impl Headless {
    fn start(delay: Duration) -> Self {
        let runtime = tempfile::tempdir().unwrap();
        std::fs::set_permissions(runtime.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
        let mut child = Command::new("sh")
            .args(["-c", "exec quickshell --no-color -p \"$1\" 2>&1", "sh"])
            .arg(probe_file("frame-probe.qml"))
            .env_remove("WAYLAND_DISPLAY")
            .env("QT_QPA_PLATFORM", "offscreen")
            .env("XDG_RUNTIME_DIR", runtime.path())
            .env("QS_DISABLE_CRASH_HANDLER", "1")
            .env("RACHI_FRAME_PROBE_GAP_MS", "200")
            .env("RACHI_FRAME_PROBE_DELAY_MS", delay.as_millis().to_string())
            .stdout(Stdio::piped())
            .spawn()
            .expect("quickshell starts");
        let output = child.stdout.take().unwrap();
        let (sender, lines) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                if let Some(report) = line.split("PROBE ").nth(1) {
                    sender.send(report.trim().to_owned()).ok();
                }
            }
        });
        Self {
            child,
            lines,
            _runtime: runtime,
        }
    }

    fn samples(&self, count: usize) -> Vec<Sample> {
        let mut samples = Vec::new();
        while samples.len() < count {
            let line = self
                .lines
                .recv_timeout(Duration::from_secs(30))
                .expect("the probe reported in time");
            samples.extend(parse(&line));
        }
        samples
    }
}

impl Drop for Headless {
    fn drop(&mut self) {
        self.child.kill().ok();
        self.child.wait().ok();
    }
}

/// [`RUNS`] runs of the headless probe, one process after the other.
fn headless_runs(delay: Duration) -> Vec<Run> {
    (0..RUNS)
        .map(|_| {
            let samples = Headless::start(delay).samples(WARM_UP + MEASURED);
            run_of(&samples, handled_to_next).expect("the run measured something")
        })
        .collect()
}

#[test]
fn the_headless_probe_is_within_the_budget() {
    if quickshell_missing() {
        return;
    }
    let (value, within) = judge(
        "headless, handler to the frame after the change (Qt alone, software backend)",
        &headless_runs(Duration::ZERO),
    );
    assert!(within, "{value:.1} ms, the budget is {BUDGET_MS} ms");
}

/// The frame with the change comes 80 ms after the input: the probe must say so and fail.
#[test]
fn a_fake_slow_frame_misses_the_budget() {
    if quickshell_missing() {
        return;
    }
    let slow = Duration::from_millis(80);
    let (value, within) = judge("headless, a fake slow frame", &headless_runs(slow));
    assert!(!within, "a frame {slow:?} late passed with {value} ms");
    assert!(value >= 80.0, "{value} ms is less than the delay itself");
}

fn sample(handled: f64, took: f64, quiet: f64) -> Sample {
    Sample {
        stamp: 0.0,
        handled,
        swapped: handled + took / 2.0,
        next: handled + took,
        quiet,
    }
}

fn samples_taking(took: &[f64]) -> Vec<Sample> {
    took.iter()
        .enumerate()
        .map(|(index, took)| sample(index as f64 * 300.0, *took, 290.0))
        .collect()
}

#[test]
fn a_line_of_the_probe_is_read() {
    let line = "frame sample=3 stamp=1006 handled=1797354648120 swapped=1797354648125 next=1797354648130 quiet=287";
    let read = parse(line).unwrap();
    assert_eq!(read.stamp, 1006.0);
    assert_eq!(read.next - read.handled, 10.0);
    assert_eq!(read.quiet, 287.0);
    assert_eq!(parse("overrun sample=3"), None);
    assert_eq!(parse("frame sample=3 stamp=x"), None);
}

#[test]
fn the_rank_is_the_nearest_one() {
    let values: Vec<f64> = (1..=30).map(f64::from).collect();
    assert_eq!(percentile(&values, 0.9), 27.0);
    assert_eq!(percentile(&values, 0.5), 15.0);
    assert_eq!(percentile(&[7.0], 0.9), 7.0);
}

#[test]
fn the_warm_up_is_not_counted() {
    let mut took = vec![400.0; WARM_UP];
    took.extend(vec![10.0; MEASURED]);
    let run = run_of(&samples_taking(&took), handled_to_next).unwrap();
    assert_eq!((run.counted, run.worst), (MEASURED, 10.0));
}

#[test]
fn three_slow_inputs_of_thirty_are_borne_and_four_are_not() {
    let run = |slow: usize| {
        let mut took = vec![10.0; WARM_UP + MEASURED - slow];
        took.extend(vec![90.0; slow]);
        run_of(&samples_taking(&took), handled_to_next)
            .unwrap()
            .ranked
    };
    assert_eq!(run(3), 10.0);
    assert_eq!(run(4), 90.0);
}

#[test]
fn one_spoiled_run_of_three_is_borne_and_two_are_not() {
    let run = |ranked: f64| Run {
        counted: MEASURED,
        dropped: 0,
        median: ranked,
        ranked,
        worst: ranked,
    };
    assert_eq!(verdict(&[run(12.0), run(200.0), run(14.0)]), 14.0);
    assert_eq!(verdict(&[run(12.0), run(200.0), run(90.0)]), 90.0);
}

#[test]
fn a_window_that_was_drawing_measures_nothing() {
    let mut samples = samples_taking(&vec![10.0; WARM_UP + MEASURED]);
    for sample in samples.iter_mut().skip(WARM_UP).take(MAY_BE_DROPPED) {
        sample.quiet = 20.0;
    }
    let run = run_of(&samples, handled_to_next).unwrap();
    assert_eq!(
        (run.counted, run.dropped),
        (MEASURED - MAY_BE_DROPPED, MAY_BE_DROPPED)
    );
    samples[WARM_UP + MAY_BE_DROPPED].quiet = 20.0;
    assert!(run_of(&samples, handled_to_next).is_err());
    assert!(run_of(&samples[..WARM_UP], handled_to_next).is_err());
}

// ---- the scenario in the session of the live image ----

const LIMIT: Duration = Duration::from_secs(60);
/// Where the scenario lays the probe in the guest: no package has it.
const PROBE_DIRECTORY: &str = "/srv/rachi-frame-probe";
/// The probe, carried by the test binary: a shard of CI has the binary and no working copy it could trust.
const PROBE_FILES: [(&str, &str); 2] = [
    (
        "FrameProbe.qml",
        include_str!("../../../apps/rachi-shell/tests/FrameProbe.qml"),
    ),
    (
        "frame-probe-layer.qml",
        include_str!("../../../apps/rachi-shell/tests/frame-probe-layer.qml"),
    ),
];
const PROBE_NAMESPACE: &str = "rachi-frame-probe";
/// Between two clicks: the window is at rest again long before.
const CLICK_GAP: Duration = Duration::from_millis(300);
/// The time of a Wayland event is 32 bits of milliseconds.
const EVENT_CLOCK: f64 = 4_294_967_296.0;
/// A stamp further than this from the handler is not a stamp of the same clock.
const SAME_CLOCK_MS: f64 = 2_000.0;

/// Wall clock minus the clock the kernel stamps input events with, in milliseconds, as the
/// journal of the guest has both for one entry. The entry's wall clock is taken when it was
/// sent and its other clock when it was received, so the difference comes out too small by
/// the journal's delay, and an input looks that much older: the largest of several entries
/// is the nearest, and what is left of the error counts against the budget, not for it.
fn clock_offset(agent: &mut Agent) -> f64 {
    let entries = ask(
        agent,
        "journalctl -n 50 -o json --output-fields=__REALTIME_TIMESTAMP,__MONOTONIC_TIMESTAMP",
    );
    let micros = |entry: &Value, field: &str| entry[field].as_str()?.parse::<f64>().ok();
    entries
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter_map(|entry| {
            Some(micros(&entry, "__REALTIME_TIMESTAMP")? - micros(&entry, "__MONOTONIC_TIMESTAMP")?)
        })
        .fold(None, |largest: Option<f64>, offset| {
            Some(largest.map_or(offset, |largest| largest.max(offset)))
        })
        .expect("the journal has an entry with both clocks")
        / 1000.0
}

/// How old the event was when the handler ran.
fn delivery(sample: &Sample, offset: f64) -> f64 {
    (sample.handled - offset).rem_euclid(EVENT_CLOCK) - sample.stamp
}

/// One run of the probe in the session: a new Quickshell, the clicks, its lines.
fn run_in_session(
    scenario: &mut Scenario,
    agent: &mut Agent,
    session: &Session,
    number: usize,
) -> (Vec<Sample>, String) {
    let log = format!("/tmp/rachi-frame-probe-{number}.log");
    ask(
        agent,
        &format!(
            "{} QSG_INFO=1 QS_DISABLE_CRASH_HANDLER=1 setsid quickshell --no-color \
             -p {PROBE_DIRECTORY}/frame-probe-layer.qml </dev/null >{log} 2>&1 &",
            session.as_user()
        ),
    );
    let started = Instant::now();
    loop {
        let (_, layers) = in_session(agent, session, "niri msg --json layers", LIMIT);
        if layers.contains(PROBE_NAMESPACE) {
            break;
        }
        assert!(
            started.elapsed() < LIMIT,
            "the probe has no surface:\n{layers}\n{}",
            ask(agent, &format!("tail -n 30 {log}"))
        );
        sleep(Duration::from_millis(500));
    }
    sleep(Duration::from_secs(1));
    for _ in 0..WARM_UP + MEASURED {
        scenario.vm.click().expect("the pointer is clicked");
        sleep(CLICK_GAP);
    }
    sleep(Duration::from_secs(1));
    let said = ask(agent, &format!("cat {log}"));
    ask(
        agent,
        &format!("pkill -u {SESSION_USER} -f {PROBE_DIRECTORY}/frame-probe-layer.qml; sleep 1"),
    );
    let samples = said
        .lines()
        .filter_map(|line| parse(line.split("PROBE ").nth(1)?.trim()))
        .collect();
    (samples, said)
}

/// What draws the probe: the line Qt prints about its renderer.
fn renderer_of(log: &str) -> String {
    log.lines()
        .find(|line| line.to_ascii_uppercase().contains("RENDERER"))
        .unwrap_or("Qt named no GL renderer")
        .trim()
        .to_owned()
}

/// [`RUNS`] runs in the session as it is now, judged; panics when the budget is missed.
fn measure(scenario: &mut Scenario, agent: &mut Agent, session: &Session, what: &str) {
    let offset = clock_offset(agent);
    let mut whole = Vec::new();
    let mut parts = Vec::new();
    for number in 1..=RUNS {
        let (samples, said) = run_in_session(scenario, agent, session, number);
        let renderer = renderer_of(&said);
        println!(
            "ui_frame_budget: {what}: run {number}: {} inputs; {renderer}",
            samples.len()
        );
        assert!(
            renderer.to_ascii_lowercase().contains("llvmpipe")
                || std::env::var_os("VMTEST_FRAME_ANY_RENDERER").is_some(),
            "the probe is not drawn by llvmpipe, so this run says nothing about the budget of CI \
             (VMTEST_FRAME_ANY_RENDERER=1 measures all the same): {renderer}\n{said}"
        );
        if let Some(strange) = samples
            .iter()
            .map(|sample| delivery(sample, offset))
            .find(|age| !(-2.0..SAME_CLOCK_MS).contains(age))
        {
            panic!(
                "an event {strange:.1} ms old: its stamp is not of the clock the journal has\n{said}"
            );
        }
        let run = |interval: &dyn Fn(&Sample) -> f64| {
            run_of(&samples, interval).unwrap_or_else(|cause| panic!("{what}: {cause}\n{said}"))
        };
        parts.push([
            run(&|sample| delivery(sample, offset)).median,
            run(&|sample| sample.swapped - sample.handled).median,
            run(&|sample| sample.next - sample.swapped).median,
        ]);
        whole.push(run(&|sample| {
            delivery(sample, offset) + sample.next - sample.handled
        }));
    }
    for (number, [delivered, drawn, taken]) in parts.iter().enumerate() {
        println!(
            "ui_frame_budget: {what}: run {}: medians of the parts: event to handler {delivered:.1} ms, \
             handler to the committed frame {drawn:.1} ms, from there to the next committed frame {taken:.1} ms",
            number + 1
        );
    }
    let (value, within) = judge(
        &format!("{what}, kernel's event to the frame after the change"),
        &whole,
    );
    assert!(
        within,
        "{what}: {value:.1} ms, the budget is {BUDGET_MS} ms"
    );
}

/// The session without a shell first (what niri, Qt and llvmpipe cost alone), then with
/// `shell.rachi` enabled and its surface on the output. Only `rachi` is on the axis: the state
/// `none` is the first half of the same machine, and a machine of its own would repeat it.
#[vmtest(shell = [rachi])]
fn ui_frame_budget(kind: ShellKind) {
    let name = format!("shell_{kind}_ui_frame_budget");
    let (mut scenario, mut agent) = live_machine_of(&name, |spec| {
        // The compositor needs a 3D card to draw on; the disk is not used.
        spec.accelerated_3d = true;
        spec.disk_gb = 1;
    });
    let session = wait_for_session(&mut agent);
    ask(&mut agent, &format!("mkdir -p {PROBE_DIRECTORY}"));
    for (name, text) in PROBE_FILES {
        agent
            .write_file(&format!("{PROBE_DIRECTORY}/{name}"), text.as_bytes(), 0o644)
            .expect("the probe is laid into the guest");
    }
    let (code, said) = in_session(
        &mut agent,
        &session,
        "rachi ui effects --set none --json",
        LIMIT,
    );
    assert_eq!(code, Some(0), "the effect level was not set:\n{said}");
    let (_, level) = in_session(
        &mut agent,
        &session,
        "rachi ui effects --json 2>/dev/null",
        LIMIT,
    );
    println!("== rachi ui effects\n{level}");
    let level: Value = serde_json::from_str(&level).expect("`rachi ui effects` answers with JSON");
    let effective = level
        .pointer("/data/effective/level")
        .or(level.pointer("/effective/level"));
    assert_eq!(
        effective,
        Some(&Value::from("none")),
        "the effect level in force is not none"
    );

    measure(&mut scenario, &mut agent, &session, "no shell");
    let module = kind.module().expect("the scenario runs with a shell");
    enable_shell(&mut agent, &session, module);
    let started = Instant::now();
    while !in_session(&mut agent, &session, "niri msg --json layers", LIMIT)
        .1
        .contains("\"rachi-shell\"")
    {
        assert!(started.elapsed() < LIMIT, "the shell has no surface");
        sleep(Duration::from_millis(500));
    }
    measure(&mut scenario, &mut agent, &session, "shell = rachi");

    println!(
        "ui_frame_budget: NOT RUN: cold start of rachi-hub within 800 ms (rachi-hub does not exist); \
         this half of the scenario has no result"
    );
    let (code, said) = shell(
        &mut agent,
        &format!("pgrep -u {SESSION_USER} -x niri"),
        LIMIT,
    );
    assert_eq!(code, Some(0), "niri did not stay up: {said}");
    power_off(&mut scenario, agent);
}
