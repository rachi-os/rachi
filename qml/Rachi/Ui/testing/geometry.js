.pragma library

// Geometry helpers for qmltest: rectangles are plain {x, y, width, height} in the coordinates of `space`.

function rectIn(item, space) {
    const origin = item.mapToItem(space, 0, 0)
    return { x: origin.x, y: origin.y, width: item.width, height: item.height }
}

function contains(outer, inner) {
    return inner.x >= outer.x && inner.y >= outer.y
        && inner.x + inner.width <= outer.x + outer.width
        && inner.y + inner.height <= outer.y + outer.height
}

function overlaps(first, second) {
    return first.x < second.x + second.width && second.x < first.x + first.width
        && first.y < second.y + second.height && second.y < first.y + first.height
}

function atLeast(item, width, height) {
    return item.width >= width && item.height >= height
}

function hasState(item, name) {
    return item.state === name
}
