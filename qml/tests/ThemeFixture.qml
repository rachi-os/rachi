import QtQuick
import "../experiments" as Experiments
import "../../apps/rachi-shell/Rachi/Shell/Theme" as ShellTheme

// Test host of the whole theme: fills `Theme` with the base built from design/tokens
// (qml/gallery/fixtures/theme, kept equal to the build by crates/rachi-theme) through the generated
// `ThemeFill`, the way the shell's host does. Not shipped. The file is read by the fixture host.
Item {
    id: fixture

    Experiments.FixtureHost { id: reader }
    ShellTheme.ThemeFill { id: filler }

    function readText(url) {
        return reader.readText(url)
    }

    // Theme.json writes a colour with alpha as #RRGGBBAA, QML reads eight digits as #AARRGGBB. Nothing between
    // the file and the singleton turns one into the other yet (the shell's host has the same gap), so this
    // test host does it, for the pictures to show the colours the tokens mean.
    function forQml(value) {
        return typeof value === "string" && /^#[0-9a-f]{8}$/i.test(value) ? "#" + value.slice(7) + value.slice(1, 7) : value
    }

    // Every path of the nested theme, groups included: the generated fill reads the ones it names.
    function flatten(prefix, node, found) {
        for (const name of Object.keys(node)) {
            const path = prefix === "" ? name : prefix + "." + name
            node[name] = forQml(node[name])
            found[path] = node[name]
            if (node[name] !== null && typeof node[name] === "object" && !Array.isArray(node[name]))
                flatten(path, node[name], found)
        }
        return found
    }

    function load(scheme, effects) {
        const theme = reader.readJson(Qt.resolvedUrl("../gallery/fixtures/theme/Theme-" + scheme + ".json"))
        theme.ui.effects = effects === undefined ? "none" : effects
        filler.fill(flatten("", theme, {}))
    }
}
