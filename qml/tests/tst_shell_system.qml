import QtQuick
import QtTest
import Rachi.Ui
import "../../apps/rachi-shell/Rachi/Shell/Bar" as ShellBar

// The section "system" of the end island (D-007, 05.12): four cards over the readings of the machine, which
// come as lines of `rachi sys watch --json`. `SystemReadings` is what holds them: it takes a line, counts
// who watches and forgets the readings when nobody does. Nothing is started here: the process that prints
// the lines belongs to the source of the shell and is proved by the shell test.
TestCase {
    id: runner
    name: "shell_system"
    when: windowShown
    visible: true
    width: 400
    height: 500

    ThemeFixture { id: theme }

    property var english: ({})
    property var russian: ({})

    function catalog(language) {
        const text = theme.readText(Qt.resolvedUrl("../../apps/rachi-shell/i18n/" + language + "/shell.ftl"))
        const messages = {}
        for (const line of text.split("\n")) {
            const found = /^([a-z0-9-]+) = (.+)$/.exec(line)
            if (found)
                messages[found[1]] = found[2]
        }
        return messages
    }

    function initTestCase() {
        english = catalog("en")
        russian = catalog("ru")
    }

    readonly property string line: '{"load":12.4,"memory":{"used":10093173760,"total":33554432000},"temperature":47.3,"network":{"down":2000000,"up":202010}}'

    ShellBar.SystemReadings { id: readings }
    QtObject {
        id: all
        property var system: readings
    }

    ShellBar.SystemSection {
        id: section
        width: 352
        sources: all
    }

    ShellBar.ShellSections { id: sections; sources: all }

    Component {
        id: another
        ShellBar.SystemSection { width: 352 }
    }

    function init() {
        theme.load("dark", "none")
        I18n.plurals = ({})
        I18n.catalog = english
        I18n.language = "en"
        section.sources = all
        readings.forget()
        readings.take(line)
        // A grid lays its children out before the next frame, not at once.
        wait(20)
    }

    function cards() {
        const found = []
        const each = findChild(section, "cards")
        for (let index = 0; index < each.count; index++)
            found.push(each.itemAt(index))
        return found
    }

    function values() {
        return cards().map(card => findChild(card, "value").text)
    }

    function test_the_shell_registers_it_in_the_end_island() {
        verify(sections.has("system"))
        compare(sections.entries.system.home, "end")
        compare(sections.entries.system.name, "System")
        compare(sections.entries.system.icon, "gauge")
        compare(sections.firstOf.end, "controls", "the controls stay the first of the end island")
        compare(sections.order, ["controls", "volume", "music", "timer", "agents", "system", "notifications", "alert", "toasts"], "the others keep their order")
    }

    function test_a_line_of_the_command_is_taken() {
        compare(readings.known, true)
        compare(readings.load, 12.4)
        compare(readings.memoryUsed, 10093173760)
        compare(readings.memoryTotal, 33554432000)
        compare(readings.temperature, 47.3)
        compare(readings.down, 2000000)
        compare(readings.up, 202010)
    }

    function test_what_the_line_does_not_say_is_null() {
        readings.take('{"load":null,"memory":null,"temperature":null,"network":null}')
        compare(readings.known, true)
        compare(readings.load, null)
        compare(readings.memoryUsed, null)
        compare(readings.memoryTotal, null)
        compare(readings.temperature, null)
        compare(readings.down, null)
        compare(readings.up, null)
        readings.take('{"load":"busy","memory":{"used":-5,"total":"all"},"network":7}')
        compare(readings.load, null, "a value of another kind is no reading")
        compare(readings.memoryUsed, null)
        compare(readings.memoryTotal, null)
        compare(readings.down, null)
    }

    function test_a_line_that_is_not_a_reading_changes_nothing() {
        for (const text of ["", "not json", "[1,2]", "12", "null", '{"load":'])
            readings.take(text)
        compare(readings.load, 12.4)
        compare(readings.memoryUsed, 10093173760)
    }

    function test_the_section_is_counted_while_it_is_there() {
        compare(readings.watchers, 1, "the section of this test")
        compare(readings.wanted, true)
        const second = createTemporaryObject(another, runner, { sources: all })
        compare(readings.watchers, 2)
        second.destroy()
        tryCompare(readings, "watchers", 1)
        section.sources = null
        compare(readings.watchers, 0)
        compare(readings.wanted, false)
    }

    function test_the_readings_are_forgotten_when_nobody_watches() {
        section.sources = null
        compare(readings.known, false)
        compare(readings.load, null)
        compare(readings.memoryUsed, null)
        compare(readings.temperature, null)
        compare(readings.down, null)
        section.sources = all
        wait(20)
        compare(values(), ["—", "—", "—", "—"], "the next opening does not show the old numbers")
    }

    function test_four_cards_say_the_readings() {
        const found = cards()
        compare(found.length, 4)
        compare(found.map(card => findChild(card, "label").text), ["Processor", "Memory", "Temperature", "Network"])
        compare(values(), ["12%", "9.4 of 31 GB", "47 °C", "2.1 MB/s"])
        compare(found[0].Accessible.name, "Processor: 12%")
        compare(found[1].Accessible.name, "Memory: 9.4 of 31 GB")
        // Two in a row, as in the mockup, of one size.
        compare(found[0].y, found[1].y)
        verify(found[1].x > found[0].x)
        compare(found[0].width, found[1].width)
        compare(found[2].y, found[3].y)
        verify(found[2].y > found[0].y)
        compare(found[0].height, found[3].height)
        compare(section.implicitHeight, found[2].y + found[2].height)
        verify(!findChild(section, "empty").visible)
    }

    function test_the_numbers_are_written_as_the_language_writes_them() {
        I18n.catalog = russian
        I18n.language = "ru"
        compare(cards().map(card => findChild(card, "label").text), ["Процессор", "Память", "Температура", "Сеть"])
        compare(values(), ["12 %", "9,4 из 31 ГБ", "47 °C", "2,1 МБ/с"])
    }

    function test_the_rate_takes_the_unit_of_its_size() {
        readings.take('{"load":0,"memory":null,"temperature":null,"network":{"down":0,"up":0}}')
        compare(values()[3], "0 B/s")
        readings.take('{"load":0,"memory":null,"temperature":null,"network":{"down":500,"up":12}}')
        compare(values()[3], "512 B/s")
        readings.take('{"load":0,"memory":null,"temperature":null,"network":{"down":300000,"up":7200}}')
        compare(values()[3], "300 KB/s")
        readings.take('{"load":0,"memory":null,"temperature":null,"network":{"down":125829120,"up":0}}')
        compare(values()[3], "120.0 MB/s")
    }

    function test_the_load_and_the_temperature_are_whole_numbers() {
        readings.take('{"load":99.5,"memory":{"used":1073741824,"total":8589934592},"temperature":-3.4,"network":null}')
        compare(values(), ["100%", "1.0 of 8 GB", "-3 °C", "—"])
        readings.take('{"load":0,"memory":null,"temperature":0,"network":null}')
        compare(values(), ["0%", "—", "0 °C", "—"])
    }

    function test_a_reading_that_is_absent_is_a_dash_and_the_rest_is_there() {
        readings.take('{"load":7,"memory":{"used":10093173760,"total":33554432000},"temperature":null,"network":null}')
        compare(values(), ["7%", "9.4 of 31 GB", "—", "—"])
        compare(cards()[2].Accessible.name, "Temperature: —")
    }

    function test_before_the_first_line_every_card_has_a_dash() {
        readings.forget()
        compare(values(), ["—", "—", "—", "—"])
        compare(cards().length, 4, "the cards stand, so the island does not change its size when the line comes")
    }

    function test_without_a_source_one_line_says_so() {
        const height = section.implicitHeight
        for (const sources of [null, {}, { system: null }, { system: { available: false } }]) {
            section.sources = sources
            verify(findChild(section, "empty").visible)
            compare(findChild(section, "empty").text, "No readings of the machine")
            verify(!findChild(section, "grid").visible)
            verify(section.implicitHeight < height)
        }
    }

    function test_the_colours_follow_the_theme() {
        const card = cards()[0]
        compare(card.color, Theme.color.island.raised)
        compare(findChild(card, "value").color, Theme.color.island.primary)
        compare(findChild(card, "label").color, Theme.color.island.muted)
        theme.load("light", "none")
        compare(card.color, Theme.color.island.raised)
        compare(findChild(card, "value").color, Theme.color.island.primary)
    }
}
