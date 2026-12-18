import QtQuick
import QtTest
import Rachi.Ui
import "../../apps/rachi-shell/Rachi/Shell/Bar" as ShellBar

// The notifications of the shell (T63, owner 2026-12-18): the list as `rachi-notifyd` gives it (`notes` stands
// in for the daemon: it keeps what was posted and makes the view the daemon would, after every change), the rules of
// what pops (low only counts, do not disturb holds normal, critical always pops and stays), the placement
// through the central island (the default: one notification at a time on its face for 4 s, not a passing
// event), the section "notifications" with its groups, actions and close, and the card.
TestCase {
    id: runner
    name: "shell_notifications"
    when: windowShown
    visible: true
    width: 560
    height: 640

    ThemeFixture { id: theme }

    ShellBar.NotifyList {
        id: notes
        property bool available: true
        property var said: []
        property int seenAsked: 0
        property var entries: []
        property bool quietMode: false
        property int seenUpTo: 0

        function publish() {
            const kept = entries.filter(entry => entry.closed === "" || entry.closed === "expired").reverse()
            const shown = kept.map(entry => Object.assign({}, entry.item, { active: entry.closed === "" }))
            const groups = []
            for (const item of shown) {
                const group = groups.find(known => known.app === item.app)
                if (group)
                    group.items.push(item)
                else
                    groups.push({ app: item.app, items: [item] })
            }
            const unread = shown.filter(item => item.id > seenUpTo)
            const popping = entries.filter(entry => entry.closed === "" && !entry.held && entry.item.urgency !== "low")
            take({ dnd: quietMode, items: shown, groups: groups, count: shown.length, unread: unread.length,
                urgent: unread.some(item => item.urgency === "critical"),
                toasts: popping.map(entry => Object.assign({}, entry.item, { active: true })),
                pinned: popping.some(entry => entry.item.urgency === "critical") })
        }
        function close(id, reason) {
            entries = entries.map(entry => entry.item.id === id && entry.closed === "" ? Object.assign({}, entry, { closed: reason }) : entry)
            hear({ type: "closed", id: id, reason: reason, code: reason === "expired" ? 1 : 2 })
            publish()
        }
        function quiet(on) {
            quietMode = on
            hear({ type: "dnd_changed", on: on })
            publish()
        }
        function reset() {
            entries = []
            quietMode = false
            seenUpTo = 0
            said = []
            seenAsked = 0
            looking = 0
            publish()
        }
        onAsked: (topic, data) => {
            if (topic === "notify.seen") {
                seenAsked += 1
                seenUpTo = entries.length > 0 ? entries[entries.length - 1].item.id : 0
                publish()
                return
            }
            const words = { "notify.dismiss": "dismiss " + data.id, "notify.invoke_action": "invoke " + data.id + " " + data.key,
                "notify.clear": "clear", "notify.set_dnd": "dnd " + data.on, "notify.forget": "forget " + data.id }
            said = said.concat([words[topic]])
            if (topic === "notify.dismiss" || topic === "notify.invoke_action")
                close(data.id, "dismissed")
            else if (topic === "notify.forget") {
                entries = entries.filter(entry => entry.item.id !== data.id || entry.closed === "")
                publish()
            }
        }
    }

    QtObject {
        id: fixed
        property var notify: notes
    }

    ShellBar.ShellEvents {
        id: watch
        ticking: false
        sources: fixed
    }

    ShellBar.NotifyStage {
        id: stage
        ticking: false
        notify: notes
    }

    ShellBar.NotifyToasts {
        id: heap
        ticking: false
        notify: notes
    }

    SignalSpy { id: arrivals; target: notes; signalName: "arrived" }
    SignalSpy { id: departures; target: notes; signalName: "gone" }

    function note(id, urgency, extra) {
        return Object.assign({ id: id, app: "Mail", summary: "Summary " + id, body: "First line\nsecond line", urgency: urgency,
            actions: [], hints: {}, shown_at: 1000 + id, held: false }, extra || {})
    }

    function item(id, urgency, extra) {
        const made = note(id, urgency, extra)
        return { id: id, app: made.app, summary: made.summary, body: made.body, urgency: urgency, actions: made.actions, icon: "",
            tone: made.app.length, at: made.shown_at, active: true }
    }

    // As the daemon does: the event, then the view.
    function posted(id, urgency, toast, extra) {
        notes.entries = notes.entries.concat([{ item: item(id, urgency, extra), held: !toast, closed: "" }])
        notes.hear({ type: "posted", notification: note(id, urgency, extra), replaced: false, toast: toast })
        notes.publish()
    }

    function ids(list) {
        return list.map(item => item.id)
    }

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

    function init() {
        theme.load("dark", "none")
        I18n.plurals = ({})
        I18n.catalog = catalog("en")
        I18n.language = "en"
        notes.reset()
        arrivals.clear()
        departures.clear()
        watch.placement = "center"
        watch.held = false
        stage.placement = "center"
        stage.hovered = false
        stage.places = 0
        stage.ticking = false
        stage.done()
        heap.placement = "center"
        heap.quiet = false
        while (watch.current !== null)
            watch.done()
    }

    function test_the_view_of_the_daemon_is_taken_whole() {
        const one = item(4, "critical")
        notes.take({ dnd: true, items: [one], groups: [{ app: "Mail", items: [one] }], count: 1, unread: 1, urgent: true,
            toasts: [one] })
        compare(notes.known, true)
        compare(notes.dnd, true)
        compare(ids(notes.items), [4])
        compare(notes.groups[0].app, "Mail")
        compare([notes.count, notes.unread, notes.urgent, notes.toasts.length], [1, 1, true, 1])
        notes.take({ dnd: false, items: "broken" })
        compare([notes.known, notes.count, notes.items.length, notes.toasts.length], [false, 0, 0, 0])
    }

    function test_what_pops_data() {
        return [
            { tag: "low never pops", urgency: "low", toast: true, pops: false },
            { tag: "normal pops", urgency: "normal", toast: true, pops: true },
            { tag: "normal under do not disturb does not", urgency: "normal", toast: false, pops: false },
            { tag: "critical pops through do not disturb", urgency: "critical", toast: true, pops: true }
        ]
    }

    function test_what_pops(data) {
        posted(7, data.urgency, data.toast)
        compare(arrivals.count, 1)
        compare(arrivals.signalArguments[0][1], data.pops)
        compare(notes.unread, 1, "every one counts")
    }

    function test_the_daemon_says_what_left_and_whether_it_stays_in_the_history() {
        notes.hear({ type: "closed", id: 1, reason: "expired", code: 1 })
        notes.hear({ type: "closed", id: 2, reason: "dismissed", code: 2 })
        compare(departures.count, 2)
        compare([departures.signalArguments[0][0], departures.signalArguments[0][1]], [1, true])
        compare([departures.signalArguments[1][0], departures.signalArguments[1][1]], [2, false])
        notes.hear({ type: "dnd_changed", on: true })
        compare(notes.dnd, true)
    }

    function test_opening_the_section_counts_everything_as_seen() {
        posted(1, "critical", true)
        opened()
        compare(notes.seenAsked, 1)
        compare(notes.unread, 0)
        opened()
        compare(notes.seenAsked, 1, "nothing unread: the daemon is not asked")
    }

    function test_the_count_is_red_only_while_an_urgent_one_is_unread() {
        posted(1, "normal", true)
        compare(notes.urgent, false)
        posted(2, "critical", true)
        compare(notes.urgent, true)
        notes.seen()
        compare(notes.unread, 0)
        compare(notes.urgent, false)
    }

    function test_through_the_centre_a_notification_is_an_event_of_its_own() {
        posted(1, "normal", true, { app: "Chat", summary: "Anna", body: "At seven\nbring bread" })
        verify(watch.current !== null)
        compare(watch.current.kind, "notification-1")
        compare(watch.current.title, "Anna")
        compare(watch.current.detail, "At seven")
        compare(watch.current.section, "notifications")
        compare(watch.current.passing, false)
        compare(watch.current.stay, 4000)
        posted(2, "normal", true)
        compare(watch.current.kind, "notification-1", "the second waits, it does not replace the first")
        watch.held = true
        watch.held = false
        compare(watch.current.kind, "notification-2", "an open island does not drop a notification")
    }

    function test_low_held_and_critical_are_not_on_the_face() {
        posted(1, "low", true)
        posted(2, "normal", false)
        posted(3, "critical", true)
        compare(watch.current, null)
    }

    function test_an_answered_notification_leaves_the_face_an_expired_one_keeps_its_turn() {
        posted(1, "normal", true)
        posted(2, "normal", true)
        posted(3, "normal", true)
        notes.close(2, "dismissed")
        notes.close(3, "expired")
        notes.close(1, "expired")
        compare(watch.current.kind, "notification-1")
        watch.done()
        compare(watch.current.kind, "notification-3", "two was answered, three still shows")
        notes.close(3, "dismissed")
        compare(watch.current, null)
    }

    function test_the_other_placements_raise_nothing_on_the_face() {
        watch.placement = "island"
        posted(1, "normal", true)
        compare(watch.current, null)
    }

    readonly property var buttons: [{ key: "open", label: "Open" }]

    function test_one_with_actions_opens_the_centre_and_is_not_on_the_face() {
        posted(1, "normal", true, { actions: buttons })
        compare(watch.current, null)
        verify(stage.shown !== null)
        compare(stage.shown.id, 1)
        compare(stage.stay, 6000)
    }

    function test_critical_opens_the_centre_even_without_actions_and_through_do_not_disturb() {
        notes.quiet(true)
        posted(1, "critical", true)
        compare(stage.shown.id, 1)
        compare(stage.running, false, "it has no time: it stays until it is answered")
    }

    function test_only_the_latest_with_actions_is_shown() {
        posted(1, "normal", true, { actions: buttons })
        posted(2, "normal", true, { actions: buttons })
        compare(stage.shown.id, 2)
        compare(ids(notes.items), [2, 1], "the earlier one stays in the history")
    }

    function test_a_critical_card_is_not_taken_over_by_a_normal_one() {
        posted(1, "critical", true)
        posted(2, "normal", true, { actions: buttons })
        compare(stage.shown.id, 1)
        posted(3, "critical", true)
        compare(stage.shown.id, 3)
    }

    function test_low_and_held_do_not_open_the_centre() {
        posted(1, "low", true, { actions: buttons })
        posted(2, "normal", false, { actions: buttons })
        compare(stage.shown, null)
    }

    function test_the_time_runs_only_while_shown_and_not_under_the_pointer() {
        posted(1, "normal", true, { actions: buttons })
        compare(stage.running, false, "a card that waits for an island the user opened is not used up")
        stage.places = 1
        compare(stage.running, true)
        stage.hovered = true
        compare(stage.running, false)
        stage.hovered = false
        stage.stay = 30
        stage.ticking = true
        posted(2, "normal", true, { actions: buttons })
        tryVerify(() => stage.shown === null, 2000)
        stage.stay = 6000
    }

    function test_an_answer_ends_the_card() {
        posted(1, "normal", true, { actions: buttons })
        notes.close(1, "expired")
        compare(stage.shown.id, 1, "the daemon's time does not end the card")
        notes.close(1, "dismissed")
        compare(stage.shown, null)
    }

    function test_the_other_placements_do_not_open_the_centre() {
        stage.placement = "island"
        posted(1, "critical", true)
        compare(stage.shown, null)
    }

    function test_the_centre_has_no_stack() {
        posted(1, "normal", true)
        compare(heap.stack.length, 0)
    }

    function test_cards_draw_three_and_the_rest_wait() {
        heap.placement = "cards"
        watch.placement = "cards"
        stage.placement = "cards"
        for (let id = 1; id <= 5; id += 1)
            posted(id, "normal", true)
        compare(watch.current, null, "not on the face")
        compare(stage.shown, null, "the centre does not open")
        compare(ids(heap.drawn), [1, 2, 3])
        compare(heap.more, 2)
        notes.close(1, "expired")
        compare(ids(heap.drawn), [2, 3, 4], "the daemon's time ended the first: the next one is drawn")
    }

    function test_cards_follow_the_rules_and_the_answers() {
        heap.placement = "cards"
        posted(1, "low", true)
        posted(2, "normal", false)
        compare(heap.stack.length, 0)
        posted(3, "critical", true)
        posted(4, "normal", true)
        notes.close(4, "expired")
        compare(ids(heap.drawn), [3])
        notes.close(3, "dismissed")
        compare(heap.showing, false)
    }

    function test_a_stack_put_away_stays_away_until_the_next_one_pops() {
        heap.placement = "cards"
        posted(1, "normal", true)
        heap.done()
        compare(heap.showing, false)
        posted(2, "low", true)
        compare(heap.showing, false, "a quiet one does not bring it back")
        posted(3, "normal", true)
        compare(ids(heap.drawn), [1, 3])
    }

    function test_the_stack_is_put_away_after_its_time_unless_a_critical_one_is_in_it() {
        heap.placement = "cards"
        posted(1, "normal", true, { actions: buttons })
        heap.lapse()
        compare(heap.showing, false, "put away; the daemon keeps it for its answer")
        compare(notes.items[0].active, true)
        posted(2, "critical", true)
        posted(3, "normal", true, { actions: buttons })
        heap.lapse()
        compare(ids(heap.drawn), [1, 2, 3], "a critical one holds the stack up")
        notes.close(2, "dismissed")
        heap.lapse()
        compare(heap.showing, false)
    }

    Component {
        id: bellMaker
        ShellBar.NotifyModule {}
    }

    // D-006: the bell is on the bar only while it has something to say.
    function test_the_bell_shows_only_while_it_has_something_to_say() {
        const bell = createTemporaryObject(bellMaker, runner, { source: notes, stack: heap })
        bell.inks.secondary = "white"
        bell.inks.danger = "red"
        compare(bell.shown, false, "nothing unread, do not disturb off")
        posted(1, "normal", true)
        compare(bell.shown, true)
        notes.seen()
        compare(bell.shown, false)
        notes.quiet(true)
        compare(bell.shown, true, "the moon says do not disturb is on")
        compare(bell.icon, "moon")
        notes.quiet(false)
        notes.looking = 1
        compare(bell.shown, true, "the history is open")
        notes.looking = 0
        heap.placement = "island"
        posted(2, "normal", true)
        notes.seen()
        compare(bell.shown, true, "the stack grows from it")
        heap.done()
        compare(bell.shown, false)
    }

    function test_the_island_shows_the_last_three_until_the_stack_is_empty() {
        heap.placement = "island"
        for (let id = 1; id <= 4; id += 1)
            posted(id, "normal", true)
        compare(ids(heap.drawn), [2, 3, 4])
        compare(heap.more, 1)
        for (let id = 1; id <= 4; id += 1)
            notes.close(id, "expired")
        compare(heap.showing, false)
    }

    QtObject {
        id: stacked
        property var notify: notes
        property var toasts: heap
    }

    Component {
        id: layerMaker
        ShellBar.NotifyCardsLayer {
            width: 560
            height: 600
            offset: 48
        }
    }

    function test_the_cards_layer_draws_the_stack_under_the_bar_at_the_end() {
        heap.placement = "cards"
        for (let id = 1; id <= 4; id += 1)
            posted(id, "normal", true)
        const layer = createTemporaryObject(layerMaker, runner, { sources: stacked })
        waitForRendering(layer)
        const first = findChild(layer, "card-1")
        verify(first !== null)
        verify(first.width > 300)
        const place = first.mapToItem(layer, 0, 0)
        verify(place.y >= 48)
        verify(place.x + first.width > 540)
        verify(findChild(layer, "card-4") === null)
        verify(findChild(layer, "waiting").visible)
        compare(layer.shapes.length, 1)
        mouseClick(findChild(layer, "close-2"))
        compare(notes.said, ["dismiss 2"])
        compare(ids(heap.drawn), [1, 3, 4])
    }

    Component {
        id: stackMaker
        ShellBar.ToastsSection {
            width: 400
        }
    }

    function test_the_island_section_shows_the_last_cards_and_how_many_more() {
        heap.placement = "island"
        for (let id = 1; id <= 4; id += 1)
            posted(id, "normal", true, { actions: buttons })
        const section = createTemporaryObject(stackMaker, runner, { sources: stacked })
        waitForRendering(section)
        verify(findChild(section, "card-1") === null)
        verify(findChild(section, "card-4") !== null)
        verify(findChild(section, "more").visible)
        mouseClick(findChild(section, "action-4-open"))
        compare(notes.said, ["invoke 4 open"])
        compare(ids(heap.drawn), [1, 2, 3])
    }

    function test_the_event_time_of_its_own() {
        const queue = Qt.createQmlObject('import "../../apps/rachi-shell/Rachi/Shell/Bar"; IslandEvents { stay: 50000 }', runner)
        queue.raise({ kind: "a", stay: 20 })
        verify(queue.current !== null)
        tryVerify(() => queue.current === null, 2000)
        queue.destroy()
    }

    Component {
        id: sectionMaker
        ShellBar.NotificationsSection {
            width: 400
        }
    }

    // The section exists while it is open, as in the island.
    function opened() {
        const made = createTemporaryObject(sectionMaker, runner, { sources: fixed })
        waitForRendering(made)
        return made
    }

    function test_the_section_groups_by_program_and_answers() {
        posted(1, "normal", true, { app: "Chat", actions: [{ key: "reply", label: "Reply" }, { key: "read", label: "Read" }] })
        posted(2, "critical", true, { app: "Power", actions: [{ key: "save", label: "Saver" }] })
        posted(3, "normal", true, { app: "Chat" })
        const section = opened()
        compare(section.groups.map(group => group.app), ["Chat", "Power"])
        const first = findChild(section, "action-1-reply")
        verify(first !== null)
        compare(first.main, true)
        compare(findChild(section, "action-1-read").main, false)
        mouseClick(first)
        compare(notes.said, ["invoke 1 reply"])
        compare(notes.groups.map(group => group.app), ["Chat", "Power"], "the program of the newest leads")
        // The view is new after every answer: the cards of the old one go first.
        wait(50)
        mouseClick(findChild(section, "close-3"))
        compare(notes.said, ["invoke 1 reply", "dismiss 3"])
        wait(50)
        compare(findChild(section, "card-2").hot, true)
        mouseClick(findChild(section, "clear"))
        compare(notes.said[2], "clear")
        mouseClick(findChild(section, "dnd"))
        compare(notes.said[3], "dnd true")
    }

    function test_a_closed_card_is_forgotten_by_the_daemon() {
        posted(1, "normal", true, { actions: [{ key: "reply", label: "Reply" }] })
        notes.close(1, "expired")
        const section = opened()
        verify(findChild(section, "action-1-reply") === null, "a closed one offers no action")
        mouseClick(findChild(section, "close-1"))
        compare(notes.said, ["forget 1"])
        compare(notes.items.length, 0)
    }

    Component {
        id: cardMaker
        ShellBar.NotifyCard { width: 400 }
    }

    // The text of a card fills the width between the circle and the close button before it wraps.
    function test_the_body_wraps_at_the_full_width_of_the_card() {
        const card = createTemporaryObject(cardMaker, runner, { item: item(1, "normal", { body: "At seven, bring bread and milk, and the big "
            + "jar of honey from the shelf by the door, the one with the blue lid" }) })
        waitForRendering(card)
        const body = findChild(card, "body")
        const close = findChild(card, "close-1")
        verify(body.lineCount >= 2)
        verify(body.width > 280, "the text column is " + body.width + " of 400")
        verify(body.contentWidth > body.width * 0.85, "a wrapped line fills the column: " + body.contentWidth + " of " + body.width)
        verify(body.mapToItem(card, body.width, 0).x <= close.mapToItem(card, 0, 0).x)
    }

    function test_an_empty_section_says_so() {
        const section = opened()
        verify(findChild(section, "empty").visible)
    }

    readonly property var staged: ({ stage: stage, notify: notes })

    Component {
        id: alertMaker
        ShellBar.AlertSection { x: 40; y: 120; width: 400 }
    }

    // The line the journal gets for a card (`where()`), read as a pointer outside the shell reads it: the place
    // of the card is on the card and answers nothing, the place of its first action is that action.
    function test_the_card_says_where_it_and_its_first_action_are() {
        const alert = createTemporaryObject(alertMaker, runner, { sources: staged })
        posted(1, "normal", true, { actions: [{ key: "reply", label: "Reply" }, { key: "read", label: "Read" }] })
        compare(alert.shown.id, 1)
        waitForRendering(alert)
        const said = /^notification 1 is a card at (\d+),(\d+), its action reply at (\d+),(\d+)$/.exec(alert.where())
        verify(said !== null, alert.where())
        const card = runner.mapFromItem(null, Number(said[1]), Number(said[2]))
        const action = runner.mapFromItem(null, Number(said[3]), Number(said[4]))
        mouseMove(runner, card.x, card.y)
        tryCompare(stage, "hovered", true, 1000, "the place of the card is on the card")
        mouseClick(runner, card.x, card.y)
        compare(notes.said, [], "a press on the place of the card answers nothing")
        compare(stage.shown.id, 1)
        mouseClick(runner, action.x, action.y)
        compare(notes.said, ["invoke 1 reply"])
        compare(stage.shown, null)
        compare(alert.where(), "")
    }

    function test_a_card_without_actions_says_only_where_it_is() {
        const alert = createTemporaryObject(alertMaker, runner, { sources: staged })
        posted(1, "critical", true)
        waitForRendering(alert)
        verify(/^notification 1 is a card at \d+,\d+$/.test(alert.where()), alert.where())
    }

    // The island makes the section after the card is there: the line is still said, once the island had its time.
    function test_a_section_made_for_a_card_says_it() {
        posted(1, "normal", true, { actions: buttons })
        const alert = createTemporaryObject(alertMaker, runner, { sources: staged })
        verify(alert.saying, "the line waits for the island to open")
        tryCompare(alert, "saying", false, 2000)
    }
}
