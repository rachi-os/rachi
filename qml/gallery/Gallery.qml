import QtQuick
import Rachi.Ui

// SKELETON of rachi-ui-gallery (spec 17.2): the list of its pages and nothing else. No design is decided here:
// one column of text, every colour, size and gap a token of `Theme`, every sentence a text of `I18n`. The
// host fills both singletons (a fixture in the tests) and sets `language`.
Rtl {
    id: gallery

    property alias pages: pageList.model
    readonly property alias titleText: title.text
    readonly property alias countText: count.text
    readonly property alias pageItems: pageList

    Rectangle {
        anchors.fill: parent
        color: Theme.color.bg.base
    }

    Column {
        anchors.fill: parent
        anchors.margins: Theme.space.m
        spacing: Theme.space.m

        Text {
            id: title
            width: parent.width
            text: I18n.t("gallery-title")
            color: Theme.color.fg.primary
            font.family: Theme.type.family.sans
            font.pixelSize: Theme.type.size.body
            font.weight: Theme.type.weight.medium
            wrapMode: Text.Wrap
        }

        Text {
            id: count
            width: parent.width
            text: I18n.t("gallery-pages", { count: pageList.count })
            color: Theme.color.fg.primary
            font.family: Theme.type.family.sans
            font.pixelSize: Theme.type.size.body
            wrapMode: Text.Wrap
        }

        Repeater {
            id: pageList
            model: GalleryPages {}

            Text {
                required property string component

                width: parent.width
                text: component
                color: Theme.color.fg.primary
                font.family: Theme.type.family.sans
                font.pixelSize: Theme.type.size.body
                wrapMode: Text.Wrap
            }
        }
    }
}
