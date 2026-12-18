import QtQuick
import Rachi.Ui

// The bar of one output (05.10 "a bar on every monitor"): asks `Rachi.Ui.Surfaces` for a bar surface on
// `output` once a host of window surfaces exists, with the edge and the thickness the look gives, and puts
// a `ShellBar` into it. When the look changes the surface is asked again; when this object goes (the output
// was unplugged) its surface goes with it. `output` is the host's own object for a screen; its `name` is the
// connector, which chooses the workspaces shown.
Item {
    id: place

    property var output: null
    property var sources: null
    property string preset: "islands"
    property string density: "m"
    property string position: "top"
    // `bar.islands` (D-007): "small", or "one" for one central island.
    property string islands: "small"
    // `bar.notifications` (T63): where a notification pops.
    property string notifications: "center"
    // What `rachi bar module` arranged for this output (null: the decided order), `bar.background` and
    // `bar.opacity` (negative: the theme's); see `ShellBar`.
    property var lanes: null
    property string background: "clear"
    property real backgroundOpacity: -1
    // Set while what the look depends on is not known yet (the theme, the settings): nothing is asked.
    property bool hold: false
    property var surface: null
    // D-007: the sections an island can open (an `IslandSections`), and the one island open on this output:
    // its surface, and which island of the bar it grew from. Nothing exists while no island is open.
    property var sections: null
    property var islandSurface: null
    property string opened
    readonly property LiveIsland island: islandSurface !== null ? islandSurface.item as LiveIsland : null
    readonly property ShellBar bar: surface !== null ? surface.item as ShellBar : null
    readonly property bool ready: Surfaces.windowSurfaces && output !== null && !hold
    // What is asked of the host; a change of it is a new request.
    readonly property string request: ready ? measure.edge + " " + measure.thickness : ""

    // The request the surface in place was made for.
    property string placed

    function sized() {
        const asked = place.waiting
        if (asked !== null && place.island !== null && place.island.width > 0 && place.island.height > 0)
            place.open(asked.lane, asked.index, asked.section)
    }

    // The island is back in the bar: its surface goes, unless another island took it meanwhile.
    function rest() {
        if (place.island !== null && !place.island.opened && place.waiting === null)
            place.drop()
    }

    function drop() {
        place.waiting = null
        if (place.islandSurface !== null)
            place.islandSurface.destroy()
        place.islandSurface = null
        place.opened = ""
    }

    // Where the island `lane`, `index` of the bar is on the island surface: the same place at the top edge,
    // the same distance from the lower edge at the bottom.
    function origin(lane, index) {
        const rect = place.bar.islandRect(lane, index)
        const lift = measure.edge === "bottom" ? place.island.height - place.bar.height : 0
        return rect === null ? null : Qt.rect(rect.x, rect.y + lift, rect.width, rect.height)
    }

    readonly property bool known: sections !== null && typeof sections === "object" && Array.isArray(sections.order)

    // The homes that are on the bar now (`BarPanel.homes`), as of the last press, and the sections the centre
    // holds with them: those at home there and those whose home is not on the bar (D-007), id to their place
    // in the order of the registry. Each section says for itself where it is; nothing walks the list.
    property var present: ({})
    property var central: ({})

    Instantiator {
        model: place.known ? place.sections.order : []
        delegate: QtObject {
            required property string modelData
            required property int index
            readonly property var entry: place.sections.entries[modelData]
            readonly property bool here: entry === undefined || entry.home === "center" || place.present[entry.home] !== true
            property bool counted: false

            function list(on) {
                if (on === counted)
                    return
                counted = on
                const next = Object.assign({}, place.central)
                if (on)
                    next[modelData] = index
                else
                    delete next[modelData]
                place.central = next
            }

            onHereChanged: list(here)
            Component.onCompleted: list(here)
            Component.onDestruction: list(false)
        }
    }

    // What a press on the island at home under `home` opens: the section it names when that one is there,
    // else the first registered section that is; nothing when the island has none.
    function choice(home, section) {
        if (home === "" || !place.known)
            return ""
        const entry = place.sections.entries[section]
        if (home !== "center")
            return entry !== undefined && entry.home === home ? section : place.sections.firstOf[home] ?? ""
        const places = Object.values(place.central)
        return place.central[section] !== undefined ? section
            : places.length > 0 ? place.sections.order[Math.min.apply(null, places)] : ""
    }

    // What was asked for while the island's surface had no size yet: the compositor gives it one a moment
    // after it is made, and an island opened before that would be laid out on an output of no width.
    property var waiting: null

    function open(lane, index, section) {
        if (place.islandSurface === null)
            place.islandSurface = Surfaces.island(place.output, measure.edge, content)
        if (place.island === null || place.origin(lane, index) === null)
            return false
        if (place.island.width <= 0 || place.island.height <= 0) {
            place.waiting = { lane: lane, index: index, section: section }
            return true
        }
        place.waiting = null
        place.aim(lane, index)
        place.opened = lane + " " + index
        return place.island.show(section)
    }

    // Puts the closed island of the surface where the island `lane`, `index` of the bar is, and makes it
    // that island: its home, and the homes that are on the bar.
    function aim(lane, index) {
        place.island.snap()
        place.island.lane = lane === BarPanel.Start ? LiveIsland.Start : lane === BarPanel.Center ? LiveIsland.Center : LiveIsland.End
        place.island.placement = measure.edge === "bottom" ? LiveIsland.Bottom : LiveIsland.Top
        place.island.origin = place.origin(lane, index)
        place.island.present = place.present
        place.island.sole = place.bar.single
        place.island.home = place.bar.islandHome(lane, index)
    }

    // A press on an island of the bar: it opens `section` there, or the first section at home in that island
    // when `section` is not (see `choice`), closes when it is the open one, and takes the place of another
    // open island. Answers whether something opened or closed. Every press is said in the log, the one that
    // opens nothing too: it is otherwise not told from a press that never arrived.
    function toggle(lane, index, section) {
        if (place.bar === null || place.bar.kind !== BarPanel.Islands) {
            console.info("island: a press on island", lane, index, "is not taken:", place.bar === null ? "no bar is there" : "this bar has no islands")
            return false
        }
        place.present = place.bar.homes()
        const wanted = place.choice(place.bar.islandHome(lane, index), section)
        // One line per press for the journal: which island, and the section it has for it.
        console.info("island: a press on island", lane, index, "of", place.output.name, "has", wanted === "" ? "no section" : wanted)
        if (wanted !== "" && place.opened === lane + " " + index && place.island !== null && place.island.opened) {
            place.island.shut()
            return true
        }
        return wanted !== "" && place.open(lane, index, wanted)
    }

    // T63, through the centre: the card of `sources.stage` opens the central island into the section "alert",
    // unless an island the user opened is open here: then it waits until that one closes. It closes when the
    // card ends; an island closed by the user while it showed the card ends the card (it stays in the history).
    readonly property var stage: sources !== null && typeof sources === "object" && sources.stage ? sources.stage : null
    readonly property var card: stage !== null ? stage.shown : null
    readonly property bool alerting: island !== null && island.opened && island.section === "alert"
    property bool counted: false

    function count(on) {
        if (on === place.counted || place.stage === null)
            return
        place.counted = on
        place.stage.places += on ? 1 : -1
    }

    function stageCard() {
        if (place.bar === null || place.bar.kind !== BarPanel.Islands || place.stage === null)
            return
        if (place.card === null) {
            if (place.alerting)
                place.island.shut()
            return
        }
        if (place.island !== null && place.island.opened && !place.alerting)
            return
        place.present = place.bar.homes()
        console.info("island: a notification opens the centre of", place.output.name)
        place.open(BarPanel.Center, 0, "alert")
    }

    onCardChanged: Qt.callLater(place.stageCard)

    // T63, placement `island`: the stack of `sources.toasts` opens the notifications island (the one island
    // when it is the only one) into the section "toasts", unless an island the user opened is open here; it
    // goes back to the bell when the stack is empty. An island the user closed takes the stack away.
    // Placement `cards`: the stack is drawn on a surface of its own under the bar while it has cards.
    readonly property var toasts: sources !== null && typeof sources === "object" && sources.toasts ? sources.toasts : null
    readonly property bool stacked: toasts !== null && toasts.showing
    readonly property bool stacking: island !== null && island.opened && island.section === "toasts"
    property var cardsSurface: null

    function dropCards() {
        if (place.cardsSurface !== null)
            place.cardsSurface.destroy()
        place.cardsSurface = null
    }

    function drawCards() {
        if (place.cardsSurface !== null || place.toasts.placement !== "cards")
            return
        console.info("notifications: cards on", place.output.name)
        place.cardsSurface = Surfaces.island(place.output, measure.edge, cardsContent)
    }

    function openStack() {
        if (place.island !== null && place.island.opened)
            return
        place.present = place.bar.homes()
        const bell = place.bar.islandIndex(BarPanel.Start, "notifications")
        console.info("island: notifications open the", bell >= 0 ? "notifications island" : "centre", "of", place.output.name)
        if (bell >= 0)
            place.open(BarPanel.Start, bell, "toasts")
        else
            place.open(BarPanel.Center, 0, "toasts")
    }

    function stackToasts() {
        if (place.bar === null || place.toasts === null)
            return
        const cards = place.toasts.placement === "cards" || place.bar.kind !== BarPanel.Islands
        if ((cards || !place.stacked) && place.stacking)
            place.island.shut()
        if (!cards || !place.stacked)
            place.dropCards()
        if (place.stacked && cards)
            place.drawCards()
        else if (place.stacked)
            place.openStack()
    }

    onStackedChanged: Qt.callLater(place.stackToasts)
    onAlertingChanged: place.count(place.alerting)

    function put() {
        if (place.request === place.placed)
            return
        place.placed = place.request
        place.drop()
        if (place.surface !== null)
            place.surface.destroy()
        place.surface = place.ready ? Surfaces.bar(place.output, measure.edge, measure.thickness, barContent) : null
        if (place.surface !== null)
            place.say()
    }

    // Once per bar surface, for the journal: where the shell asked for it. Where the compositor put it is
    // the compositor's word: another layer surface that keeps a zone at the same edge moves it.
    function say() {
        console.info("bar: on", place.output.name, "at the", measure.edge, "edge,", measure.thickness, "thick")
        if (measure.single)
            console.info("bar: a single central island on", place.output.name)
        if (place.lanes !== null)
            console.info("bar: the lanes of", place.output.name, "are", JSON.stringify(place.lanes))
    }

    visible: false
    onRequestChanged: place.put()
    onOutputChanged: if (place.output === null) place.drop()
    Component.onDestruction: {
        if (place.cardsSurface !== null)
            place.cardsSurface.destroy()
        place.count(false)
        place.drop()
        if (place.surface !== null)
            place.surface.destroy()
    }

    Connections {
        target: place.bar
        function onIslandPressed(lane, index, section) {
            place.toggle(lane, index, section)
        }
        // A press on the bar beside the open island closes it; the island pressed, if any, opens after.
        function onPressed() {
            // One line per press that reaches the bar, on an island or beside one.
            console.info("island: a press on the bar of", place.output !== null ? place.output.name : "no output")
            if (place.island !== null && place.island.opened)
                place.island.shut()
        }
    }

    Connections {
        target: place.island
        function onWidthChanged() {
            place.sized()
        }
        function onHeightChanged() {
            place.sized()
        }
        function onClosed() {
            Qt.callLater(place.rest)
            Qt.callLater(place.stageCard)
            Qt.callLater(place.stackToasts)
        }
        function onSectionChanged() {
            if (place.stage !== null && place.island.section !== "alert" && place.card !== null && place.counted)
                place.stage.done()
        }
        function onOpenedChanged() {
            if (!place.island.opened && place.island.section === "alert" && place.card !== null)
                place.stage.done()
            if (!place.island.opened && place.island.section === "toasts" && place.stacked)
                place.toasts.done()
        }
    }

    Component {
        id: cardsContent

        NotifyCardsLayer {
            sources: place.sources
            edge: measure.edge
            offset: measure.thickness + Theme.space.s
        }
    }

    Component {
        id: content

        LiveIsland {
            registry: place.sections
            accessibleName: I18n.t("bar-island-name")
            // A press beside the island goes through its surface to what is below, so it is never seen here.
            // What is seen is the keyboard leaving: the surface has it from the first press inside the island
            // (the compositor gives it on demand, not when the surface appears), and a press on a window
            // takes it away. Until that first press only the bar, the button and a second island close it.
            readonly property bool held: Window.active
            onHeldChanged: if (!held && opened) shut()
        }
    }

    // Never shown and without sources: it only says how thick a bar of this look is.
    ShellBar {
        id: measure
        preset: place.preset
        density: place.density
        position: place.position
        islands: place.islands
        lanes: place.lanes
    }

    Component {
        id: barContent

        ShellBar {
            // The host takes the screen away before this object when an output is unplugged.
            output: place.output !== null ? place.output.name : ""
            sources: place.sources
            preset: place.preset
            density: place.density
            position: place.position
            islands: place.islands
            notifications: place.notifications
            lanes: place.lanes
            background: place.background
            backgroundOpacity: place.backgroundOpacity
            islandOpen: place.island !== null && place.island.opened
        }
    }
}
