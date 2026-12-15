import QtQuick
import Rachi.Ui

// Fixture host: fills Theme and I18n from a Theme.json-shaped file. The only `file:` read besides the
// future shell adapter (ui.md decision 7). Needs QML_XHR_ALLOW_FILE_READ=1 for the local read.
Item {
    id: host

    property var tokens: null
    property bool bindingFill: false
    property string error: ""
    readonly property var keyPaths: [
        "color.bg.base", "color.bg.raised", "color.fg.primary", "color.border.focus",
        "space.xs", "space.m", "space.xl", "radius.s", "radius.m",
        "type.family.sans", "type.size.body", "type.weight.medium",
        "motion.duration.fast", "motion.easing.standard", "effects.blur.panel",
        "component.barPanel.height.m", "ui.scheme", "ui.effects", "ui.motion"
    ]

    function readText(url) {
        const request = new XMLHttpRequest()
        request.open("GET", url, false)
        request.send()
        return request.responseText
    }

    function readJson(url) {
        return JSON.parse(readText(url))
    }

    function valueAt(root, path) {
        return path.split(".").reduce((node, part) => node === undefined || node === null ? undefined : node[part], root)
    }

    function validate(parsed) {
        const missing = keyPaths.filter(path => valueAt(parsed, path) === undefined)
        if (missing.length > 0)
            throw new Error("theme key missing: " + missing.join(", "))
    }

    function fillByCall(parsed) {
        validate(parsed)
        for (const path of keyPaths) {
            const parts = path.split(".")
            valueAt(Theme, parts.slice(0, -1).join("."))[parts[parts.length - 1]] = valueAt(parsed, path)
        }
    }

    function load(url) {
        try {
            const parsed = readJson(url)
            validate(parsed)
            tokens = parsed
            if (!bindingFill)
                fillByCall(parsed)
            error = ""
            return true
        } catch (failure) {
            error = failure.message
            return false
        }
    }

    Binding { when: host.bindingFill; target: Theme.color.bg; property: "base"; value: host.valueAt(host.tokens, "color.bg.base") }
    Binding { when: host.bindingFill; target: Theme.color.fg; property: "primary"; value: host.valueAt(host.tokens, "color.fg.primary") }
    Binding { when: host.bindingFill; target: Theme.space; property: "m"; value: host.valueAt(host.tokens, "space.m") }
    Binding { when: host.bindingFill; target: Theme.component.barPanel.height; property: "m"; value: host.valueAt(host.tokens, "component.barPanel.height.m") }
    Binding { when: host.bindingFill; target: Theme.ui; property: "scheme"; value: host.valueAt(host.tokens, "ui.scheme") }
}
