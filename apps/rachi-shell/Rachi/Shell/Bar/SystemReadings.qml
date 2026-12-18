import QtQml

// The readings of the machine the section "system" shows (05.12): the load of the processors in percent, the
// memory in bytes, the temperature in degrees Celsius, the network in bytes a second, each null when it is
// not known. They come as lines of `rachi sys watch --json` (`take`); this object starts nothing and reads
// no file. `watchers` counts the sections that show the readings now: whoever feeds the lines runs only
// while `wanted`, and when nobody watches the readings are forgotten, so the next opening does not show old
// numbers. `known` turns true with the first line.
QtObject {
    id: readings

    property bool available: true
    property int watchers: 0
    readonly property bool wanted: watchers > 0
    property bool known: false
    property var load: null
    property var memoryUsed: null
    property var memoryTotal: null
    property var temperature: null
    property var down: null
    property var up: null

    function number(value) {
        return typeof value === "number" && Number.isFinite(value) ? value : null
    }

    function count(value) {
        return number(value) !== null && value >= 0 ? value : null
    }

    function part(value) {
        return value !== null && typeof value === "object" ? value : ({})
    }

    function show(reading) {
        readings.load = count(reading.load)
        readings.memoryUsed = count(part(reading.memory).used)
        readings.memoryTotal = count(part(reading.memory).total)
        readings.temperature = number(reading.temperature)
        readings.down = count(part(reading.network).down)
        readings.up = count(part(reading.network).up)
        readings.known = true
    }

    // A line that is not a reading (not JSON, not an object) changes nothing.
    function take(line) {
        let reading = null
        try {
            reading = JSON.parse(line)
        } catch (cause) {
            return
        }
        if (reading !== null && typeof reading === "object" && !Array.isArray(reading))
            show(reading)
    }

    function forget() {
        show({})
        readings.known = false
    }

    onWantedChanged: if (!wanted) forget()
}
