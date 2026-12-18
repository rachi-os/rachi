import QtQml
import Quickshell.Io
import Rachi.Shell.Bar

// The readings of the machine for the section "system" (05.12). No daemon counts them (ADR-0065): `command`
// (`rachi sys watch --json`) prints a line a second, and it runs only while a section watches (`wanted` of
// `SystemReadings`). With the last watcher gone the command is stopped, so at rest the shell runs nothing
// and keeps no timer for this. This file reads no file and holds no path. A command that cannot be started
// or ends by itself leaves the readings unknown until the section is opened again.
SystemReadings {
    id: source

    property var command: ["rachi", "sys", "watch", "--json"]

    property Process runner: Process {
        command: source.command
        running: source.wanted
        stdout: SplitParser {
            onRead: line => source.take(line)
        }
    }
}
