.pragma library

// The axes of the geometry matrix (17.2 view 1) and the product of them. Pure data: what can be applied
// to the host is decided by MatrixCase, which marks the cases it cannot apply as skipped.

const SCALES = [1, 1.5, 2]

// The only allowed pairs of language and direction (23.3); ru-RTL, en-XA-RTL and ar-XB-LTR are not taken.
const PAIRS = [
    { language: "ru", direction: "ltr" },
    { language: "en", direction: "ltr" },
    { language: "en-XA", direction: "ltr" },
    { language: "en", direction: "rtl" },
    { language: "ar-XB", direction: "rtl" }
]

function pairName(pair) {
    return pair.language + "-" + pair.direction
}

function cases(states, sizes) {
    const result = []
    for (const state of states)
        for (const size of sizes)
            for (const scale of SCALES)
                for (const pair of PAIRS)
                    result.push({ state: state, size: size, scale: scale, pair: pair, name: [state, size, scale + "x", pairName(pair)].join("/") })
    return result
}
