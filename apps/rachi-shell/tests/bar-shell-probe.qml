import QtQuick
import Quickshell
import Rachi.Shell.Bar
import Rachi.Shell.I18n
import Rachi.Shell.Sources
import Rachi.Shell.Surfaces
import Rachi.Shell.Theme
import Rachi.Ui

// TEST ENTRY, not the shell: the bar of the shell on every output, as `shell.qml` places it, over sources
// that are plain objects with fixed data (the picture of D-006), and one PROBE line per bar with what it
// shows. The theme and the texts come through the real hosts from the two commands the script gives
// (`RACHI_PROBE_THEME`, `RACHI_PROBE_I18N`: files to print). `RACHI_PROBE_PRESET`, `_SIZE`, `_POSITION` and
// `_ISLANDS` are the settings; `RACHI_PROBE_BREAK` names sources to take away (`battery,clock`), `RACHI_PROBE_QUIET`
// leaves out what appears only with something to show; `RACHI_PROBE_OPEN` gives the bars the sections of
// the shell over the fixed data, and opens and closes the central island of every output (D-007);
// `RACHI_PROBE_ART` is the cover of what plays (a URL of a local file), `RACHI_PROBE_TIMER` starts the timer
// of the shell at once (a real one: the time it shows goes on); `RACHI_PROBE_WINDOW` is the colour of the
// window under the island, for a picture over something light; `RACHI_PROBE_EVENT` names what happens half
// a second after the bars stand (`volume`: the volume is turned up; `charging`: the charger is plugged in;
// `low`: the battery falls to 15 %; `timer`: a countdown ends; `device`: the
// headphones "Buds" with 80 % of charge are connected), all at the same moment, and a PROBE line says
// each event the central island of an output shows and when it shows none again. The readings of the machine
// are the one source that is real (`SystemSource`). The notifications: see `notifyData`. Run by scripts/tests/bar-shell-test.sh in a headless compositor.
ShellRoot {
    id: root

    readonly property string broken: "," + (Quickshell.env("RACHI_PROBE_BREAK") || "") + ","
    readonly property bool quiet: (Quickshell.env("RACHI_PROBE_QUIET") || "") !== ""

    function kept(name, source) {
        return root.broken.indexOf("," + name + ",") < 0 ? source : null
    }

    readonly property string happening: "," + (Quickshell.env("RACHI_PROBE_EVENT") || "") + ","

    function happens(name) {
        return root.happening.indexOf("," + name + ",") >= 0
    }

    function happen() {
        if (happens("volume"))
            volumeData.percent = 60
        if (happens("charging"))
            batteryData.charging = true
        if (happens("low"))
            batteryData.percent = 15
        if (happens("device"))
            bluetoothData.joined("Buds", "headphones", 80)
        if (happens("timer")) {
            timerData.start(0)
            timerData.at(Date.now())
        }
    }

    readonly property bool opening: (Quickshell.env("RACHI_PROBE_OPEN") || "") !== ""
    // `RACHI_PROBE_OPEN=pointer`: nothing is pressed here, the script presses with a pointer and a keyboard
    // of the compositor.
    readonly property bool timed: opening && Quickshell.env("RACHI_PROBE_OPEN") !== "pointer"

    // `RACHI_PROBE_OPEN=pointer`: a window of a program, for the press that lands beside the island.
    FloatingWindow {
        visible: root.opening && !root.timed
        color: Quickshell.env("RACHI_PROBE_WINDOW") || "#404040"
    }

    // The sections of the shell over the fixed data.
    ShellSections {
        id: placeholders
        sources: fixed
    }

    ThemeHost {
        id: theme
        command: ["cat", Quickshell.env("RACHI_PROBE_THEME")]
    }

    I18nHost {
        command: ["cat", Quickshell.env("RACHI_PROBE_I18N")]
    }

    SurfaceHost {}

    QtObject {
        id: fixed

        property var desktop: root.kept("desktop", desktopData)
        property var clock: root.kept("clock", clockData)
        property var layout: root.kept("layout", layoutData)
        property var battery: root.kept("battery", batteryData)
        property var network: root.kept("network", networkData)
        property var volume: root.kept("volume", volumeData)
        property var microphone: root.kept("microphone", microphoneData)
        property var media: root.kept("media", mediaData)
        property var agents: root.kept("agents", agentsData)
        property var bluetooth: root.kept("bluetooth", bluetoothData)
        property var programs: root.kept("programs", programsData)
        property var notify: root.kept("notify", notifyData)
        property var stage: stageData
        property var toasts: toastsData
        property var timer: root.kept("timer", timerData)
        property var system: root.kept("system", systemData)
    }

    // The real source of the readings of the machine: it runs `rachi sys watch --json`, which is whatever
    // the script put first in PATH, and only while a section "system" is open. A PROBE line says the first
    // line it took and when it forgot the readings.
    SystemSource {
        id: systemData
        onKnownChanged: console.log("PROBE system " + (known ? "known " + load + " " + memoryUsed + " " + temperature + " " + (down + up) : "forgotten"))
    }

    Countdown {
        id: timerData
        onRunningChanged: console.log("PROBE asked timer " + (running ? "start" : "stop"))
        onTextChanged: if (running) console.log("PROBE timer " + text)
        Component.onCompleted: if ((Quickshell.env("RACHI_PROBE_TIMER") || "") !== "") start()
    }

    QtObject {
        id: desktopData
        property bool available: true
        property var workspaces: [
            { id: 1, name: null, output: "HEADLESS-1", index: 1, active: false }, { id: 2, name: null, output: "HEADLESS-1", index: 2, active: true },
            { id: 3, name: null, output: "HEADLESS-1", index: 3, active: false }, { id: 4, name: null, output: "HEADLESS-1", index: 4, active: false },
            { id: 5, name: null, output: "HEADLESS-1", index: 5, active: false }, { id: 6, name: null, output: "HEADLESS-2", index: 1, active: true },
            { id: 7, name: null, output: "HEADLESS-2", index: 2, active: false }
        ]
        function focus(id) { console.log("PROBE focus " + id) }
    }
    QtObject { id: clockData; property bool available: true; property date now: new Date(2026, 11, 16, 14, 32, 0) }
    QtObject { id: layoutData; property bool available: true; property string name: "ru"; property string short: "RU" }
    QtObject { id: batteryData; property bool available: true; property real percent: 82; property bool charging: false }
    // What the sections ask is done here, as the real sources would after their service answered, and said.
    QtObject {
        id: networkData
        property bool available: true
        property bool wifi: true
        property int radios: 1
        property string kind: wifi ? "wifi" : "none"
        property string name: wifi ? "home" : ""
        function setWifi(on) { wifi = on; console.log("PROBE asked wifi " + on) }
    }
    QtObject {
        id: volumeData
        property bool available: true
        property real percent: 45
        property bool muted: false
        function set(asked) { percent = asked; console.log("PROBE asked volume " + Math.round(asked)) }
    }
    QtObject {
        id: bluetoothData
        property bool available: true
        property bool enabled: false
        signal joined(string name, string kind, int charge)
        function set(on) { enabled = on; console.log("PROBE asked bluetooth " + on) }
    }
    // The notifications (T63): a list as the real source keeps it, whose commands are said and answered at
    // once as `rachi-notifyd` would; `RACHI_PROBE_NOTICE` posts some half a second after the bars stand:
    // `one` (a message), `actions` (one with two actions), `urgent` (a critical one with an action, under do
    // not disturb), `low` (a quiet one), `three` (three messages in a row), `history` (one of each kind, all
    // closed by their time, the history the section lists). `RACHI_PROBE_NOTIFICATIONS` is `bar.notifications`.
    NotifyList {
        id: notifyData
        property bool available: true
        // { item, held, closed }: what `rachi-notifyd` keeps, and the view it makes of it after every change.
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
        // As the daemon: what is not critical and has no actions expires 5 s after it came.
        function post(made, toast) {
            entries = entries.concat([{ item: made, held: !toast, closed: "", due: made.urgency === "critical" || made.actions.length > 0 ? 0 : Date.now() + 5000 }])
            hear({ type: "posted", notification: Object.assign({ hints: {}, shown_at: made.at }, made), replaced: false, toast: toast })
            publish()
        }
        function expire() {
            const now = Date.now()
            for (const entry of entries.filter(entry => entry.closed === "" && entry.due > 0 && entry.due <= now))
                close(entry.item.id, "expired")
        }
        property Timer clock: Timer {
            interval: 200
            repeat: true
            running: true
            onTriggered: notifyData.expire()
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
        onAsked: (topic, data) => {
            if (topic === "notify.set_dnd") {
                console.log("PROBE asked dnd " + data.on)
                quiet(data.on)
            } else if (topic === "notify.dismiss") {
                console.log("PROBE asked dismiss " + data.id)
                close(data.id, "dismissed")
            } else if (topic === "notify.invoke_action") {
                console.log("PROBE asked invoke " + data.id + " " + data.key)
                close(data.id, "dismissed")
            } else if (topic === "notify.seen") {
                seenUpTo = entries.length > 0 ? entries[entries.length - 1].item.id : 0
                publish()
            } else if (topic === "notify.forget") {
                console.log("PROBE asked forget " + data.id)
                entries = entries.filter(entry => entry.item.id !== data.id || entry.closed === "")
                publish()
            } else if (topic === "notify.clear") {
                console.log("PROBE asked clear")
                for (const entry of entries.filter(entry => entry.closed === ""))
                    close(entry.item.id, "dismissed")
                entries = []
                publish()
            }
        }
        onArrived: (item, pops) => console.log("PROBE notice " + item.id + " " + item.urgency + " pops " + pops)
        Component.onCompleted: publish()
    }
    NotifyStage {
        id: stageData
        notify: notifyData
        placement: root.placement
        onShownChanged: console.log("PROBE stage " + (shown === null ? "none" : shown.id))
    }
    NotifyToasts {
        id: toastsData
        notify: notifyData
        placement: root.placement
        onDrawnChanged: console.log("PROBE toasts " + (drawn || []).map(item => item.id).join(",") + " more " + more)
    }
    readonly property string placement: Quickshell.env("RACHI_PROBE_NOTIFICATIONS") || "center"
    readonly property string notice: Quickshell.env("RACHI_PROBE_NOTICE") || ""
    readonly property var kinds: ({
        chat: { app: "Chat", summary: "Anna", body: "At seven, bring bread and milk from the shop by the station", urgency: "normal", actions: [] },
        update: { app: "Updates", summary: "12 packages are ready", body: "Installing takes about a minute", urgency: "normal",
            actions: [{ key: "install", label: "Install" }, { key: "later", label: "Later" }] },
        power: { app: "Power", summary: "7 % left", body: "Plug in the charger, or the machine sleeps in 10 minutes", urgency: "critical",
            actions: [{ key: "saver", label: "Saver" }] },
        agent: { app: "Agents", summary: "Claude finished", body: "Settings of the bar, 4 min", urgency: "normal", actions: [] },
        download: { app: "Downloads", summary: "Report.pdf", body: "The download finished", urgency: "low", actions: [] }
    })
    property int posted: 0

    function post(kind, toast) {
        root.posted += 1
        const made = Object.assign({ id: root.posted, icon: "", tone: root.kinds[kind].app.length, at: new Date(2026, 11, 16, 14, 30 + root.posted, 0).getTime(),
            active: true }, root.kinds[kind])
        notifyData.post(made, toast)
    }

    function announce() {
        if (root.notice === "one")
            post("chat", true)
        else if (root.notice === "actions")
            post("update", true)
        else if (root.notice === "low")
            post("download", true)
        else if (root.notice === "urgent") {
            notifyData.quiet(true)
            post("power", true)
        } else if (root.notice === "three") {
            post("chat", true)
            post("agent", true)
            post("chat", true)
        } else if (root.notice === "history") {
            notifyData.quiet(true)
            for (const kind of ["chat", "update", "agent", "download", "chat"])
                post(kind, false)
            post("power", true)
            stageData.done()
            for (let id = 1; id <= 5; id += 1)
                notifyData.close(id, "expired")
        }
    }

    Timer {
        interval: 500
        running: root.notice !== ""
        onTriggered: root.announce()
    }

    Component {
        id: programData
        QtObject {
            property string name
            property real percent
            function set(asked) { percent = asked; console.log("PROBE asked " + name + " " + Math.round(asked)) }
        }
    }
    QtObject {
        id: programsData
        property bool available: true
        property var streams: [
            programData.createObject(programsData, { name: "Music", percent: 80 }),
            programData.createObject(programsData, { name: "Browser", percent: 35 }),
            programData.createObject(programsData, { name: "Calls", percent: 60 })
        ]
    }
    QtObject { id: microphoneData; property bool available: true; property bool active: !root.quiet }
    QtObject {
        id: mediaData
        property bool available: true
        property bool has: true
        property bool playing: !root.quiet
        property string title: "Says"
        property string artist: "Nils Frahm"
        property string art: Quickshell.env("RACHI_PROBE_ART") || ""
        property real position: 192
        property real length: 498
        property bool shuffle: false
        property bool canShuffle: true
        property bool canToggle: true
        property bool canNext: true
        property bool canPrevious: true
        property bool queue: false
        property int watchers: 0
        function toggle() { playing = !playing; console.log("PROBE asked media " + (playing ? "play" : "pause")) }
        function next() { console.log("PROBE asked media next") }
        function previous() { console.log("PROBE asked media previous") }
        function setShuffle(on) { shuffle = on; console.log("PROBE asked shuffle " + on) }
    }
    QtObject {
        id: agentsData
        property bool available: true
        property string name: "Claude"
        property real percent: 13
        property real resetsAt: new Date(2026, 11, 20, 3, 32, 0).getTime()
        // The status of the agent daemon the section "agents" reads: the account in use and another one.
        property var accounts: [
            { name: "Claude", active: true, limits: [
                { kind: "session", label: "5 hours", used: 0.62, resetsAtMs: new Date(2026, 11, 16, 17, 10, 0).getTime(), aged: false },
                { kind: "weekly", label: "7 days", used: 0.13, resetsAtMs: resetsAt, aged: false } ] },
            { name: "Spare", active: false, limits: [
                { kind: "session", label: "5 hours", used: 0, resetsAtMs: null, aged: false },
                { kind: "weekly", label: "7 days", used: 0.5, resetsAtMs: new Date(2026, 11, 18, 9, 0, 0).getTime(), aged: false } ] }
        ]
    }

    Variants {
        model: Quickshell.screens

        BarOnOutput {
            id: place

            required property var modelData
            // Kept: the screen is taken away before this object goes.
            readonly property string connector: modelData.name
            readonly property Item bar: surface !== null ? surface.item as Item : null
            readonly property string seen: bar === null || bar.width <= 0 ? "" : connector + " " + bar.edge + " "
                + bar.thickness + " " + bar.width + "x" + bar.height + " " + bar.shownNames.trim()

            output: modelData
            hold: theme.generation === 0
            sources: fixed
            preset: Quickshell.env("RACHI_PROBE_PRESET") || "islands"
            density: Quickshell.env("RACHI_PROBE_SIZE") || "m"
            position: Quickshell.env("RACHI_PROBE_POSITION") || "top"
            islands: Quickshell.env("RACHI_PROBE_ISLANDS") || "small"
            notifications: root.placement
            lanes: Quickshell.env("RACHI_PROBE_LANES") ? JSON.parse(Quickshell.env("RACHI_PROBE_LANES")) : null
            background: Quickshell.env("RACHI_PROBE_BACKGROUND") || "clear"
            backgroundOpacity: Quickshell.env("RACHI_PROBE_OPACITY") ? Number(Quickshell.env("RACHI_PROBE_OPACITY")) : -1

            onSeenChanged: if (seen !== "") {
                console.log("PROBE bar " + seen)
                console.log("PROBE homes " + connector + " " + Object.keys(bar.homes()).sort().join(","))
            }

            // `RACHI_PROBE_EVENT`: what the central island of this output shows in place of its face.
            readonly property string eventSeen: bar === null || bar.event === undefined ? "" : bar.event === null ? "none" : bar.event.kind
            onEventSeenChanged: if ((root.happening !== ",," || root.notice !== "") && eventSeen !== "" && (eventSeen !== "none" || happened || root.notice !== "")) console.log("PROBE event " + connector + " " + eventSeen)
            readonly property string eventFace: bar === null || bar.event === undefined || bar.event === null ? ""
                : bar.event.icon + "|" + bar.event.title + "|" + bar.event.detail
            onEventFaceChanged: if (eventFace !== "") console.log("PROBE event-face " + connector + " " + eventFace)
            property bool happened: false
            Timer {
                interval: 500
                running: root.happening !== ",," && place.seen !== "" && place.connector === "HEADLESS-1" && !place.happened
                onTriggered: {
                    place.happened = true
                    root.happen()
                }
            }

            // `RACHI_PROBE_OPEN`: the sections are there and the central island of this output is
            // pressed once the bar stands, then pressed again 1.5 s later (with `pointer` the script presses);
            // a PROBE line says each state of the island and whether its surface has the keyboard.
            sections: root.opening ? placeholders : null
            readonly property string islandSeen: island === null ? "closed"
                : island.opened && !island.moving ? "open " + island.surface.width + "x" + island.surface.height + " at " + island.surface.x + "," + island.surface.y
                : ""
            // The section the island shows, said when it changes.
            readonly property string sectionSeen: island !== null && island.opened ? island.section : ""
            onSectionSeenChanged: if (root.opening && sectionSeen !== "") console.log("PROBE section " + connector + " " + sectionSeen)
            // Said once the geometry has settled: the bindings of one change arrive one by one.
            onIslandSeenChanged: said.restart()

            Timer {
                id: said
                interval: 50
                onTriggered: if (root.opening && place.islandSeen !== "") console.log("PROBE island " + place.connector + " " + place.islandSeen)
            }

            readonly property bool focused: islandSurface !== null && islandSurface.item !== null && islandSurface.item.held === true
            onFocusedChanged: if (root.opening) console.log("PROBE focus " + connector + " " + focused)

            Timer {
                interval: 300
                running: root.timed && place.seen !== ""
                onTriggered: console.log("PROBE press " + place.connector + " " + place.toggle(BarPanel.Center, 0, "music"))
            }
            Timer {
                interval: 1800
                running: root.timed && place.seen !== ""
                onTriggered: console.log("PROBE press " + place.connector + " " + place.toggle(BarPanel.Center, 0, "music"))
            }
            Component.onDestruction: console.log("PROBE gone " + connector)
        }
    }
}
