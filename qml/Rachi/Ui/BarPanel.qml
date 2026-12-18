import QtQuick
import QtQuick.Effects

// 24.22, D-005, D-006: the surface of the bar. Three lanes (start, centre, end); an entry of a lane is one
// island: a module, or a `BarPanel.Group` of modules. `Fixed` is a band against the edge, `Floating` one
// rounded band with a margin, `Islands` a black capsule per island with the wallpaper between them (D-007).
// An island whose group `opens` is a button: a press on it is reported by `islandPressed` (and, like any
// press no module takes, by `pressed`); the panel opens nothing itself.
// The panel knows nothing of its modules but their width, their `objectName` (a group may `order` its modules
// by it, and `shown()` says them) and two optional properties a module may declare: `barPriority` (int, 0
// when absent; the lowest hides first) and `decoration` (true for what is no module, a line between parts: it
// is not said by `shown()`). A module of no width has nothing to show. The height comes from the
// size token and never from the content. Widths are whole pixels: a module's width is rounded up, so an island
// starts and ends on a pixel whatever text is in it. The file is a layout container of the lint (it may loop).
Item {
    id: panel

    enum Kind { Fixed, Floating, Islands }
    enum Size { S, M, L }
    enum Placement { Top, Bottom }
    enum Orientation { Horizontal, Vertical }
    enum Lane { Start, Center, End }

    // One island of several modules. `tight`: the modules have their own squares (the workspaces).
    component Group: Item {
        default property list<Item> modules
        property bool tight: false
        // D-007: a press on this island is reported (`islandPressed`) with `section`, the one it opens;
        // `accessibleName` is what the button it then is says.
        // `home` is the id this island is at home under for the sections (D-007: `center`, `end`, ...).
        property bool opens: false
        property string section
        property string home
        property string accessibleName
        // The modules keep their places and are not drawn: something lies over this island (its open form).
        property bool veiled: false
        // The `objectName`s of the modules in the order they stand in; a module that is not named is not on
        // the bar, a name that is no module of this island is passed over. Null: the modules as declared.
        property var order: null
    }

    property int kind: BarPanel.Islands
    property int size: BarPanel.M
    property int placement: BarPanel.Top
    property int orientation: BarPanel.Horizontal
    property string accessibleName
    property list<Item> startItems
    property list<Item> centerItems
    property list<Item> endItems
    // How much of the background the band shows over what is behind it, with effects; opaque without them.
    property real surfaceOpacity: Theme.effects.opacity.bar

    // The modules hidden for lack of width, lowest priority first in lane order; the caller keeps them reachable.
    signal overflow(var hidden)
    // An island whose group `opens` was pressed, by pointer or by keyboard. The panel opens nothing itself.
    signal islandPressed(int lane, int index, string section)
    // A press on the panel: on an island that opens (before `islandPressed`) or where nothing else takes it.
    // For what is open beside the bar and closes on it. A module that takes a press for itself (a workspace)
    // keeps it unreported.
    signal pressed()

    // The vertical bar is not built (24.22 open question 2): the panel says so instead of half-drawing it.
    readonly property bool supported: orientation === BarPanel.Horizontal
    readonly property bool floats: kind !== BarPanel.Fixed
    readonly property bool effects: Theme.ui.effects === "full"
    readonly property real barHeight: size === BarPanel.S ? Theme.component.barPanel.height.s
        : size === BarPanel.L ? Theme.component.barPanel.height.l : Theme.component.barPanel.height.m
    readonly property real textSize: size === BarPanel.S ? Theme.component.barPanel.textSize.s
        : size === BarPanel.L ? Theme.component.barPanel.textSize.l : Theme.component.barPanel.textSize.m
    readonly property real inset: floats ? Theme.component.barPanel.floatingInset : 0
    // What the surface reserves on its edge of the screen: the bar and its margin from that edge.
    readonly property real thickness: barHeight + inset
    readonly property real bandPadding: kind === BarPanel.Islands ? 0 : Theme.component.barPanel.padding
    readonly property real separation: kind === BarPanel.Islands ? Theme.component.barPanel.islandGap
        : Theme.component.barPanel.zoneGap
    readonly property real room: width - inset - inset - bandPadding - bandPadding
    readonly property color surface: Qt.rgba(Theme.color.bg.base.r, Theme.color.bg.base.g, Theme.color.bg.base.b,
        effects ? Math.max(0, Math.min(1, surfaceOpacity)) : 1)
    readonly property alias band: band
    property int revision: 0

    // Whether everything of priority `level` and above has room: the centre stays the centre of the panel,
    // so each side must fit beside half of it.
    function fits(level) {
        if (!supported)
            return false
        const start = startLane.cost(level)
        const center = centerLane.cost(level)
        const end = endLane.cost(level)
        const side = Math.max(start, end)
        const gap = Theme.component.barPanel.zoneGap
        if (center > 0)
            return side > 0 ? side + gap + center + gap + side <= room : center <= room
        return start + end + (start > 0 && end > 0 ? gap : 0) <= room
    }

    function hidden() {
        return startLane.hidden().concat(centerLane.hidden(), endLane.hidden())
    }

    // The `objectName`s of the modules that have a place now, in the order on the screen.
    function shown() {
        return startLane.shown().concat(centerLane.shown(), endLane.shown())
    }

    // The rectangle of an island in the panel's coordinates, for a surface that opens from it; null when absent.
    function islandRect(lane, index) {
        const row = lane === BarPanel.Start ? startLane : lane === BarPanel.Center ? centerLane : endLane
        const island = row.islandAt(index)
        return island ? island.mapToItem(panel, 0, 0, island.width, island.height) : null
    }

    // What is painted under an island and under the band: colour, corner and border width.
    function islandLook(lane, index) {
        const row = lane === BarPanel.Start ? startLane : lane === BarPanel.Center ? centerLane : endLane
        const island = row.islandAt(index)
        return island ? { color: island.fill, radius: island.corner, border: island.edge } : null
    }

    function bandLook() {
        return { color: panel.band.fill, radius: panel.band.corner, border: panel.band.edge }
    }

    // The id the island `lane`, `index` is at home under, when it opens and is drawn now; else nothing.
    function islandHome(lane, index) {
        const island = islandItem(lane, index)
        return island && island.onBar ? island.group.home : ""
    }

    // The islands that open and are drawn now, id to true: the homes that are on the bar.
    function homes() {
        return Object.assign({}, startLane.homes(), centerLane.homes(), endLane.homes())
    }

    // The index in `lane` of the island at home `home` that is on the bar, or -1.
    function islandIndex(lane, home) {
        const row = lane === BarPanel.Start ? startLane : lane === BarPanel.Center ? centerLane : endLane
        return row.indexOf(home)
    }

    function islandItem(lane, index) {
        const row = lane === BarPanel.Start ? startLane : lane === BarPanel.Center ? centerLane : endLane
        return row.islandAt(index)
    }

    implicitHeight: thickness
    height: implicitHeight

    // The presses nothing above takes: the wallpaper between the islands, an island that does not open.
    TapHandler {
        onPressedChanged: if (pressed) panel.pressed()
    }

    Accessible.role: Accessible.ToolBar
    Accessible.name: accessibleName

    onSupportedChanged: if (!supported) console.warn("BarPanel: the vertical orientation is not supported")
    Component.onCompleted: if (!supported) console.warn("BarPanel: the vertical orientation is not supported")

    function changed() {
        report.restart()
    }

    Timer {
        id: report
        interval: 0
        onTriggered: panel.overflow(panel.hidden())
    }

    // `bar` is null for a moment while a panel is taken apart; nothing may be read through it then.
    component Surface: Item {
        id: surface

        property BarPanel bar
        property bool drawn: true
        // D-007: an island is black in both schemes, opaque, with fully round ends and no border or shadow.
        property bool capsule: false
        readonly property color fill: capsule ? Theme.color.island.bg : bar ? bar.surface : Theme.color.bg.base
        readonly property real corner: capsule ? Theme.radius.full : bar && bar.floats ? Theme.component.barPanel.radius : 0
        readonly property real edge: !capsule && bar && bar.floats ? Theme.component.barPanel.border.width : 0

        Loader {
            anchors.fill: parent
            active: surface.drawn && !surface.capsule && surface.bar !== null && surface.bar.effects && surface.bar.floats
            sourceComponent: Item {
                Rectangle {
                    id: shape
                    anchors.fill: parent
                    radius: Theme.component.barPanel.radius
                    visible: false
                    layer.enabled: true
                }
                MultiEffect {
                    anchors.fill: parent
                    source: shape
                    shadowEnabled: true
                    shadowColor: Theme.effects.elevation["2"].color
                    shadowHorizontalOffset: Theme.effects.elevation["2"].offsetX
                    shadowVerticalOffset: Theme.effects.elevation["2"].offsetY
                    blurMax: Theme.effects.elevation["2"].blur
                    shadowBlur: 1
                    maskEnabled: true
                    maskInverted: true
                    maskSource: shape
                }
            }
        }

        Rectangle {
            anchors.fill: parent
            visible: surface.drawn
            color: surface.fill
            radius: surface.corner
            border.width: surface.edge
            border.color: Theme.color.border.subtle
        }
    }

    component Slot: Item {
        id: slot

        // A delegate reaches the panel through the island it is drawn in.
        readonly property Island island: (parent ? parent.parent : null) as Island
        readonly property BarPanel bar: island ? island.bar : null
        required property Item modelData
        readonly property Item module: modelData
        // Read through `var`: a module declares `barPriority` or does not, no type says so.
        readonly property var declared: modelData
        readonly property int priority: declared.barPriority === undefined ? 0 : declared.barPriority
        readonly property real cost: Math.ceil(module.width)
        // A module with nothing to show has no width (D-006): it takes no place and is not counted as hidden.
        readonly property bool present: cost > 0
        readonly property bool shown: present && bar !== null && bar.revision >= 0 && bar.fits(priority)

        width: cost
        height: parent ? parent.height : 0
        visible: shown
        onShownChanged: if (bar) bar.changed()
        Component.onCompleted: {
            module.parent = slot
            module.anchors.verticalCenter = slot.verticalCenter
            bar.revision += 1
        }
    }

    component Island: Surface {
        id: island

        readonly property LaneRow lane: parent as LaneRow
        bar: lane ? lane.bar : null
        required property Item modelData
        required property int index
        readonly property Group group: modelData as Group
        readonly property bool opens: group !== null && group.opens && drawn
        readonly property bool onBar: opens && width > 0 && group.home !== ""
        // An island that is no button says nothing: it is left out of the accessible tree.
        property string unnamed
        readonly property string accessibleName: group ? group.accessibleName : unnamed

        function press() {
            if (opens)
                bar.islandPressed(lane.lane, index, group.section)
        }
        readonly property var members: group ? arranged(group.modules, group.order) : [modelData]

        // The modules `order` names, as it names them.
        function arranged(modules, order) {
            if (!order)
                return modules
            const found = []
            for (const name of order) {
                for (let index = 0; index < modules.length; index++) {
                    if (modules[index].objectName === name)
                        found.push(modules[index])
                }
            }
            return found
        }

        function shown() {
            const found = []
            for (let index = 0; index < slots.count; index++) {
                const slot = slots.itemAt(index) as Slot
                if (slot && slot.shown && island.visible && slot.declared.decoration !== true)
                    found.push(slot.module.objectName)
            }
            return found
        }
        readonly property real padding: !bar || bar.kind !== BarPanel.Islands ? 0
            : group && group.tight ? Theme.component.barPanel.paddingTight : Theme.component.barPanel.padding
        readonly property real span: bar && bar.revision >= 0 ? extent(slot => slot.shown) : 0

        // Width of the island with the modules `counted` says yes to: a gap between them, the padding around.
        function extent(counted) {
            let inner = 0
            for (let index = 0; index < slots.count; index++) {
                const slot = slots.itemAt(index) as Slot
                if (slot && slot.present && counted(slot))
                    inner += slot.cost + Theme.component.barPanel.gap
            }
            return inner > 0 ? inner - Theme.component.barPanel.gap + padding + padding : 0
        }

        function cost(level) {
            return extent(slot => slot.priority >= level)
        }

        function hidden() {
            const found = []
            for (let index = 0; index < slots.count; index++) {
                const slot = slots.itemAt(index) as Slot
                if (slot && slot.present && !slot.shown)
                    found.push(slot.module)
            }
            return found
        }

        drawn: bar !== null && bar.kind === BarPanel.Islands
        capsule: drawn
        width: span
        height: bar ? bar.barHeight : 0
        visible: span > 0
        activeFocusOnTab: opens

        Accessible.role: Accessible.Button
        Accessible.name: accessibleName
        Accessible.ignored: !opens
        Accessible.onPressAction: island.press()
        Keys.onReturnPressed: island.press()
        Keys.onSpacePressed: island.press()

        // Under the modules: a module with an area of its own (a workspace) keeps its press.
        MouseArea {
            anchors.fill: parent
            enabled: island.opens
            onPressed: island.bar.pressed()
            onClicked: island.press()
        }

        Row {
            anchors.left: parent.left
            anchors.leftMargin: island.padding
            height: parent.height
            spacing: Theme.component.barPanel.gap
            opacity: island.group !== null && island.group.veiled ? 0 : 1

            Repeater {
                id: slots
                model: island.members
                delegate: Slot {}
            }
        }
    }

    component LaneRow: Row {
        id: lane

        required property BarPanel bar
        required property int lane
        property alias entries: islands.model

        function islandAt(index) {
            return islands.itemAt(index) as Island
        }

        // Width of the lane at `level`: the islands that have something to show, the separation between them.
        function cost(level) {
            let inner = 0
            for (let index = 0; index < islands.count; index++) {
                const island = islandAt(index)
                const width = island ? island.cost(level) : 0
                inner += width > 0 ? width + lane.bar.separation : 0
            }
            return inner > 0 ? inner - lane.bar.separation : 0
        }

        function indexOf(home) {
            for (let index = 0; index < islands.count; index++) {
                const island = islandAt(index)
                if (island && island.onBar && island.group.home === home)
                    return index
            }
            return -1
        }

        function homes() {
            const found = {}
            for (let index = 0; index < islands.count; index++) {
                const island = islandAt(index)
                if (island && island.onBar)
                    found[island.group.home] = true
            }
            return found
        }

        function hidden() {
            let found = []
            for (let index = 0; index < islands.count; index++) {
                const island = islandAt(index)
                found = island ? found.concat(island.hidden()) : found
            }
            return found
        }

        function shown() {
            let found = []
            for (let index = 0; index < islands.count; index++) {
                const island = islandAt(index)
                found = island ? found.concat(island.shown()) : found
            }
            return found
        }

        height: parent.height
        spacing: bar.separation
        visible: bar.supported

        Repeater {
            id: islands
            delegate: Island {}
        }
    }

    Surface {
        id: band

        bar: panel
        drawn: panel.kind !== BarPanel.Islands
        height: panel.barHeight
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.leftMargin: panel.inset
        anchors.rightMargin: panel.inset
        // The margin is on the screen edge: above the band at the top, below it at the bottom.
        y: panel.placement === BarPanel.Top ? panel.inset : 0

        LaneRow {
            id: startLane
            bar: panel
            lane: BarPanel.Start
            entries: panel.startItems
            anchors.left: parent.left
            anchors.leftMargin: panel.bandPadding
        }

        LaneRow {
            id: centerLane
            bar: panel
            lane: BarPanel.Center
            entries: panel.centerItems
            // The centre of the band, on a whole pixel.
            anchors.left: parent.left
            anchors.leftMargin: (parent.width - width) >> 1
        }

        LaneRow {
            id: endLane
            bar: panel
            lane: BarPanel.End
            entries: panel.endItems
            anchors.right: parent.right
            anchors.rightMargin: panel.bandPadding
        }

        // The refusal of an orientation that is not built: the replacement icon, nothing of the lanes.
        Icon {
            visible: !panel.supported
            name: ""
            size: Icon.S
            anchors.centerIn: parent
        }
    }
}
