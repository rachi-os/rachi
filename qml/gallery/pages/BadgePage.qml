pragma ComponentBehavior: Bound
import QtQuick
import Rachi.Ui

// Gallery page of `Badge` (24.14): every tone at both sizes with a number below, at and above the limit, the
// dots, and the mark on its carriers: at the end of a row and on the end corner of an icon. A zero is hidden.
Item {
    id: page

    readonly property var tones: [Badge.Neutral, Badge.Accent, Badge.Success, Badge.Warning, Badge.Danger]

    implicitWidth: 480
    implicitHeight: column.implicitHeight + 2 * Theme.space.xl

    Rectangle {
        anchors.fill: parent
        color: Theme.color.bg.base
    }

    component Caption: Text {
        color: Theme.color.fg.secondary
        font.family: Theme.type.family.sans
        font.pixelSize: Theme.type.size.body
    }

    Column {
        id: column
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.top: parent.top
        anchors.margins: Theme.space.xl
        spacing: Theme.space.xl

        Repeater {
            model: [Badge.M, Badge.S]
            Column {
                id: sized
                required property int modelData
                spacing: Theme.space.m
                Repeater {
                    model: page.tones
                    Row {
                        id: toned
                        required property int modelData
                        spacing: Theme.space.l
                        Badge { tone: toned.modelData; size: sized.modelData; value: 3; anchors.verticalCenter: parent.verticalCenter }
                        Badge { tone: toned.modelData; size: sized.modelData; value: 99; max: 99; anchors.verticalCenter: parent.verticalCenter }
                        Badge { tone: toned.modelData; size: sized.modelData; value: 250; max: 99; anchors.verticalCenter: parent.verticalCenter }
                        Badge { tone: toned.modelData; size: sized.modelData; value: 1234; anchors.verticalCenter: parent.verticalCenter }
                        Badge { tone: toned.modelData; size: sized.modelData; value: 0; anchors.verticalCenter: parent.verticalCenter }
                        Badge { tone: toned.modelData; size: sized.modelData; kind: Badge.Dot; accessibleName: I18n.t("gallery-badge-new"); anchors.verticalCenter: parent.verticalCenter }
                    }
                }
            }
        }

        Rectangle {
            width: parent.width
            height: Theme.space.xl + Theme.space.xl + Theme.space.m
            radius: Theme.radius.s
            color: Theme.color.bg.raised
            Caption { text: I18n.t("gallery-badge-row"); anchors.left: parent.left; anchors.leftMargin: Theme.space.l; anchors.verticalCenter: parent.verticalCenter }
            Badge { tone: Badge.Accent; value: 12; anchors.right: parent.right; anchors.rightMargin: Theme.space.l; anchors.verticalCenter: parent.verticalCenter }
        }

        Row {
            spacing: Theme.space.xl + Theme.space.xl
            Item {
                width: bell.width
                height: bell.height
                Icon { id: bell; name: "bell"; size: Icon.L }
                Badge { tone: Badge.Danger; size: Badge.S; value: 3; anchors.horizontalCenter: parent.right; anchors.verticalCenter: parent.top }
            }
            Item {
                width: mic.width
                height: mic.height
                Icon { id: mic; name: "mic"; size: Icon.L }
                Badge { tone: Badge.Accent; kind: Badge.Dot; accessibleName: I18n.t("gallery-badge-new"); anchors.horizontalCenter: parent.right; anchors.verticalCenter: parent.top }
            }
        }
    }
}
