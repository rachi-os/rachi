pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Effects

// D-007: the open form of an island of the bar. The item is laid over the whole output; `origin` is the
// rectangle of the closed island in its coordinates, and the surface grows from there to the decided width
// without leaving its place: the edge of the bar stays, a start island keeps its start, an end island its end,
// the centre its middle. It shows a header and one section. `registry` is an object with `order` (the ids of
// the sections) and `entries` (id to `{ name, icon, home, content }`: `name` already translated, `home` the id
// of the island the section belongs to, `content` a Component). Every section has one home: this island
// (`home`) offers a section when it is the section's home, and the centre (`home` "center") also offers the
// sections whose home is not on the bar now (`present`, id to true), so a section is in one place at any
// moment and none is out of reach. `show(section)` opens and answers false when this island does not offer
// it; `shut()` closes; `closed()` says the surface is back in the island. The content of a section lives as
// long as that section is shown: a press inside it changes nothing of the island. One motion
// (`motion.duration.island`, `motion.easing.island`) carries both ways and is turned from where it is; there
// is none with reduced motion or without effects, and the blur of the content only at full effects. An island
// at a side that offers several sections has their round buttons in a column at its free side, one gap beyond
// the far edge of the bar;
// a press on one shows that section in place. The centre has them at its start side, for what it offers at
// that moment: the sections of the islands that are away first, its own below; a section of its own that
// asks for it (`below`) has its button under the middle of the island instead. A central island that is the
// only one of the bar (`sole`) has two columns: its own sections at its start side, the others at its end
// side. The grid of sections is not built. `shapes` are the items that take input: the surface, and the
// columns when there are any.
Item {
    id: island

    enum Lane { Start, Center, End }
    enum Group { Away, Own, Below }
    enum Placement { Top, Bottom }

    property rect origin
    property int lane: LiveIsland.Center
    property int placement: LiveIsland.Top
    property var registry: null
    property string section
    // The id of this island among the islands of the bar, and the islands that are on the bar now.
    property string home: "center"
    property var present: ({})
    // D-007, "one central island": this island is the only one of the bar. It then offers every section,
    // and the sections that have a home elsewhere stand in a column of their own at its end side.
    property bool sole: false
    property string accessibleName
    property bool opened: false
    property real progress: 0
    property Item previous: null

    signal closed()

    readonly property bool central: lane === LiveIsland.Center
    readonly property bool parted: sole && central
    readonly property bool mirrored: LayoutMirroring.enabled
    readonly property bool known: registry !== null && typeof registry === "object" && Array.isArray(registry.order)
    readonly property var order: known ? registry.order : []
    readonly property var entry: known && section !== "" && registry.entries[section] !== undefined ? registry.entries[section] : null
    readonly property string heading: entry !== null ? entry.name : accessibleName
    // A section the shell opens itself has no close button in the header: its cards carry their own close,
    // and Escape or a click outside still closes the island.
    readonly property bool closable: entry === null || entry.hidden !== true
    readonly property bool effects: Theme.ui.effects === "full"
    readonly property bool animated: Theme.ui.motion === "normal" && Theme.ui.effects !== "none"
    readonly property bool moving: motion.running
    readonly property bool blurred: moving && effects
    readonly property real shown: Math.max(0, progress)
    readonly property real settled: Math.min(1, shown)
    readonly property real inset: Theme.component.barPanel.floatingInset
    readonly property real openWidth: Math.min(central ? Theme.component.island.openWidthCenter
        : Theme.component.island.openWidthSide, width - inset - inset)
    readonly property real openHeight: Theme.component.island.buttonSize + content.height + Theme.component.island.paddingEnd
    readonly property bool fromStart: (lane === LiveIsland.Start) !== mirrored
    readonly property real wantedX: central ? origin.x + ((origin.width - openWidth) >> 1)
        : fromStart ? origin.x : origin.x + origin.width - openWidth
    readonly property real openX: Math.max(inset, Math.min(width - inset - openWidth, wantedX))
    readonly property real openY: placement === LiveIsland.Top ? origin.y : origin.y + origin.height - openHeight
    readonly property real bodyX: origin.x + (openX - origin.x) * shown
    readonly property color surfaceTop: Theme.color.island.bg
    readonly property color surfaceEnd: Qt.rgba(surfaceTop.r, surfaceTop.g, surfaceTop.b,
        effects ? 1 - (1 - Theme.effects.opacity.island) * settled : 1)
    readonly property list<Item> shapes: !buttons.several ? [body] : parted ? [body, buttons, under, beside] : [body, buttons, under]
    readonly property alias surface: body

    // The margin from the leading edge that puts an item of `span` at the visual place `at`: anchors mirror.
    function lead(at, span) {
        return mirrored ? width - at - span : at
    }

    function has(id) {
        return known && registry.entries[id] !== undefined
    }

    // The island a section is in now: its home, or the centre while its home is not on the bar.
    function placeOf(wanted) {
        if (!has(wanted))
            return ""
        const declared = registry.entries[wanted].home
        return typeof declared === "string" && present[declared] === true ? declared : "center"
    }

    function nameOf(id) {
        return has(id) ? registry.entries[id].name : accessibleName
    }

    function iconOf(id) {
        return has(id) ? registry.entries[id].icon : IconSet.missing
    }

    // Whether a section is at home in this island; the centre also has those of an island that is away.
    function owns(wanted) {
        return has(wanted) && registry.entries[wanted].home === home
    }

    // Where the round button of a section stands: in the column with the sections of the islands that are
    // away, in the column with the island's own, or under the middle of the central island, when the section
    // asks for that (`below`).
    function groupOf(wanted) {
        if (!owns(wanted))
            return LiveIsland.Away
        return central && registry.entries[wanted].below === true ? LiveIsland.Below : LiveIsland.Own
    }

    // A section that is shown only when the shell opens it (a notification in the centre): it has no round
    // button, and while it is shown no other button is offered.
    function hidden(wanted) {
        return has(wanted) && registry.entries[wanted].hidden === true
    }

    function offers(wanted) {
        return has(wanted) && placeOf(wanted) === home
    }

    function run(target) {
        motion.stop()
        if (!animated) {
            progress = target
            arrived()
            return
        }
        motion.from = progress
        motion.to = target
        motion.start()
    }

    function arrived() {
        if (!opened && progress === 0)
            closed()
    }

    function show(wanted) {
        if (!offers(wanted))
            return false
        if (!opened)
            previous = Window.activeFocusItem
        section = wanted
        opened = true
        run(1)
        aim()
        return true
    }

    // Back in the island at once, without motion and without `closed()`: another island takes the surface.
    function snap() {
        motion.stop()
        opened = false
        progress = 0
    }

    function shut() {
        if (!opened && progress === 0)
            return
        opened = false
        if (previous !== null)
            previous.forceActiveFocus()
        previous = null
        run(0)
    }

    function aim() {
        if (closable)
            close.forceActiveFocus()
        else
            body.forceActiveFocus()
    }

    // The focus leaves a close button that goes away with the section.
    onClosableChanged: if (opened) aim()

    // Another section of this island: the content is swapped in place, the island stays open.
    function choose(wanted) {
        if (offers(wanted))
            section = wanted
    }

    Accessible.role: Accessible.Grouping
    Accessible.name: accessibleName

    NumberAnimation {
        id: motion
        target: island
        property: "progress"
        duration: Theme.motion.duration.island
        easing.type: Easing.BezierSpline
        easing.bezierCurve: Theme.motion.easing.island.concat([1, 1])
        onFinished: island.arrived()
    }

    // A click beside the open island closes it. A host with window surfaces gives this area to the windows.
    MouseArea {
        anchors.fill: parent
        enabled: island.opened
        onPressed: island.shut()
    }

    Loader {
        anchors.fill: body
        active: island.effects && island.shown > 0
        sourceComponent: Item {
            Rectangle {
                id: outline
                anchors.fill: parent
                radius: body.radius
                visible: false
                layer.enabled: true
            }
            MultiEffect {
                anchors.fill: parent
                source: outline
                opacity: island.settled
                shadowEnabled: true
                shadowColor: Theme.effects.elevation["4"].color
                shadowHorizontalOffset: Theme.effects.elevation["4"].offsetX
                shadowVerticalOffset: Theme.effects.elevation["4"].offsetY
                blurMax: Theme.effects.elevation["4"].blur
                shadowBlur: 1
                maskEnabled: true
                maskInverted: true
                maskSource: outline
            }
        }
    }

    Rectangle {
        id: body

        property string accessibleName: island.heading

        anchors.left: parent.left
        anchors.leftMargin: island.lead(island.bodyX, width)
        y: island.origin.y + (island.openY - island.origin.y) * island.shown
        width: island.origin.width + (island.openWidth - island.origin.width) * island.shown
        height: island.origin.height + (island.openHeight - island.origin.height) * island.shown
        // A radius above half of the height is drawn as a capsule, so closed the ends are fully round.
        radius: island.origin.height + (Theme.component.island.openRadius - island.origin.height) * island.settled
        visible: island.shown > 0
        clip: true
        gradient: Gradient {
            GradientStop { position: 0; color: island.surfaceTop }
            GradientStop { position: Theme.component.island.fadeStart; color: island.surfaceTop }
            GradientStop { position: 1; color: island.surfaceEnd }
        }

        Accessible.role: Accessible.Dialog
        Accessible.name: accessibleName
        Keys.onEscapePressed: island.shut()

        // Takes the clicks on the surface, so they do not close it.
        MouseArea { anchors.fill: parent }

        Item {
            id: page

            width: island.openWidth
            height: island.openHeight
            anchors.horizontalCenter: parent.horizontalCenter
            y: island.placement === LiveIsland.Top ? 0 : parent.height - height
            opacity: island.settled * island.settled
            layer.enabled: island.blurred
            layer.effect: MultiEffect {
                blurEnabled: true
                blur: 1 - island.settled
                blurMax: Theme.effects.blur.panel
            }

            Text {
                objectName: "title"
                anchors.left: parent.left
                anchors.leftMargin: Theme.component.island.padding
                anchors.right: island.closable ? close.left : parent.right
                anchors.rightMargin: island.closable ? Theme.space.m : Theme.component.island.padding
                height: Theme.component.island.buttonSize
                verticalAlignment: Text.AlignVCenter
                horizontalAlignment: Text.AlignLeft
                elide: Text.ElideRight
                text: island.heading
                color: Theme.color.island.primary
                font.family: Theme.type.family.sans
                font.pixelSize: Theme.type.size.bodyL
                font.weight: Math.max(1, Theme.type.weight.semibold)
            }

            Rectangle {
                id: close

                readonly property color ink: Theme.color.island.secondary
                property string accessibleName: I18n.t("island-close")

                objectName: "close"
                visible: island.closable
                anchors.right: parent.right
                anchors.rightMargin: Theme.component.island.padding - Theme.space.s
                y: (Theme.component.island.buttonSize - height) >> 1
                width: Theme.component.island.closeSize
                height: Theme.component.island.closeSize
                radius: Theme.radius.s
                color: closeHover.hovered ? Theme.color.island.hover : "transparent"
                border.width: activeFocus ? Theme.component.barPanel.border.width + Theme.component.barPanel.border.width : 0
                border.color: Theme.color.island.focus
                activeFocusOnTab: true

                Accessible.role: Accessible.Button
                Accessible.name: accessibleName
                Accessible.onPressAction: island.shut()
                Keys.onReturnPressed: island.shut()
                Keys.onSpacePressed: island.shut()

                Icon {
                    anchors.centerIn: parent
                    name: "x"
                    size: Icon.S
                    color: close.ink
                }

                HoverHandler { id: closeHover }

                MouseArea {
                    anchors.fill: parent
                    onClicked: island.shut()
                }
            }

            Loader {
                id: content

                anchors.left: parent.left
                anchors.leftMargin: Theme.component.island.padding
                y: Theme.component.island.buttonSize
                width: parent.width - Theme.component.island.padding - Theme.component.island.padding
                height: item ? (item as Item).implicitHeight : 0
                sourceComponent: island.entry !== null ? island.entry.content : null
            }
        }
    }

    component SectionButton: Rectangle {
        id: button

        required property string modelData
        // The island, and which of its groups this button is in (`LiveIsland.groupOf`).
        required property var host
        required property int group
        required property bool several
        // The island goes before its buttons do.
        readonly property bool live: host !== null
        readonly property bool offered: live && host.offers(modelData) && host.groupOf(modelData) === group
            && !host.hidden(modelData) && !host.hidden(host.section)
        readonly property bool current: live && host.section === modelData
        property bool counted: false
        property string accessibleName: live ? host.nameOf(modelData) : modelData

        // One more or one less button is offered.
        signal listed(int change)

        function choose() {
            host.choose(modelData)
        }

        function count(on) {
            if (on === counted)
                return
            counted = on
            listed(on ? 1 : -1)
        }

        onOfferedChanged: count(offered)
        Component.onCompleted: count(offered)
        Component.onDestruction: count(false)

        objectName: offered ? "button-" + modelData : ""
        visible: offered && several
        width: Theme.component.island.buttonSize
        height: Theme.component.island.buttonSize
        radius: height >> 1
        color: Theme.color.island.bg
        border.width: activeFocus ? Theme.component.barPanel.border.width + Theme.component.barPanel.border.width
            : Theme.component.barPanel.border.width
        border.color: activeFocus ? Theme.color.island.focus
            : current ? Theme.color.island.lineStrong : Theme.color.island.line
        activeFocusOnTab: true

        Accessible.role: Accessible.Button
        Accessible.name: accessibleName
        Accessible.onPressAction: choose()
        Keys.onReturnPressed: choose()
        Keys.onSpacePressed: choose()

        Rectangle {
            anchors.fill: parent
            radius: parent.radius
            color: Theme.color.island.hover
            visible: buttonHover.hovered
        }

        Icon {
            anchors.centerIn: parent
            name: button.live ? button.host.iconOf(button.modelData) : IconSet.missing
            size: Icon.M
            color: button.current ? Theme.color.island.primary : Theme.color.island.secondary
        }

        HoverHandler { id: buttonHover }

        MouseArea {
            anchors.fill: parent
            onClicked: button.choose()
        }
    }

    // The round buttons: one per section this island offers, when it offers several. Every section of the
    // registry has a button that counts itself in while it is offered; the column lays out those shown: the
    // sections that are here because their island is not on the bar, then the island's own. An island at a
    // side has only its own.
    Column {
        id: buttons

        property int count: 0
        readonly property bool several: count > 1
        readonly property real size: Theme.component.island.buttonSize
        // The free side: an island at the end has its buttons before it, one at the start after it; the
        // centre has them at its start side.
        readonly property real at: island.fromStart ? island.openX + island.openWidth + Theme.component.island.buttonGap
            : island.openX - Theme.component.island.buttonGap - size

        objectName: "buttons"
        anchors.left: parent.left
        anchors.leftMargin: island.lead(at, size)
        // Beyond the bar, so that no island of the bar is under a button.
        y: island.placement === LiveIsland.Top ? island.origin.y + island.origin.height + Theme.component.island.buttonGap
            : island.origin.y - Theme.component.island.buttonGap - height
        spacing: Theme.component.island.buttonPitch - size
        visible: island.opened && several
        opacity: island.settled

        Repeater {
            model: island.parted ? [] : island.order

            SectionButton {
                host: island
                group: LiveIsland.Away
                several: buttons.several
                onListed: change => buttons.count += change
            }
        }

        Repeater {
            model: island.order

            SectionButton {
                host: island
                group: LiveIsland.Own
                several: buttons.several
                onListed: change => buttons.count += change
            }
        }
    }

    // The only island of the bar: the sections that have a home elsewhere, at the side its own column is not.
    Column {
        id: beside

        readonly property real at: island.fromStart ? island.openX - Theme.component.island.buttonGap - buttons.size
            : island.openX + island.openWidth + Theme.component.island.buttonGap

        objectName: "beside"
        anchors.left: parent.left
        anchors.leftMargin: island.lead(at, buttons.size)
        y: buttons.y
        spacing: buttons.spacing
        visible: island.opened && buttons.several && island.parted
        opacity: island.settled

        Repeater {
            model: island.parted ? island.order : []

            SectionButton {
                host: island
                group: LiveIsland.Away
                several: buttons.several
                onListed: change => buttons.count += change
            }
        }
    }

    // Under the middle of the open central island: the section that asks for that place.
    Row {
        id: under

        objectName: "under"
        anchors.horizontalCenter: body.horizontalCenter
        y: island.placement === LiveIsland.Top ? body.y + body.height + Theme.component.island.buttonGap
            : body.y - Theme.component.island.buttonGap - height
        spacing: Theme.component.island.buttonPitch - Theme.component.island.buttonSize
        visible: island.opened && buttons.several
        opacity: island.settled
        LayoutMirroring.enabled: false

        Repeater {
            model: island.order

            SectionButton {
                host: island
                group: LiveIsland.Below
                several: buttons.several
                onListed: change => buttons.count += change
            }
        }
    }
}
