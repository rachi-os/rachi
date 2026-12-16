import QtQuick
import "../experiments" as Experiments
import "../../apps/rachi-shell/Rachi/Shell/Theme" as ShellTheme

// Test host of the whole theme: fills `Theme` with the base built from design/tokens
// (qml/gallery/fixtures/theme, kept equal to the build by crates/rachi-theme) through the generated
// `ThemeFill`, the way the shell's host does (the fill also turns the alpha notation of colours). Not shipped. The file is read by the fixture host.
Item {
    id: fixture

    Experiments.FixtureHost { id: reader }
    ShellTheme.ThemeFill { id: filler }

    function readText(url) {
        return reader.readText(url)
    }

    // Every path of the nested theme, groups included: the generated fill reads the ones it names.
    function flatten(prefix, node, found) {
        for (const name of Object.keys(node)) {
            const path = prefix === "" ? name : prefix + "." + name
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
