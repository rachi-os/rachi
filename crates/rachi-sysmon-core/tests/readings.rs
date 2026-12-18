//! The readings over fixed text of the kernel's files: no test reads the machine it runs on.

use std::time::Duration;

use rachi_sysmon_core::{
    Counters, CpuTimes, Memory, Rate, Reading, Sensor, Traffic, load_between, millidegrees,
    rate_between, temperature_of,
};
use serde_json::json;

const STAT_EARLIER: &str = include_str!("fixtures/stat-earlier");
const STAT_LATER: &str = include_str!("fixtures/stat-later");
const MEMINFO: &str = include_str!("fixtures/meminfo");
const NET_EARLIER: &str = include_str!("fixtures/net-dev-earlier");
const NET_LATER: &str = include_str!("fixtures/net-dev-later");

const KIBIBYTE: u64 = 1024;

fn devices(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

fn chip(name: &str, millidegrees: i64) -> Sensor {
    Sensor {
        name: name.to_owned(),
        millidegrees,
    }
}

#[test]
fn the_processor_line_is_summed_and_idle_and_waiting_are_not_busy() {
    let times = CpuTimes::parse(STAT_EARLIER).unwrap();
    assert_eq!(times.total, 9800);
    assert_eq!(times.busy, 1500);
}

#[test]
fn a_stat_without_the_processor_line_gives_nothing() {
    assert_eq!(CpuTimes::parse("cpu0 1 2 3 4\nintr 5\n"), None);
    assert_eq!(CpuTimes::parse("cpu  1 two 3 4\n"), None);
    assert_eq!(CpuTimes::parse("cpu  1 2 3\n"), None);
    assert_eq!(CpuTimes::parse(""), None);
}

#[test]
fn the_load_is_the_busy_share_between_two_readings() {
    let earlier = CpuTimes::parse(STAT_EARLIER).unwrap();
    let later = CpuTimes::parse(STAT_LATER).unwrap();
    assert_eq!(load_between(earlier, later), Some(12.2));
}

#[test]
fn a_clock_that_did_not_move_or_went_back_gives_no_load() {
    let earlier = CpuTimes::parse(STAT_EARLIER).unwrap();
    let later = CpuTimes::parse(STAT_LATER).unwrap();
    assert_eq!(load_between(earlier, earlier), None);
    assert_eq!(load_between(later, earlier), None);
}

#[test]
fn the_load_stays_between_nothing_and_everything() {
    let earlier = CpuTimes {
        busy: 10,
        total: 100,
    };
    let all = CpuTimes {
        busy: 110,
        total: 200,
    };
    let none = CpuTimes {
        busy: 10,
        total: 200,
    };
    let backwards = CpuTimes {
        busy: 5,
        total: 200,
    };
    assert_eq!(load_between(earlier, all), Some(100.0));
    assert_eq!(load_between(earlier, none), Some(0.0));
    assert_eq!(load_between(earlier, backwards), Some(0.0));
}

#[test]
fn the_memory_in_use_is_the_total_without_what_is_available() {
    let memory = Memory::parse(MEMINFO).unwrap();
    assert_eq!(memory.total, 32_768_000 * KIBIBYTE);
    assert_eq!(memory.used, 9_830_400 * KIBIBYTE);
}

#[test]
fn a_meminfo_without_either_line_gives_nothing() {
    assert_eq!(Memory::parse("MemTotal: 100 kB\nMemFree: 10 kB\n"), None);
    assert_eq!(Memory::parse("MemAvailable: 10 kB\n"), None);
    assert_eq!(
        Memory::parse("MemTotal: many kB\nMemAvailable: 10 kB\n"),
        None
    );
    assert_eq!(Memory::parse("MemTotal: 0 kB\nMemAvailable: 0 kB\n"), None);
}

#[test]
fn more_available_than_there_is_counts_as_nothing_used() {
    let memory = Memory::parse("MemTotal: 100 kB\nMemAvailable: 150 kB\n").unwrap();
    assert_eq!(memory.used, 0);
}

#[test]
fn the_sensor_of_the_processor_is_taken_by_its_name() {
    let chips = [
        chip("nvme", 61_000),
        chip("k10temp", 47_250),
        chip("iwlwifi_1", 52_000),
    ];
    assert_eq!(temperature_of(&chips, &[70_000]), Some(47.3));
    assert_eq!(temperature_of(&[chip("coretemp", 39_000)], &[]), Some(39.0));
}

#[test]
fn without_a_known_sensor_the_hottest_zone_is_the_temperature() {
    let chips = [chip("nvme", 61_000)];
    assert_eq!(
        temperature_of(&chips, &[38_000, 44_500, 27_800]),
        Some(44.5)
    );
}

#[test]
fn without_a_sensor_and_a_zone_there_is_no_temperature() {
    assert_eq!(temperature_of(&[chip("nvme", 61_000)], &[]), None);
    assert_eq!(temperature_of(&[], &[]), None);
}

#[test]
fn a_sensor_file_holds_one_whole_number() {
    assert_eq!(millidegrees("47250\n"), Some(47_250));
    assert_eq!(millidegrees("-3000\n"), Some(-3_000));
    assert_eq!(millidegrees("warm\n"), None);
    assert_eq!(millidegrees(""), None);
}

#[test]
fn the_traffic_counts_only_the_named_devices() {
    let traffic = Traffic::parse(NET_EARLIER, Some(&devices(&["wlan0", "eth0"]))).unwrap();
    assert_eq!(traffic.received, 100_000_000);
    assert_eq!(traffic.sent, 20_000_000);
}

#[test]
fn without_a_list_of_devices_everything_but_the_loopback_counts() {
    let traffic = Traffic::parse(NET_EARLIER, None).unwrap();
    assert_eq!(traffic.received, 107_000_000);
    assert_eq!(traffic.sent, 29_000_000);
}

#[test]
fn a_table_that_does_not_read_gives_no_traffic() {
    assert_eq!(Traffic::parse("", None), None);
    assert_eq!(Traffic::parse("wlan0: 1 2 3\n", None), None);
    assert_eq!(
        Traffic::parse("wlan0: a b c d e f g h i j k l m n o p\n", None),
        None
    );
}

#[test]
fn a_machine_without_a_device_has_no_traffic_and_no_rate_but_reads() {
    let traffic = Traffic::parse(NET_EARLIER, Some(&[])).unwrap();
    assert_eq!((traffic.received, traffic.sent), (0, 0));
}

#[test]
fn the_rate_is_the_bytes_of_a_second() {
    let names = devices(&["wlan0", "eth0"]);
    let earlier = Traffic::parse(NET_EARLIER, Some(&names)).unwrap();
    let later = Traffic::parse(NET_LATER, Some(&names)).unwrap();
    assert_eq!(
        rate_between(earlier, later, Duration::from_secs(2)),
        Some(Rate {
            down: 2_000_000,
            up: 250_000
        })
    );
    assert_eq!(
        rate_between(earlier, later, Duration::from_millis(250)),
        Some(Rate {
            down: 16_000_000,
            up: 2_000_000
        })
    );
}

#[test]
fn a_counter_that_went_back_is_no_traffic_and_no_time_is_no_rate() {
    let earlier = Traffic {
        received: 500,
        sent: 500,
    };
    let later = Traffic {
        received: 100,
        sent: 900,
    };
    assert_eq!(
        rate_between(earlier, later, Duration::from_secs(1)),
        Some(Rate { down: 0, up: 400 })
    );
    assert_eq!(rate_between(earlier, later, Duration::ZERO), None);
}

#[test]
fn a_reading_is_what_two_counts_and_the_present_say() {
    let names = devices(&["wlan0"]);
    let earlier = Counters::parse(STAT_EARLIER, NET_EARLIER, Some(&names));
    let later = Counters::parse(STAT_LATER, NET_LATER, Some(&names));
    let reading = Reading::between(
        &earlier,
        &later,
        Duration::from_secs(1),
        Memory::parse(MEMINFO),
        temperature_of(&[chip("coretemp", 47_000)], &[]),
    );
    assert_eq!(
        serde_json::to_value(reading).unwrap(),
        json!({
            "load": 12.2,
            "memory": {"used": 10_066_329_600_u64, "total": 33_554_432_000_u64},
            "temperature": 47.0,
            "network": {"down": 4_000_000, "up": 500_000},
        })
    );
}

#[test]
fn what_cannot_be_read_is_null_and_the_rest_is_there() {
    let earlier = Counters::parse("", "", None);
    let later = Counters::parse(STAT_LATER, "", None);
    let reading = Reading::between(&earlier, &later, Duration::from_secs(1), None, None);
    assert_eq!(
        serde_json::to_value(reading).unwrap(),
        json!({"load": null, "memory": null, "temperature": null, "network": null})
    );
}

#[test]
fn a_reading_says_itself_in_one_line_of_text() {
    let reading = Reading {
        load: Some(12.2),
        memory: Some(Memory {
            used: 10_066_329_600,
            total: 33_554_432_000,
        }),
        temperature: None,
        network: Some(Rate {
            down: 4_000_000,
            up: 500_000,
        }),
    };
    assert_eq!(
        reading.to_string(),
        "load 12.2% memory 10066329600/33554432000 B temperature - network down 4000000 B/s up 500000 B/s"
    );
}
