//! `rachi sys watch`: the load, the memory, the temperature and the network rate of the machine, a line
//! each interval (05.12).
//!
//! No daemon counts these (ADR-0065). The shell starts this command when the section "system" of its island
//! opens and stops it when the section closes; a person can run it in a terminal. It reads the kernel's files
//! (their places come from `rachi-paths`), hands the text to `rachi-sysmon-core` and prints. It changes
//! nothing. It runs while somebody reads it: a write into a closed pipe ends it with code 0.

use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use clap::{Args, Subcommand};
use rachi_agent::{AgentError, ExitCode, output_schema};
use rachi_paths::SystemPaths;
use rachi_sysmon_core::{Counters, Memory, Reading, Sensor, millidegrees, temperature_of};
use serde_json::{Value, json};

use crate::Environment;

/// The first line comes this soon, so the reader does not wait a whole interval for it.
const FIRST_INTERVAL: Duration = Duration::from_millis(250);
const THERMAL_ZONE: &str = "thermal_zone";

#[derive(Subcommand)]
pub enum Command {
    /// Print the readings, a line each interval, while somebody reads them
    Watch(Watch),
}

#[derive(Args)]
pub struct Watch {
    /// Milliseconds between two lines
    #[arg(long, value_name = "MS", default_value_t = 1000, value_parser = clap::value_parser!(u64).range(10..=60_000))]
    interval_ms: u64,
    /// Stop after this many lines; without it the command runs while its reader is there
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u64).range(1..))]
    count: Option<u64>,
}

pub fn run(command: &Command, environment: &Environment, json: bool) -> ExitCode {
    match command {
        Command::Watch(arguments) => watch(arguments, &environment.system, json),
    }
}

/// What a line of `watch` is.
pub fn schema() -> Result<Value, AgentError> {
    Ok(json!({
        "commands": {
            "watch": output_schema::<Reading>(),
        },
    }))
}

fn watch(arguments: &Watch, system: &SystemPaths, json: bool) -> ExitCode {
    let interval = Duration::from_millis(arguments.interval_ms);
    let mut pause = interval.min(FIRST_INTERVAL);
    let mut earlier = (counters(system), Instant::now());
    let mut printed = 0;
    while arguments.count.is_none_or(|count| printed < count) {
        thread::sleep(pause);
        pause = interval;
        let later = (counters(system), Instant::now());
        let reading = Reading::between(
            &earlier.0,
            &later.0,
            later.1.duration_since(earlier.1),
            Memory::parse(&text(&system.memory_info())),
            temperature(system),
        );
        if !print(&reading, json) {
            break;
        }
        earlier = later;
        printed += 1;
    }
    ExitCode::Ok
}

/// False when nobody reads any more.
fn print(reading: &Reading, json: bool) -> bool {
    let line = if json {
        serde_json::to_string(reading).unwrap_or_else(|_| String::from("null"))
    } else {
        reading.to_string()
    };
    let mut stdout = io::stdout().lock();
    writeln!(stdout, "{line}")
        .and_then(|()| stdout.flush())
        .is_ok()
}

/// A file that cannot be read is an empty text: its reading is absent, the rest is there.
fn text(file: &Path) -> String {
    fs::read_to_string(file).unwrap_or_default()
}

/// The names of the entries of `directory`, sorted; none when it cannot be listed.
fn entries(directory: &Path) -> Option<Vec<String>> {
    let mut names = fs::read_dir(directory)
        .ok()?
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect::<Vec<String>>();
    names.sort();
    Some(names)
}

fn counters(system: &SystemPaths) -> Counters {
    let devices = entries(&system.network_interfaces_dir()).map(|names| {
        names
            .into_iter()
            .filter(|name| system.network_device(name).exists())
            .collect::<Vec<String>>()
    });
    Counters::parse(
        &text(&system.processor_times()),
        &text(&system.network_counters()),
        devices.as_deref(),
    )
}

fn temperature(system: &SystemPaths) -> Option<f64> {
    let chips = entries(&system.hardware_monitors_dir())
        .unwrap_or_default()
        .iter()
        .filter_map(|monitor| {
            Some(Sensor {
                name: text(&system.hardware_monitor_name(monitor))
                    .trim()
                    .to_owned(),
                millidegrees: millidegrees(&text(&system.hardware_monitor_temperature(monitor)))?,
            })
        })
        .collect::<Vec<Sensor>>();
    let zones = entries(&system.thermal_dir())
        .unwrap_or_default()
        .iter()
        .filter(|entry| entry.starts_with(THERMAL_ZONE))
        .filter_map(|zone| millidegrees(&text(&system.thermal_zone_temperature(zone))))
        .collect::<Vec<i64>>();
    temperature_of(&chips, &zones)
}
