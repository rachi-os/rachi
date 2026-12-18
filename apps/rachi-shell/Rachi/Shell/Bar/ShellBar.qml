import QtQuick
import Rachi.Ui

// The bar of the shell on one output (05.10, D-006): a `BarPanel` with the modules of the first release in
// the decided order. `sources` is an object with one source per kind of data (`desktop`, `clock`, `layout`,
// `battery`, `network`, `volume`, `microphone`, `media`, `agents`); a module reads only its own, and a source
// that is missing or fails hides that module and nothing else. `preset`, `density` and `position` are the
// settings `bar.preset`, `bar.size` and `bar.position`: a preset that is not built is drawn as the simple
// bar (`fixed`, 05.10 "the fallback bar"), a side position as `top` (24.22 open question 2).
//
// On islands the central one shows the events (D-007, ADR-0067 p. 3): `events` raises them from the sources
// and gives one at a time, which stands in place of the island's face (`event`) for `events.stay` and goes.
// `islandOpen` is whether an island of this output is open: the host says it, and no event is shown until it
// is closed. The fixed and the floating bar show none.
//
// `islands` is the setting `bar.islands` (D-007): "small", the default, is an island per group; "one" is one
// central island with nothing at the sides (`single`), which holds the workspaces, the face of the centre
// and the state of the system, parted by two lines. The limits of the agent are not on it: they are in
// their section, which the island offers like every other. An event stands there alone. The modules are the
// same objects in both; only the islands of the `islands` look can be one.
BarPanel {
    id: bar

    property var sources: null
    property string output
    property string preset: "islands"
    property string density: "m"
    property string position: "top"
    property string islands: "small"
    readonly property bool single: kind === BarPanel.Islands && islands === "one"
    // The colours of the modules by role: one set for the whole bar, so another look changes it here.
    property BarInks inks: BarInks { island: bar.kind === BarPanel.Islands }
    readonly property bool has: sources !== null && typeof sources === "object"
    property bool islandOpen: false
    // Long enough to read: twice the least time on screen, and the time the island takes to change twice.
    readonly property ShellEvents events: ShellEvents {
        sources: bar.sources
        held: bar.islandOpen
        stay: Theme.motion.delay.hold + Theme.motion.delay.hold + Theme.motion.duration.island + Theme.motion.duration.island
    }
    readonly property var event: kind === BarPanel.Islands ? events.current : null
    readonly property bool eventful: event !== null
    readonly property string edge: position === "bottom" ? "bottom" : "top"
    // The modules that have a place now, in order, each followed by a space: for a host or a test that says
    // what a bar shows.
    readonly property string shownNames: revision < 0 ? "" : shownName(workspaces) + shownName(agentsUsage)
        + shownName(agentsReset) + shownName(happened) + shownName(media) + shownName(clock) + shownName(date) + shownName(timer)
        + shownName(bars) + shownName(microphone)
        + shownName(layout) + shownName(network) + shownName(volume) + shownName(battery)

    function shownName(module) {
        return module.width > 0 && module.parent !== null && module.parent.visible ? module.objectName + " " : ""
    }

    readonly property real square: barHeight - Theme.component.barPanel.paddingTight - Theme.component.barPanel.paddingTight

    kind: preset === "islands" ? BarPanel.Islands : preset === "floating" ? BarPanel.Floating : BarPanel.Fixed
    size: density === "s" ? BarPanel.S : density === "l" ? BarPanel.L : BarPanel.M
    placement: edge === "bottom" ? BarPanel.Bottom : BarPanel.Top
    accessibleName: I18n.t(edge === "bottom" ? "bar-name-bottom" : "bar-name-top")

    // A line between the parts of the one central island; it has no width while its part has nothing.
    component Part: Rectangle {
        property bool shown: false
        property int barPriority: 0

        width: shown ? Theme.component.barPanel.border.width : 0
        height: bar.textSize
        visible: shown
        color: Theme.color.island.lineStrong
    }

    readonly property Item partStart: Part {
        objectName: "partStart"
        barPriority: 9
        shown: bar.single && !bar.eventful && workspaces.width > 0
    }
    readonly property Item partEnd: Part {
        objectName: "partEnd"
        barPriority: 8
        shown: bar.single && !bar.eventful && microphone.width + layout.width + network.width + volume.width + battery.width > 0
    }
    // The one central island: every module of the face in one group, in the order of the mockup.
    readonly property BarPanel.Group whole: BarPanel.Group {
        opens: true
        section: centre.section
        home: "center"
        accessibleName: I18n.t("bar-island-center-name")
        // The open island is about as wide as this one: its face would show beside the round corners.
        veiled: bar.islandOpen
        modules: bar.single ? [workspaces, bar.partStart, happened, media, clock, date, timer, bars, bar.partEnd,
            microphone, layout, network, volume, battery] : []
    }

    startItems: single ? [] : smallStart
    centerItems: single ? [whole] : smallCenter
    endItems: single ? [] : smallEnd

    readonly property list<Item> smallStart: [
        BarPanel.Group {
            tight: true
            WorkspacesModule {
                id: workspaces
                objectName: "workspaces"
                barPriority: 9
                source: bar.has ? bar.sources.desktop : null
                output: bar.output
                covered: bar.single && bar.eventful
                textSize: bar.textSize
                inks: bar.inks
                cell: bar.square
            }
        },
        // The place of the notification count (M9 T63): an island of its own between these two.
        BarPanel.Group {
            opens: true
            section: "agents"
            home: "agents"
            accessibleName: I18n.t("bar-island-agents-name")
            AgentsModule {
                id: agentsUsage
                objectName: "agentsUsage"
                barPriority: 3
                source: bar.has ? bar.sources.agents : null
                textSize: bar.textSize
                inks: bar.inks
            }
            AgentsModule {
                id: agentsReset
                objectName: "agentsReset"
                part: AgentsModule.Reset
                barPriority: 1
                source: bar.has ? bar.sources.agents : null
                clock: bar.has ? bar.sources.clock : null
                textSize: bar.textSize
                inks: bar.inks
            }
        }
    ]
    readonly property list<Item> smallCenter: [
        BarPanel.Group {
            id: centre
            opens: true
            // What goes on is what a press opens: the timer when only it does; on an event, what it is about.
            section: bar.eventful && bar.event.section !== "" ? bar.event.section : timer.shown && !media.shown ? "timer" : "music"
            home: "center"
            accessibleName: I18n.t("bar-island-center-name")
            EventModule {
                id: happened
                objectName: "event"
                event: bar.event
                textSize: bar.textSize
                inks: bar.inks
            }
            MediaModule {
                id: media
                objectName: "media"
                covered: bar.eventful
                barPriority: 3
                source: bar.has ? bar.sources.media : null
                textSize: bar.textSize
                inks: bar.inks
            }
            ClockModule {
                id: clock
                objectName: "clock"
                covered: bar.eventful
                barPriority: 9
                source: bar.has ? bar.sources.clock : null
                textSize: bar.textSize
                inks: bar.inks
            }
            ClockModule {
                id: date
                objectName: "date"
                covered: bar.eventful
                part: ClockModule.Date
                barPriority: 4
                source: bar.has ? bar.sources.clock : null
                textSize: bar.textSize
                inks: bar.inks
            }
            TimerModule {
                id: timer
                objectName: "timer"
                covered: bar.eventful
                barPriority: 8
                source: bar.has ? bar.sources.timer : null
                textSize: bar.textSize
                inks: bar.inks
            }
            MediaModule {
                id: bars
                objectName: "bars"
                covered: bar.eventful
                part: MediaModule.Bars
                aside: timer.shown
                barPriority: 2
                source: bar.has ? bar.sources.media : null
                textSize: bar.textSize
                inks: bar.inks
            }
        }
    ]
    readonly property list<Item> smallEnd: [
        BarPanel.Group {
            opens: true
            section: "controls"
            home: "end"
            accessibleName: I18n.t("bar-island-end-name")
            MicrophoneModule {
                id: microphone
                objectName: "microphone"
                covered: bar.single && bar.eventful
                barPriority: 9
                source: bar.has ? bar.sources.microphone : null
                textSize: bar.textSize
                inks: bar.inks
            }
            LayoutModule {
                id: layout
                objectName: "layout"
                covered: bar.single && bar.eventful
                barPriority: 5
                source: bar.has ? bar.sources.layout : null
                textSize: bar.textSize
                inks: bar.inks
            }
            NetworkModule {
                id: network
                objectName: "network"
                covered: bar.single && bar.eventful
                barPriority: 7
                source: bar.has ? bar.sources.network : null
                textSize: bar.textSize
                inks: bar.inks
            }
            VolumeModule {
                id: volume
                objectName: "volume"
                covered: bar.single && bar.eventful
                barPriority: 7
                source: bar.has ? bar.sources.volume : null
                textSize: bar.textSize
                inks: bar.inks
            }
            BatteryModule {
                id: battery
                objectName: "battery"
                covered: bar.single && bar.eventful
                barPriority: 8
                source: bar.has ? bar.sources.battery : null
                textSize: bar.textSize
                inks: bar.inks
            }
        }
    ]
}
