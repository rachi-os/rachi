# rachi-sysmon-core

The readings of the machine the shell shows in the section "system" of its island: the load of the
processors, the memory in use, the temperature and the rate of the network.

It is a library of pure functions over text. The caller reads the kernel's files and hands their text in;
nothing here opens a file, knows a path or keeps a clock. No daemon is behind it: the one caller is
[`rachi sys watch`](../../tools/rachi/README.md), which the shell runs only while the section is open, so
nothing counts while nobody looks.

## What is read

| Reading | Text it is counted from | How |
|---|---|---|
| `load`, percent with one decimal | the line `cpu` of `proc/stat`, twice | the busy share of the time between the two readings; idling and waiting for a disk are not busy; the guest columns are left out, they are already in the user time |
| `memory`, bytes | `proc/meminfo` | `used` is `MemTotal` without `MemAvailable`; `total` is `MemTotal` |
| `temperature`, degrees Celsius with one decimal | the name and the first temperature of every `hwmon` chip; the temperature of every thermal zone | the chip that measures the processor, by its name (`coretemp`, `k10temp`, `zenpower`, `cpu_thermal`); without one the hottest thermal zone; without a zone nothing |
| `network`, bytes a second | `proc/net/dev`, twice, and the names of the interfaces that are devices | received (`down`) and sent (`up`) between the two readings; with the list of devices only they count, since a bridge or a tunnel carries what a device already carried; without the list everything but `lo` |

A counter that went back (an interface made anew) counts as no traffic. A text that does not read gives no
reading: that part of the line is `null` and the rest is there.

## Interface

- `CpuTimes::parse(stat)`, `load_between(earlier, later)`.
- `Memory::parse(meminfo)`.
- `Sensor { name, millidegrees }`, `millidegrees(text)`, `temperature_of(chips, zones)`.
- `Traffic::parse(net_dev, devices)`, `rate_between(earlier, later, elapsed)` gives `Rate { down, up }`.
- `Counters::parse(stat, net_dev, devices)`: what needs two readings.
- `Reading::between(earlier, later, elapsed, memory, temperature)`: one line of `rachi sys watch`. It
  serialises to `{load, memory: {used, total}, temperature, network: {down, up}}` and has a JSON Schema
  (`rachi schema sys`); `Display` is the line a person reads.

## Tests

`cargo nextest run -p rachi-sysmon-core`: fixed text in `tests/fixtures` (two readings of `proc/stat` and of
`proc/net/dev`, one `proc/meminfo`). No test reads the machine it runs on.
