// The direction tile's drawings (docs/10 §10.12): any
// value that is a direction (heading, course over ground, the wind's direction, the current's set)
// as a turning card, a north-up rose, one big number, a tape, or a mini rose in a small tile.
// Drawn on a canvas in the mockups' own coordinates and scaled to fit, like the wind's (WindArt.js,
// whose helpers these share). Pure functions, so the maths is tested on its own
// (app-desktop/tests/tst_dashlayout.qml).
//
// Directions are degrees clockwise from north, 0 to 360; NaN: not sent. The data `d`: {dir, mag
// (magnetic), also: a second direction marked with it (NaN: none), alsoMag, alsoLabel ("COG"),
// stale, family: the font, col: {ink, muted, line, accent, water, tile}}.
.pragma library
.import "WindArt.js" as W

// "017°", "017°M" (magnetic), "--" when not sent: three figures, as sailors say a heading.
function dirText(deg, mag) {
    if (isNaN(deg)) return "--"
    var n = Math.round(((deg % 360) + 360) % 360) % 360
    return (n < 10 ? "00" : n < 100 ? "0" : "") + n + "°" + (mag ? "M" : "")
}

var POINTS = ["N", "NNE", "NE", "ENE", "E", "ESE", "SE", "SSE", "S", "SSW", "SW", "WSW", "W", "WNW", "NW", "NNW"]
// The compass point nearest a direction ("NNE"); "" when not sent.
function cardinal(deg) {
    if (isNaN(deg)) return ""
    return POINTS[Math.round(((deg % 360) + 360) % 360 / 22.5) % 16]
}

// How far `to` is clockwise from `from`, -180 to 180.
function turn(from, to) {
    var t = ((to - from) % 360 + 540) % 360 - 180
    return t === -180 ? 180 : t
}

// The second direction as a line of text: "COG 024°".
function alsoText(d) {
    return isNaN(d.also) && !d.alsoLabel ? "" : (d.alsoLabel ? d.alsoLabel + " " : "") + dirText(d.also, d.alsoMag)
}

var SIZES = { "card": [260, 260], "rose": [260, 260], "big": [260, 240], "tape": [520, 110], "mini": [130, 130] }

// Where each look comes nearest its bottom right corner, as WindArt.js's.
var ENDS = { "card": [[208, 212]], "rose": [[175, 256]], "big": [[215, 219]], "tape": [[500, 40], [520, 102]],
             "mini": [[105, 125]] }
// The rose's with a second direction, written in that corner.
var ROSE_ALSO_ENDS = [[230, 255]]

// Draws `shape` in a w x h area, clear of a mark in its corner (WindArt.js's `fit`). A card or rose
// in a small area (under about 2.5 cm) is the mini.
function paint(ctx, w, h, shape, d, room) {
    ctx.reset()
    var s = SIZES[shape] ? shape : "rose"
    if ((s === "card" || s === "rose") && Math.min(w, h) < 90) s = "mini"
    var f = W.fit(SIZES[s], s === "rose" && alsoText(d) ? ROSE_ALSO_ENDS : ENDS[s], w, h, room || 0)
    if (!(f.k > 0)) return
    ctx.save()
    ctx.translate(f.x, f.y)
    ctx.scale(f.k, f.k)
    DRAW[s](ctx, d)
    ctx.restore()
}

function ink(d) { return d.stale ? d.col.muted : d.col.ink }
function accent(d) { return d.stale ? d.col.muted : d.col.accent }
function blue(d) { return d.stale ? d.col.muted : d.col.water }

// A ring of ticks around (cx, cy): every 5 degrees, longer every 30.
function ticks(ctx, d, cx, cy, r) {
    for (var i = 0; i < 72; i++) {
        var big = i % 6 === 0, l = big ? 7 : 3.5
        var a = W.pt(cx, cy, r + l, i * 5), b = W.pt(cx, cy, r - l, i * 5)
        W.line(ctx, a.x, a.y, b.x, b.y, big ? 3 : 1.5, d.col.ink)
    }
}

// N, E, S and W at `r` from (cx, cy), turned with the card by `spin` degrees, upright to it.
function letters(ctx, d, cx, cy, r, size, spin) {
    var names = ["N", "E", "S", "W"]
    for (var i = 0; i < 4; i++) {
        ctx.save()
        ctx.translate(cx, cy)
        ctx.rotate((i * 90 + spin) * W.DEG)
        W.text(ctx, d, names[i], 0, -r, i === 0 ? size + 2 : size, true, i === 0 ? accent(d) : d.col.ink)
        ctx.restore()
    }
}

// ---- The looks ----

// A compass card that turns so the direction is under the mark at the top, as a steering compass
// does; the second direction is a ring on the card's edge.
function card(ctx, d) {
    var spin = isNaN(d.dir) ? 0 : -d.dir
    ctx.save()
    ctx.translate(130, 130)
    ctx.rotate(spin * W.DEG)
    ctx.translate(-130, -130)
    ticks(ctx, d, 130, 130, 100)
    ctx.restore()
    letters(ctx, d, 130, 130, 68, 22, spin)
    if (!isNaN(d.also)) {
        var m = W.pt(130, 130, 108, d.also + spin)
        W.dot(ctx, m.x, m.y, 6, d.col.tile, blue(d), 3)
    }
    W.poly(ctx, [{ "x": 130, "y": 28 }, { "x": 120, "y": 8 }, { "x": 140, "y": 8 }], accent(d))
    // The digits in the very middle of the dial: the degree sign (and an M)
    // hang after them, and the line sits on the middle by its figures' height (about 0.7 of the
    // size). The second direction under them.
    var all = dirText(d.dir, d.mag)
    var digits = all.replace(/°M?$/, "")
    // A magnetic value's M is small, and the number a little smaller and moved left by half the
    // M, so "017°M" neither crowds the letters nor leans right.
    var magnetic = /M$/.test(all)
    var size = magnetic ? 42 : 48
    var mSize = size * 0.5
    ctx.font = "bold " + mSize + "px \"" + d.family + "\""
    var cx = 130 - (magnetic ? ctx.measureText("M").width / 2 : 0)
    ctx.font = "bold " + size + "px \"" + d.family + "\""
    var half = ctx.measureText(digits).width / 2
    var degW = ctx.measureText("°").width
    var base = 130 + size * 0.35
    W.text(ctx, d, digits, cx, base, size, true, ink(d))
    if (all !== digits) {
        W.text(ctx, d, "°", cx + half, base, size, true, ink(d), "left")
        if (magnetic) W.text(ctx, d, "M", cx + half + degW, base, mSize, true, ink(d), "left")
    }
    var second = alsoText(d)
    if (second) W.text(ctx, d, second, 130, base + 30, 16, false, d.col.muted)
}

// North at the top and a needle pointing the direction; the second direction a dashed line.
function rose(ctx, d) {
    ticks(ctx, d, 130, 112, 86)
    letters(ctx, d, 130, 112, 60, 18, 0)
    if (!isNaN(d.also)) {
        ctx.save()
        ctx.setLineDash([4, 4])
        var e = W.pt(130, 112, 80, d.also)
        W.line(ctx, 130, 112, e.x, e.y, 2.5, blue(d))
        ctx.restore()
    }
    if (!isNaN(d.dir)) {
        var p = function (dx, dy) {
            var r = Math.sqrt(dx * dx + dy * dy), a = Math.atan2(dx, -dy) / W.DEG
            return W.pt(130, 112, r, a + d.dir)
        }
        W.poly(ctx, [p(0, -54), p(12, 8), p(0, 0), p(-12, 8)], accent(d))
    }
    var second = alsoText(d)
    if (second) {
        W.text(ctx, d, dirText(d.dir, d.mag), 30, 250, 26, true, ink(d), "left")
        W.text(ctx, d, d.alsoLabel, 230, 228, 12, true, d.col.muted, "right")
        W.text(ctx, d, dirText(d.also, d.alsoMag), 230, 250, 20, true, blue(d), "right")
    } else {
        W.text(ctx, d, dirText(d.dir, d.mag), 130, 250, 28, true, ink(d))
    }
}

// The direction as one big number and the compass point, to read from across the boat.
function big(ctx, d) {
    W.text(ctx, d, dirText(d.dir, d.mag), 130, 112, 92, true, ink(d))
    W.text(ctx, d, cardinal(d.dir), 130, 172, 44, true, accent(d))
    var second = alsoText(d)
    if (second) W.text(ctx, d, second + (isNaN(d.also) ? "" : " " + cardinal(d.also)), 130, 214, 18, false, d.col.muted)
}

// A strip of the compass that slides under a fixed mark, as on an autopilot or a head-up display.
function tape(ctx, d) {
    var at = isNaN(d.dir) ? 0 : d.dir
    var px = 6.5 // a degree, in the mockup's units
    ctx.save()
    ctx.beginPath()
    ctx.rect(0, 0, 520, 110)
    ctx.clip()
    for (var t = Math.ceil((at - 42) / 5) * 5; t <= at + 42; t += 5) {
        var x = 260 + (t - at) * px, major = t % 10 === 0
        W.line(ctx, x, 62, x, major ? 78 : 70, 2, d.col.ink)
        // A number cut by the tape's ends isn't written.
        if (!major || x < 16 || x > 504) continue
        var n = ((t % 360) + 360) % 360
        var name = n % 90 === 0 ? ["N", "E", "S", "W"][n / 90] : dirText(n).replace("°", "")
        W.text(ctx, d, name, x, 98, n % 90 === 0 ? 15 : 12, n % 90 === 0, n === 0 ? accent(d) : d.col.muted)
    }
    if (!isNaN(d.also)) {
        var off = turn(at, d.also)
        var mx = 260 + Math.max(-40, Math.min(40, off)) * px
        W.dot(ctx, mx, 62, 5, d.col.tile, blue(d), 3)
    }
    ctx.restore()
    W.poly(ctx, [{ "x": 260, "y": 58 }, { "x": 251, "y": 42 }, { "x": 269, "y": 42 }], accent(d))
    W.text(ctx, d, dirText(d.dir, d.mag), 20, 34, 28, true, ink(d), "left")
    var second = alsoText(d)
    if (second) W.text(ctx, d, second, 500, 34, 16, false, d.col.muted, "right")
}

// A small rose: north and a needle, the direction under it.
function mini(ctx, d) {
    W.arc(ctx, 65, 56, 40, 0, 360, 2, d.col.line)
    W.text(ctx, d, "N", 65, 30, 12, true, accent(d))
    if (!isNaN(d.dir)) {
        var p = function (dx, dy) {
            var r = Math.sqrt(dx * dx + dy * dy), a = Math.atan2(dx, -dy) / W.DEG
            return W.pt(65, 56, r, a + d.dir)
        }
        W.poly(ctx, [p(0, -32), p(7, 8), p(0, 3), p(-7, 8)], accent(d))
    }
    W.text(ctx, d, dirText(d.dir, d.mag), 65, 120, 24, true, ink(d))
}

var DRAW = { "card": card, "rose": rose, "big": big, "tape": tape, "mini": mini }
