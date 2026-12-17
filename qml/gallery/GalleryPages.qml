import QtQml.Models

// The pages of the gallery: one per component of `Rachi.Ui` (spec 24, "a component without a page is not
// finished"). `component` is the type name in `qml/Rachi/Ui/qmldir`; tst_gallery.qml holds the two lists
// against each other. `page` is the file under pages/ that shows the component in all its states; `Rtl` draws
// nothing of its own and has none.
ListModel {
    ListElement { component: "Rtl"; page: "" }
    ListElement { component: "Icon"; page: "IconPage.qml" }
    ListElement { component: "BarPanel"; page: "BarPanelPage.qml" }
    ListElement { component: "LiveIsland"; page: "LiveIslandPage.qml" }
    ListElement { component: "IslandToggle"; page: "IslandTogglePage.qml" }
    ListElement { component: "IslandLevel"; page: "IslandLevelPage.qml" }
    ListElement { component: "Badge"; page: "BadgePage.qml" }
}
