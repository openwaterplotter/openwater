// What the strip at the top of the chart shows (as Android's StripCard.kt):
// up to 5 figures, chosen and kept on this device ("chart.strip"). Pure functions, no QML, so
// they're tested on their own (app-desktop/tests/tst_strip.qml); Main.qml feeds them the core's
// state and its unit texts.
.pragma library

var CHOICES = [
    { "id": "speed", "title": "Speed" },
    { "id": "course", "title": "Course" },
    { "id": "depth", "title": "Depth" },
    { "id": "wind", "title": "Wind" },
    { "id": "next_distance", "title": "Distance to route point" },
    { "id": "next_time", "title": "Time to route point" },
    // (VMG, as the route bar had it.)
    { "id": "next_vmg", "title": "VMG to route point" },
    { "id": "end_distance", "title": "Distance to route end" },
    { "id": "end_arrival", "title": "Estimated arrival time" }
]

// Places on the strip: 3 on a narrow chart, 5 on a wide one (Android's phone and tablet).
function most(wide) { return wide ? 5 : 3 }

// The figures chosen ("chart.strip", ids joined by commas); until chosen, Android's: the speed and
// the next route point's distance and time, and on a wide chart the end's too.
function ids(setting, wide) {
    return setting ? setting.split(",").filter(function (x) { return x !== "" })
                   : ["speed", "next_distance", "next_time"].concat(wide ? ["end_distance", "end_arrival"] : [])
}

// "0.52 nm" as ["0.52", "nm"]: the number big, the unit small.
function splitUnit(text) {
    var i = text.lastIndexOf(" ")
    return i > 0 && isNaN(Number(text.slice(i + 1))) ? [text.slice(0, i), text.slice(i + 1)] : [text, ""]
}

// A figure the core sent (null, when it can't tell, as the time while still, isn't one:
// isFinite(null) is true in JavaScript).
function known(x) { return typeof x === "number" && isFinite(x) }

// One figure as the strip shows it ({id, text, unit, point (the route point's number), flag (the
// end), label}): "—" when it has no value yet (no depth from the boat, no time to the route point
// while still), so what was chosen keeps its place and three chosen always show three.
// Null only for the route's figures when not following.
//   figures: the boat's own, {speed, course, depth, wind}, each {text, unit} or null.
//   route: the core's route; following: whether it's being followed.
//   fmt: Main.qml's unit texts, {nmText, speedText, durationText, clockText}.
function cell(id, figures, route, following, fmt) {
    var r = route || {}
    var hasNext = following && r.next !== undefined && r.next !== null
    function make(text, extra) {
        var t = splitUnit(text)
        return Object.assign({ "id": id, "text": t[0], "unit": t[1] }, extra || {})
    }
    function dash(extra) { return make("—", extra) }
    if (id === "speed" || id === "course" || id === "depth" || id === "wind")
        return figures[id] ? { "id": id, "text": figures[id].text, "unit": figures[id].unit } : dash()
    if (id === "next_distance")
        return !hasNext ? null : known(r.to_next && r.to_next.distance_m) ? make(fmt.nmText(r.to_next.distance_m), { "point": r.next + 1 })
                                                                           : dash({ "point": r.next + 1 })
    // "VMG" small before it, so it isn't taken for the boat's speed.
    if (id === "next_vmg") return !hasNext ? null : known(r.vmg_knots) ? make(fmt.speedText(r.vmg_knots), { "label": "VMG" }) : dash({ "label": "VMG" })
    if (id === "next_time") return !hasNext ? null : known(r.next_eta_s) ? { "id": id, "text": fmt.durationText(r.next_eta_s), "unit": "" } : dash()
    if (id === "end_distance") return !following ? null : known(r.remaining_m) ? make(fmt.nmText(r.remaining_m), { "flag": true }) : dash({ "flag": true })
    if (id === "end_arrival") return !following ? null : known(r.final_eta_s) ? { "id": id, "text": fmt.clockText(r.final_eta_s), "unit": "" } : dash()
    return null
}

// `ids` with `id` put in place `at` (of `most` places): one already elsewhere swaps with what was
// there; an empty place (past the end) takes it at the end; null clears the place.
function put(ids, at, id, most) {
    var out = ids.slice(0, most)
    if (id === null) { if (at < out.length) out.splice(at, 1); return out }
    var was = out.indexOf(id)
    if (at < out.length) {
        if (was >= 0) out[was] = out[at]
        out[at] = id
    } else {
        if (was >= 0) out.splice(was, 1)
        out.push(id)
    }
    return out
}
