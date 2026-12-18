import QtQml
import Quickshell
import Rachi.Shell.Plugins

// Run by tools/rachi/tests/shell_plugins.rs under Quickshell (offscreen): the plugin host with the command the test
// gives, and one PROBE line per generation loaded or released. The plugins print their own lines.
ShellRoot {
    PluginHost {
        command: JSON.parse(Quickshell.env("RACHI_PLUGIN_COMMAND"))
        releaseDelayMs: 300
        onAskedChanged: console.log("PROBE asked " + asked)
        onGenerationLoaded: generation => console.log("PROBE generation " + generation)
        onGenerationReleased: generation => console.log("PROBE released " + generation)
        onErrorChanged: console.log("PROBE error " + error)
    }
}
