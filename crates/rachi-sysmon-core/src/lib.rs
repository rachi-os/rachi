//! The readings of the machine the shell shows (05.12): the load of the processor, the memory in use, the
//! temperature and the rate of the network.
//!
//! Every function works on text it is given: the text of `proc/stat`, `proc/meminfo`, `proc/net/dev` and of
//! the sensor files. Nothing here opens a file or knows a path; the caller reads the files (their places come
//! from `rachi-paths`) and keeps the time. No daemon is behind this (ADR-0065): `rachi sys watch` is the one
//! caller, and it runs only while somebody reads it.

use std::fmt;
use std::time::Duration;

use schemars::JsonSchema;
use serde::Serialize;

const KIBIBYTE: u64 = 1024;

/// The columns of the processor line that are time: user, nice, system, idle, iowait, irq, softirq, steal.
/// The two after them (guest) are already inside user and nice.
const TIME_COLUMNS: usize = 8;
const IDLE_COLUMN: usize = 3;
const WAITING_COLUMN: usize = 4;

/// The column of the sent bytes in a line of `proc/net/dev`; the received bytes are the first.
const SENT_COLUMN: usize = 8;
const LOOPBACK: &str = "lo";

/// The chips that measure the processor itself, by the name the kernel gives them.
const PROCESSOR_CHIPS: [&str; 4] = ["coretemp", "k10temp", "zenpower", "cpu_thermal"];

/// The time of all processors since the start, in the kernel's ticks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CpuTimes {
    /// Everything but idling and waiting for a disk.
    pub busy: u64,
    pub total: u64,
}

impl CpuTimes {
    /// Reads the line `cpu` of `proc/stat`. No such line, or one that is not numbers, gives nothing.
    pub fn parse(stat: &str) -> Option<Self> {
        let line = stat
            .lines()
            .find(|line| line.split_whitespace().next() == Some("cpu"))?;
        let columns = line
            .split_whitespace()
            .skip(1)
            .take(TIME_COLUMNS)
            .map(|column| column.parse::<u64>().ok())
            .collect::<Option<Vec<u64>>>()?;
        let idle = *columns.get(IDLE_COLUMN)?;
        let waiting = columns.get(WAITING_COLUMN).copied().unwrap_or(0);
        let total = columns.iter().sum::<u64>();
        Some(Self {
            busy: total.saturating_sub(idle).saturating_sub(waiting),
            total,
        })
    }
}

/// The busy share of the time between two readings, in percent with one decimal. A clock that did not move
/// gives nothing.
pub fn load_between(earlier: CpuTimes, later: CpuTimes) -> Option<f64> {
    let total = later
        .total
        .checked_sub(earlier.total)
        .filter(|total| *total > 0)?;
    let busy = later.busy.saturating_sub(earlier.busy).min(total);
    Some(tenths(busy as f64 * 100.0 / total as f64))
}

/// The memory of the machine, in bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Memory {
    /// The total without what a new program could still get.
    pub used: u64,
    pub total: u64,
}

impl Memory {
    /// Reads `MemTotal` and `MemAvailable` of `proc/meminfo`.
    pub fn parse(meminfo: &str) -> Option<Self> {
        let total = kibibytes_of(meminfo, "MemTotal:").filter(|total| *total > 0)?;
        let available = kibibytes_of(meminfo, "MemAvailable:")?;
        Some(Self {
            used: total.saturating_sub(available) * KIBIBYTE,
            total: total * KIBIBYTE,
        })
    }
}

fn kibibytes_of(meminfo: &str, label: &str) -> Option<u64> {
    meminfo.lines().find_map(|line| {
        let mut words = line.split_whitespace();
        (words.next() == Some(label)).then(|| words.next()?.parse().ok())?
    })
}

/// What a chip of `hwmon` measures first: its name and the reading in thousandths of a degree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sensor {
    pub name: String,
    pub millidegrees: i64,
}

/// The content of a sensor file: one whole number of thousandths of a degree.
pub fn millidegrees(text: &str) -> Option<i64> {
    text.trim().parse().ok()
}

/// The temperature of the processor in degrees with one decimal: the chip that measures the processor, by
/// its name; without one the hottest thermal zone; without a zone nothing.
pub fn temperature_of(chips: &[Sensor], zones: &[i64]) -> Option<f64> {
    chips
        .iter()
        .find(|chip| PROCESSOR_CHIPS.contains(&chip.name.as_str()))
        .map(|chip| chip.millidegrees)
        .or_else(|| zones.iter().copied().max())
        .map(|reading| tenths(reading as f64 / 1000.0))
}

/// The bytes the network devices moved since the start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Traffic {
    pub received: u64,
    pub sent: u64,
}

impl Traffic {
    /// Sums the lines of `proc/net/dev`. With `devices` only the interfaces named there count: bridges and
    /// tunnels carry what a device already carried. Without the list everything but the loopback counts. A
    /// table without a line, or with a line that does not read, gives nothing.
    pub fn parse(net_dev: &str, devices: Option<&[String]>) -> Option<Self> {
        let lines = net_dev
            .lines()
            .filter_map(|line| line.split_once(':'))
            .map(|(name, counters)| Some((name.trim(), bytes_of(counters)?)))
            .collect::<Option<Vec<_>>>()?;
        if lines.is_empty() {
            return None;
        }
        let counted = lines.iter().filter(|(name, _)| match devices {
            Some(names) => names.iter().any(|device| device == name),
            None => *name != LOOPBACK,
        });
        Some(counted.fold(
            Self {
                received: 0,
                sent: 0,
            },
            |sum, (_, (received, sent))| Self {
                received: sum.received.saturating_add(*received),
                sent: sum.sent.saturating_add(*sent),
            },
        ))
    }
}

fn bytes_of(counters: &str) -> Option<(u64, u64)> {
    let mut columns = counters.split_whitespace();
    let received = columns.next()?.parse().ok()?;
    let sent = columns.nth(SENT_COLUMN - 1)?.parse().ok()?;
    Some((received, sent))
}

/// The bytes of one second, each way.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Rate {
    pub down: u64,
    pub up: u64,
}

/// The rate between two readings `elapsed` apart. A counter that went back (the interface was made anew)
/// counts as no traffic; no time gives nothing.
pub fn rate_between(earlier: Traffic, later: Traffic, elapsed: Duration) -> Option<Rate> {
    let seconds = elapsed.as_secs_f64();
    if seconds <= 0.0 {
        return None;
    }
    let per_second = |before: u64, after: u64| {
        let bytes = after.saturating_sub(before) as f64 / seconds;
        bytes.round() as u64
    };
    Some(Rate {
        down: per_second(earlier.received, later.received),
        up: per_second(earlier.sent, later.sent),
    })
}

/// What is counted since the start and therefore needs two readings to say anything.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Counters {
    pub cpu: Option<CpuTimes>,
    pub traffic: Option<Traffic>,
}

impl Counters {
    /// Reads the text of `proc/stat` and of `proc/net/dev`; see [`Traffic::parse`] for `devices`.
    pub fn parse(stat: &str, net_dev: &str, devices: Option<&[String]>) -> Self {
        Self {
            cpu: CpuTimes::parse(stat),
            traffic: Traffic::parse(net_dev, devices),
        }
    }
}

/// One line of `rachi sys watch`. What could not be read is `null`; the rest is there.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, JsonSchema)]
pub struct Reading {
    /// The busy share of the processors, 0 to 100.
    pub load: Option<f64>,
    pub memory: Option<Memory>,
    /// Degrees Celsius.
    pub temperature: Option<f64>,
    pub network: Option<Rate>,
}

impl Reading {
    /// The reading at `later`, `elapsed` after `earlier`.
    pub fn between(
        earlier: &Counters,
        later: &Counters,
        elapsed: Duration,
        memory: Option<Memory>,
        temperature: Option<f64>,
    ) -> Self {
        Self {
            load: earlier
                .cpu
                .zip(later.cpu)
                .and_then(|(before, after)| load_between(before, after)),
            memory,
            temperature,
            network: earlier
                .traffic
                .zip(later.traffic)
                .and_then(|(before, after)| rate_between(before, after, elapsed)),
        }
    }
}

impl fmt::Display for Reading {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let absent = || "-".to_owned();
        let load = self.load.map_or_else(absent, |load| format!("{load}%"));
        let memory = self.memory.map_or_else(absent, |memory| {
            format!("{}/{} B", memory.used, memory.total)
        });
        let temperature = self
            .temperature
            .map_or_else(absent, |degrees| format!("{degrees} C"));
        let network = self.network.map_or_else(absent, |rate| {
            format!("down {} B/s up {} B/s", rate.down, rate.up)
        });
        write!(
            formatter,
            "load {load} memory {memory} temperature {temperature} network {network}"
        )
    }
}

fn tenths(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}
