.pragma library

// One line of everything the probe shows; the fixture host and Rachi.Core print the same line.
function take(step, ok, probe) {
    return "SNAPSHOT " + JSON.stringify({
        step: step,
        ok: ok,
        base: probe.nestedBase.toString(),
        space: probe.nestedSpace,
        scheme: probe.scheme,
        label: probe.label,
        windowSurfaces: probe.windowSurfaces
    })
}
