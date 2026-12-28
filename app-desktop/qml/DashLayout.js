// The dashboard's grid in pixels (docs/10 §10.3, §10.6, §10.12), the tiles' own small helpers,
// and the call to the dashboards' rules, which are the core's (`rule` below): pure functions, no
// QML, so they're tested on their own (app-desktop/tests/tst_dashlayout.qml).
//
// A dashboard is {id, name, layouts: [{cols, rows, tiles: [{id, type, x, y, w, h, ...}]}]}: each
// layout as arranged on a grid of cols x rows cells. Shown on a grid of another size, a layout
// is worked out for that size (fit) without changing the saved one, so dragging a window's edge
// never spoils a layout and going back to the old size brings back exactly what was arranged.
.pragma library

// A cell is about 1 cm on the screen (docs/10 §10.3), never smaller than a finger's 9 mm.
var CELL_MM = 10

// The grid for a page of width x height pixels at pxPerMm: whole cells of about CELL_MM,
// stretched a little so they fill the page exactly ("a bigger window has more cells, not
// bigger ones"). At least 1 x 1.
function grid(width, height, pxPerMm) {
    var cell = Math.max(1, CELL_MM * pxPerMm)
    var cols = Math.max(1, Math.floor(width / cell))
    var rows = Math.max(1, Math.floor(height / cell))
    return { "cols": cols, "rows": rows, "cellW": width / cols, "cellH": height / rows }
}

// The grid a dashboard is on (in place of scaling it to fit):
// `screen`'s cells, as many as the screen has, or as far as any tile reaches when that's farther,
// so a dashboard made on a bigger screen is all there, past this one's edges.
function fullGrid(screen, layout) {
    var cols = screen.cols, rows = screen.rows
    ;((layout && layout.tiles) || []).forEach(function (t) { cols = Math.max(cols, t.x + t.w); rows = Math.max(rows, t.y + t.h) })
    return { "cols": cols, "rows": rows, "cellW": screen.cellW, "cellH": screen.cellH }
}

// How far a layout's tiles reach, [cols, rows] (at least one cell each way).
function reach(layout) {
    var cols = 1, rows = 1
    ;((layout && layout.tiles) || []).forEach(function (t) { cols = Math.max(cols, t.x + t.w); rows = Math.max(rows, t.y + t.h) })
    return [cols, rows]
}

// Whether a layout's tiles stop short of `screen`'s edges, so "Fill the screen"
// would stretch them; a layout with no tiles never does.
function stretches(screen, layout) {
    if (!layout || !layout.tiles || layout.tiles.length === 0) return false
    var r = reach(layout)
    return r[0] < screen.cols || r[1] < screen.rows
}

// The grid such a layout is stretched on: along a way its tiles stop short, only as many cells as
// they reach, each wider (or taller) so they meet the screen's edge; along the other, as fullGrid.
function stretchedGrid(screen, layout) {
    var r = reach(layout), full = fullGrid(screen, layout)
    var across = r[0] < screen.cols, down = r[1] < screen.rows
    return { "cols": across ? r[0] : full.cols, "rows": down ? r[1] : full.rows,
             "cellW": across ? screen.cellW * screen.cols / r[0] : screen.cellW,
             "cellH": down ? screen.cellH * screen.rows / r[1] : screen.cellH }
}

// Which part of a `full` grid bigger than `screen` shows: the cell at the screen's top left,
// [x, y], kept so the screen stays on the grid. Anything not a pair of numbers: [0, 0].
function clampOffset(o, full, screen) {
    var x = o && typeof o[0] === "number" ? Math.round(o[0]) : 0
    var y = o && typeof o[1] === "number" ? Math.round(o[1]) : 0
    return [Math.max(0, Math.min(x, full.cols - screen.cols)), Math.max(0, Math.min(y, full.rows - screen.rows))]
}

// The dashboards' rules are the core's (chartcore dash.rs), shared with the
// Android app: kinds of tile and their sizes, where a tile fits, the Default and Anchoring
// dashboards, the list's changes, names for values. `rule(core, "free", {...})`, the
// operations by the names there: the answer, null for a bad call.
function rule(core, op, args) {
    var r = core.dashCall(op, JSON.stringify(args || {}))
    return r ? JSON.parse(r).r : null
}

// One arrangement a dashboard, never laid out again: the tiles keep their cells from the top left at
// every window size. A bigger window shows blank space right and below; a smaller one cuts the
// dashboard off at its edge: a tile across the edge is shown cut (bisected), and whole while
// editing (never shrunk by a tap); one past it isn't shown, and is kept.

// A tile, copied, its fields as they are.
function copyTile(t) {
    var c = {}
    for (var k in t) c[k] = t[k]
    return c
}

// The seconds a tile may average its value over (the core's, averages.rs).
var AVERAGES = [5, 10, 30]

// A value (one of the core's `boatValues`) as a tile averaging over `seconds` shows it; 0, or no
// average yet, is the value itself. Its lowest and highest stay the value's own.
function averaged(v, seconds) {
    var a = v && v.averages && seconds ? v.averages[seconds] : undefined
    return typeof a === "number" ? Object.assign({}, v, { "value": a }) : v
}

// The angle and speed of the true wind to show (the core's choice, wind.rs: over the water, else
// over the ground), of its `boatValues`; `ground`: they're over the ground.
function trueWind(values) {
    var of = function (kind) { return values.find(function (v) { return v.true_wind && v.kind === kind }) }
    var angle = of("angle"), speed = of("speed")
    return { "angle": angle, "speed": speed,
             "ground": [angle, speed].some(function (v) { return !!v && v.path.endsWith("Ground") }) }
}

// Who worked out the values a tile shows (FR-DAT-015), for the mark in its corner: "openwater",
// "signalk", or "" where they're from the instruments, or there are none to show.
function markOf(values) {
    var by = values.filter(function (v) { return !!v && v.value !== null }).map(function (v) { return v.origin })
    return by.indexOf("openwater") >= 0 ? "openwater" : by.indexOf("signalk") >= 0 ? "signalk" : ""
}

// The values a tile shows, of `values`, whose maker its mark tells: a wind tile's own wind, not
// the other one beside it.
function markedValues(type, shape, source, path, also, values) {
    var at = function (p) { return values.find(function (v) { return v.path === p }) }
    if (type === "number" || type === "percent") return [at(path)]
    if (type === "direction") return also ? [at(path), at(also)] : [at(path)]
    if (type !== "wind") return []
    var t = trueWind(values)
    var a = [at("environment.wind.angleApparent"), at("environment.wind.speedApparent")]
    return shape === "compass" || source === "both" ? a.concat([t.angle, t.speed]) : source === "true" ? [t.angle, t.speed] : a
}

// The usual values a number tile's list offers while the boat doesn't send them: speed, course
// and depth, which most boats have. A tile shows "--" until its value comes.
var FALLBACK_VALUES = ["navigation.speedOverGround", "navigation.courseOverGroundTrue",
                       "environment.depth.belowTransducer", "navigation.headingTrue"]

// A latitude (`isLat`) or longitude as a position tile writes it: "dm" degrees and decimal minutes
// as the chart's tap card does ("47°40.912′ N"), "dms" with seconds ("47°40′54.7″ N"), "dd"
// decimal degrees ("47.68187° N"). "--" when there's none.
function positionText(v, isLat, fmt) {
    if (typeof v !== "number" || isNaN(v)) return "--"
    var side = isLat ? (v < 0 ? "S" : "N") : (v < 0 ? "W" : "E")
    var a = Math.abs(v)
    var width = isLat ? 2 : 3
    var pad = function (n, w) { var s = String(n); while (s.length < w) s = "0" + s; return s }
    if (fmt === "dd") return a.toFixed(5) + "° " + side
    var deg = Math.trunc(a)
    if (fmt === "dms") {
        var secs = Math.round((a - deg) * 36000) / 10
        if (secs >= 3600) { deg += 1; secs -= 3600 }
        var m = Math.floor(secs / 60), s = secs - m * 60
        return pad(deg, width) + "°" + pad(m, 2) + "′" + (s < 10 ? "0" : "") + s.toFixed(1) + "″ " + side
    }
    var min = Math.round((a - deg) * 60000) / 1000
    if (min >= 60) { deg += 1; min -= 60 }
    return pad(deg, width) + "°" + (min < 10 ? "0" : "") + min.toFixed(3) + "′ " + side
}

// A latitude (`isLat`) or longitude typed by hand (the anchor tile), in any of
// the ways it's usually written: "47 41.107 N", "47°41.107′ N", "47 41 06.4 N", "47.6851",
// "-122.5", "122°30.049'W", "N 47 41.107". The degrees, minutes and seconds are numbers split by
// spaces or marks; the side is a letter (N/S, E/W) or a minus. NaN when it isn't one, or is out
// of range.
function parseCoord(text, isLat) {
    var s = String(text || "").trim().toUpperCase()
    if (s === "") return NaN
    var sign = 1
    var sides = isLat ? "NS" : "EW"
    var m = s.match(/[NSEW]/g)
    if (m) {
        if (m.length > 1 || sides.indexOf(m[0]) < 0) return NaN
        // First or last, not between the numbers.
        if (!/^[NSEW]|[NSEW]$/.test(s)) return NaN
        if (m[0] === "S" || m[0] === "W") sign = -1
        s = s.replace(/[NSEW]/, " ")
    }
    if (/^\s*-/.test(s)) {
        if (sign < 0) return NaN
        sign = -1
        s = s.replace("-", " ")
    }
    // Commas as decimal points (European keyboards), the degree, minute and second marks as
    // spaces.
    s = s.replace(/,/g, ".").replace(/[°º'′’"″”:]/g, " ").trim()
    if (!/^\d+(\.\d+)?(\s+\d+(\.\d+)?){0,2}$/.test(s)) return NaN
    var parts = s.split(/\s+/).map(Number)
    // Minutes and seconds under 60; only the last part may have a fraction.
    for (var i = 1; i < parts.length; i++) if (parts[i] >= 60) return NaN
    for (var j = 0; j < parts.length - 1; j++) if (parts[j] % 1 !== 0) return NaN
    var v = parts[0] + (parts.length > 1 ? parts[1] / 60 : 0) + (parts.length > 2 ? parts[2] / 3600 : 0)
    if (v > (isLat ? 90 : 180)) return NaN
    return sign * v
}

// The anchor tile's picture: metres from the anchor (east, north) of a point, flat-earth, which
// is exact enough over an anchorage; the longitudes' difference taken the short way round, so an
// anchorage on the 180° meridian draws too.
function anchorOffset(anchorLat, anchorLon, lat, lon) {
    var r = 6371008.8 * Math.PI / 180
    var dLon = ((lon - anchorLon) % 360 + 540) % 360 - 180
    return [dLon * r * Math.cos(anchorLat * Math.PI / 180), (lat - anchorLat) * r]
}
// How many metres the tile's half-width shows: the alarm circle with a margin, more when the boat
// or its trail are outside it, so they stay in the picture.
function anchorSpan(radius, farthest) {
    return Math.max(radius * 1.15, farthest * 1.1, 1)
}

// The anchor's adjusting picture is turned so the boat's bow is up: an offset [east, north] in
// metres as [right, up] on the screen, for a bow of `bowDeg`.
function bowUp(offset, bowDeg) {
    var b = bowDeg * Math.PI / 180
    return [offset[0] * Math.cos(b) - offset[1] * Math.sin(b), offset[0] * Math.sin(b) + offset[1] * Math.cos(b)]
}
// [lat, lon] moved `metres` towards `bearingDeg` (flat-earth: fine for a few metres).
function movedBy(lat, lon, bearingDeg, metres) {
    var b = bearingDeg * Math.PI / 180
    var r = 6371008.8 * Math.PI / 180
    var to = lon + metres * Math.sin(b) / (r * Math.cos(lat * Math.PI / 180))
    return [lat + metres * Math.cos(b) / r, (to % 360 + 540) % 360 - 180]
}

// ---- The sun and moon tiles, from the core's sky (sky.rs). ----
// The first event of `kind` from `from` (unix s) to `to`, its time; NaN if none.
function eventIn(events, kind, from, to) {
    for (var i = 0; i < (events || []).length; i++) {
        var e = events[i]
        if (e.kind === kind && e.unix >= from && e.unix < to) return e.unix
    }
    return NaN
}
// The next sunrise or sunset after `now`: {kind, unix}, or null.
function nextSunEvent(events, now) {
    for (var i = 0; i < (events || []).length; i++) {
        var e = events[i]
        if ((e.kind === "sunrise" || e.kind === "sunset") && e.unix > now) return e
    }
    return null
}
// The moon's phase in words, from where it is in its month (0 new, 0.5 full): the four main
// phases for about a day either side, the in-between ones otherwise.
function moonName(age) {
    var a = ((age % 1) + 1) % 1
    var near = function (x) { return Math.abs(a - x) < 0.034 || Math.abs(a - x - 1) < 0.034 }
    if (near(0)) return "New moon"
    if (near(0.25)) return "First quarter"
    if (near(0.5)) return "Full moon"
    if (near(0.75)) return "Last quarter"
    if (a < 0.25) return "Waxing crescent"
    if (a < 0.5) return "Waxing gibbous"
    if (a < 0.75) return "Waning gibbous"
    return "Waning crescent"
}
// ---- The sun path and day-and-night tiles, from the sky's sun_path: the
// sun's height every `step` seconds from `from`. ----
// The day from `start` to `end` (unix s): [{t, alt}], its ends interpolated, so a curve or a bar
// goes edge to edge. [] if the path doesn't cover it.
function sunPathIn(path, from, step, start, end) {
    var heightAt = function (t) {
        var x = (t - from) / step
        var i = Math.floor(x)
        if (i < 0 || i + 1 >= (path || []).length) return NaN
        return path[i] + (path[i + 1] - path[i]) * (x - i)
    }
    var out = []
    if (isNaN(heightAt(start)) || isNaN(heightAt(end))) return out
    out.push({ "t": start, "alt": heightAt(start) })
    for (var k = Math.ceil((start - from) / step); from + k * step < end; k++) {
        var t = from + k * step
        if (t > start) out.push({ "t": t, "alt": path[k] })
    }
    out.push({ "t": end, "alt": heightAt(end) })
    return out
}
// How light it is with the sun this high: "day" (any of it up, as sunrise counts it), "civil" and
// "nautical" twilight, or "night".
function lightAt(alt) {
    return alt > -0.833 ? "day" : alt > -6 ? "civil" : alt > -12 ? "nautical" : "night"
}
// The day as stretches of the same light: [{light, from, to}], each change put where the sun
// crosses that height, between two samples in proportion. Between two samples it may cross more
// than one (quickly, near the equator): each gets its own stretch, in order.
function lightStretches(samples) {
    var edges = [-0.833, -6, -12]
    var out = []
    for (var i = 0; i < (samples || []).length; i++) {
        var s = samples[i]
        if (out.length === 0) { out.push({ "light": lightAt(s.alt), "from": s.t, "to": s.t }); continue }
        var p = samples[i - 1]
        var crossings = []
        for (var e = 0; e < edges.length; e++) {
            var h = edges[e]
            if ((p.alt - h) * (s.alt - h) < 0 || (s.alt === h && p.alt !== h))
                crossings.push(p.t + (s.t - p.t) * (h - p.alt) / (s.alt - p.alt))
        }
        crossings.sort(function (x, y) { return x - y })
        for (var c = 0; c < crossings.length; c++) {
            // The light just after this crossing: the sun's height a moment later.
            var t = crossings[c]
            var after = c + 1 < crossings.length ? (t + crossings[c + 1]) / 2 : s.t
            var alt = p.alt + (s.alt - p.alt) * (after - p.t) / (s.t - p.t)
            var light = lightAt(alt)
            var last = out[out.length - 1]
            if (light === last.light) continue
            last.to = t
            out.push({ "light": light, "from": t, "to": t })
        }
        out[out.length - 1].to = s.t
    }
    return out
}
// The highest the sun gets in `samples`: {t, alt}, or null.
function highestOf(samples) {
    var best = null
    for (var i = 0; i < (samples || []).length; i++)
        if (best === null || samples[i].alt > best.alt) best = samples[i]
    return best
}

// A length of time in words: "8 h 25 min", "45 min".
function hoursText(seconds) {
    var m = Math.max(0, Math.round(seconds / 60))
    var h = Math.floor(m / 60)
    return h > 0 ? h + " h " + (m % 60) + " min" : m + " min"
}

// Whether a value's short label is a real abbreviation worth showing beside its name in a list
// ("SOG" for Speed over ground), not its name again in capitals ("FUEL" for Fuel level, "HOUSE %"
// for House battery charge read as wrong): some word of it isn't in the
// name.
function isAbbreviation(short, name) {
    var words = function (s) { return String(s).toUpperCase().split(/[^A-Z0-9]+/).filter(function (w) { return w !== "" }) }
    var inName = words(name)
    var mine = words(short)
    return mine.length > 0 && mine.some(function (w) { return inName.indexOf(w) < 0 })
}

// The most bars a bars tile shows.
var MAX_BARS = 10

// A bar's limit as words: "Below 25 %", "No highlight".
function limitText(limit) {
    if (!limit || !limit.side) return "No highlight"
    return (limit.side === "below" ? "Below " : "Above ") + Math.round(limit.level) + " %"
}

// A bar's name, short enough to sit under a narrow bar: what it's the level of ("Fresh water
// level" is "Fresh water", "House state of charge" is "House").
function barLabel(name) {
    var s = String(name).replace(/ (current )?level$/i, "").replace(/ state of charge$/i, "")
    return s === "" ? String(name) : s
}
