import QtQuick
import QtTest
import Rachi.Ui
import "../../apps/rachi-shell/Rachi/Shell/Bar" as ShellBar

// The section "agents" of the agents island (D-007): the limits of the account in use as cards, the other
// accounts as rows, over a fake agents source of the shape `agentctl.status` has (`accounts`, each with
// `name`, `active`, `limits`: `kind`, `label`, `used`, `resetsAtMs`). Nothing is asked of anybody: the
// section shows and has no control.
TestCase {
    id: runner
    name: "shell_agents"
    when: windowShown
    visible: true
    width: 400
    height: 500

    ThemeFixture { id: theme }

    property var english: ({})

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
    }

    readonly property real noon: new Date(2026, 11, 16, 12, 0, 0).getTime()
    readonly property real hour: 3600000

    function limit(kind, label, used, hours) {
        return { kind: kind, label: label, used: used, resetsAtMs: hours === null ? null : noon + hours * hour, aged: false }
    }

    function account(name, active, limits) {
        return { name: name, active: active, limits: limits }
    }

    QtObject { id: clockFake; property bool available: true; property date now: new Date(2026, 11, 16, 12, 0, 0) }
    QtObject { id: agentsFake; property bool available: true; property var accounts: [] }
    QtObject {
        id: all
        property var agents: agentsFake
        property var clock: clockFake
    }

    ShellBar.AgentsSection {
        id: section
        width: 352
        sources: all
    }

    ShellBar.ShellSections { id: sections; sources: all }

    function init() {
        theme.load("dark", "none")
        I18n.plurals = ({})
        I18n.catalog = english
        I18n.language = "en"
        section.sources = all
        agentsFake.available = true
        agentsFake.accounts = [
            account("main", true, [limit("session", "5 hours", 0.62, 3.5), limit("weekly", "7 days", 0.13, 85), limit("scoped", "Opus", 0.4, null)]),
            account("spare", false, [limit("session", "5 hours", 0, null), limit("weekly", "7 days", 0.5, 30)])
        ]
        // A column and a grid lay their children out before the next frame, not at once.
        wait(20)
    }

    function cards() {
        const found = []
        const each = findChild(section, "cards")
        for (let index = 0; index < each.count; index++)
            found.push(each.itemAt(index))
        return found
    }

    function test_the_shell_registers_it_in_the_agents_island() {
        verify(sections.has("agents"))
        compare(sections.entries.agents.home, "agents")
        compare(sections.entries.agents.name, "Agents")
        compare(sections.entries.agents.icon, "bot")
        compare(sections.firstOf.agents, "agents")
        compare(sections.order.slice(0, 4), ["controls", "volume", "music", "timer"], "the others keep their order")
    }

    function test_the_limits_of_the_account_in_use_are_cards() {
        const found = cards()
        compare(found.length, 3, "one per limit window")
        compare(findChild(found[0], "label").text, "Session")
        compare(findChild(found[0], "value").text, "62%")
        compare(findChild(found[0], "reset").text, "resets in 3 h 30 min")
        compare(findChild(found[0], "fill").width, Math.round(findChild(found[0], "track").width * 0.62))
        compare(found[0].Accessible.name, "Session: 62 % of the limit used")
        compare(findChild(found[1], "label").text, "Week")
        compare(findChild(found[1], "value").text, "13%")
        compare(findChild(found[1], "reset").text, "resets in 3 d 13 h")
        compare(findChild(found[2], "label").text, "Opus", "a limit of a model is named as agentctl names it")
        compare(findChild(found[2], "reset").text, "", "a reset nobody knows is not shown")
        // Two in a row, as in the mockup, of one width.
        compare(found[0].y, found[1].y)
        verify(found[1].x > found[0].x)
        compare(found[0].width, found[1].width)
        verify(found[2].y > found[0].y)
        compare(findChild(section, "account").text, "main")
    }

    function test_the_other_accounts_are_rows() {
        const rows = findChild(section, "others")
        compare(rows.count, 2, "a delegate per account")
        verify(!rows.itemAt(0).visible, "the one in use is above, as cards")
        verify(rows.itemAt(1).visible)
        compare(findChild(rows.itemAt(1), "name").text, "spare")
        compare(findChild(rows.itemAt(1), "detail").text, "Week: 50%")
        compare(findChild(rows.itemAt(1), "reset").text, "resets in 1 d 6 h")
        verify(section.implicitHeight > rows.itemAt(1).height)
    }

    function test_the_time_left_follows_the_clock() {
        clockFake.now = new Date(2026, 11, 16, 13, 0, 0)
        compare(findChild(cards()[0], "reset").text, "resets in 2 h 30 min")
        clockFake.now = new Date(2026, 11, 16, 16, 0, 0)
        compare(findChild(cards()[0], "reset").text, "", "a reset that has passed is not counted")
        clockFake.now = new Date(2026, 11, 16, 12, 0, 0)
    }

    function test_a_change_of_the_status_is_shown() {
        agentsFake.accounts = [account("spare", true, [limit("weekly", "7 days", 0.51, 30)]), account("main", false, [limit("weekly", "7 days", 0.13, 85)])]
        wait(20)
        compare(cards().length, 1)
        compare(findChild(cards()[0], "value").text, "51%")
        compare(findChild(section, "account").text, "spare")
        compare(findChild(findChild(section, "others").itemAt(1), "name").text, "main")
    }

    function test_nonsense_and_nothing_are_one_line() {
        const empty = findChild(section, "empty")
        verify(!empty.visible)
        agentsFake.accounts = []
        wait(20)
        verify(empty.visible)
        compare(empty.text, "No agent account is set up")
        compare(section.implicitHeight, empty.implicitHeight)
        agentsFake.accounts = [account("odd", true, [{ kind: "weekly", label: "7 days", used: "much", resetsAtMs: "soon" }])]
        wait(20)
        compare(findChild(cards()[0], "value").text, "", "a share that is not a number is not shown as one")
        compare(findChild(cards()[0], "reset").text, "")
        agentsFake.available = false
        wait(20)
        verify(empty.visible, "a source that does not answer")
        section.sources = null
        verify(empty.visible)
    }
}
