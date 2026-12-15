.pragma library

function shorten(label) {
    return label.length > 8 ? label.slice(0, 8) : label
}
