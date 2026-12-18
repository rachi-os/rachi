import QtQml
import Quickshell
import Rachi.Shell.Sources

// Run by crates/rachi-ipc/tests/shell_adapter.rs under Quickshell (offscreen): the sources of the bar that
// listen to a daemon, each on the socket its variable names (`RACHI_PROBE_DESKTOP`, `RACHI_PROBE_LAYOUT`,
// `RACHI_PROBE_AGENTS`, `RACHI_PROBE_NOTIFY`; none: that source has no socket), and the notifications. One PROBE line per change of what a source says.
// `RACHI_PROBE_FOCUS` is the id of a workspace to ask the focus for once the desktop is known. Opens no window.
ShellRoot {
    id: root

    readonly property string focus: Quickshell.env("RACHI_PROBE_FOCUS") || ""

    BarSources {
        id: sources
        sockets: ({
            desktop: Quickshell.env("RACHI_PROBE_DESKTOP") || null,
            layout: Quickshell.env("RACHI_PROBE_LAYOUT") || null,
            agents: Quickshell.env("RACHI_PROBE_AGENTS") || null,
            notify: Quickshell.env("RACHI_PROBE_NOTIFY") || null
        })
    }

    readonly property string desktop: sources.desktop.available + " " + JSON.stringify(sources.desktop.workspaces)
    readonly property string layout: sources.layout.available + " " + sources.layout.name + " " + sources.layout.short
    readonly property string notify: sources.notify.available + " " + sources.notify.dnd
    // `RACHI_PROBE_DND`: what to ask the notification daemon for, once, when it is known.
    readonly property string dnd: Quickshell.env("RACHI_PROBE_DND") || ""
    property bool asked: false
    readonly property string agents: sources.agents.available + " " + sources.agents.name + " " + sources.agents.percent + " " + sources.agents.resetsAt

    onDesktopChanged: {
        console.log("PROBE desktop " + desktop)
        if (sources.desktop.available && root.focus !== "")
            sources.desktop.focus(Number(root.focus))
    }
    onLayoutChanged: console.log("PROBE layout " + layout)
    onAgentsChanged: console.log("PROBE agents " + agents)
    // What the section "agents" reads: the accounts of the status as the daemon gave them.
    readonly property string accounts: JSON.stringify(sources.agents.accounts)
    onAccountsChanged: console.log("PROBE accounts " + accounts)
    onNotifyChanged: {
        console.log("PROBE notify " + notify)
        if (sources.notify.available && root.dnd !== "" && !root.asked) {
            root.asked = true
            sources.notify.set(root.dnd === "true")
        }
    }

    // The notifications as the daemon's view has them, and each one that came or went; `RACHI_PROBE_ANSWER` is
    // the id of a notification to answer once with its first action, to close, and then to see the history.
    readonly property string answer: Quickshell.env("RACHI_PROBE_ANSWER") || ""
    property bool answered: false
    readonly property var first: sources.notify.items.length > 0 ? sources.notify.items[0] : null
    readonly property string items: "items " + sources.notify.count + " first " + (first !== null ? first.id : "-") + " unread "
        + sources.notify.unread + " urgent " + sources.notify.urgent + " toasts " + sources.notify.toasts.length
    onItemsChanged: {
        console.log("PROBE " + items)
        if (root.answer !== "" && !root.answered && first !== null && String(first.id) === root.answer && first.actions.length > 0) {
            root.answered = true
            sources.notify.invoke(first.id, first.actions[0].key)
            sources.notify.dismiss(first.id)
            Qt.callLater(sources.notify.seen)
        }
    }

    Connections {
        target: sources.notify
        function onArrived(item, pops) {
            console.log("PROBE arrived " + item.id + " " + item.urgency + " pops " + pops)
        }
        function onGone(id, kept) {
            console.log("PROBE gone " + id + " kept " + kept)
        }
    }

    Component.onCompleted: {
        console.log("PROBE made " + (sources.make("NoSuchSource.qml") === null) + " " + sources.clock.available)
        console.log("PROBE desktop " + desktop)
        console.log("PROBE layout " + layout)
        console.log("PROBE agents " + agents)
        console.log("PROBE notify " + notify)
    }
}
