// The wind tile's drawings (docs/10 §10.12): a dial, a boat view,
// a half dial, a strip and one big number, drawn on a canvas in the mockups' own coordinates and
// scaled to fit the tile. Pure functions of a canvas context and the data, so the maths is tested
// on its own (app-desktop/tests/tst_dashlayout.qml).
//
// Angles are degrees off the bow, port negative, starboard positive (Signal K's); NaN: not sent.
// The data `d`: {a: angle, speed: text, oa: the other wind's angle, other: its text, stale,
// family: the font, col: {ink, muted, line, track, accent, port, stbd, water, tile}}.
// Both winds at once: `both` is true, `a` and `speed` are the apparent wind
// (orange, "A"), `t` and `tspeed` the true wind (blue, "T"); `oa` and `other` aren't used.
.pragma library

var DEG = Math.PI / 180

// The point `r` away from (cx, cy) at `deg` clockwise from straight up.
function pt(cx, cy, r, deg) {
    return { "x": cx + r * Math.sin(deg * DEG), "y": cy - r * Math.cos(deg * DEG) }
}

function sideText(a) {
    if (isNaN(a)) return "--"
    return Math.round(Math.abs(a)) + "°" + (a < -0.5 ? " port" : a > 0.5 ? " starboard" : "")
}

function sideShort(a) {
    if (isNaN(a)) return "--"
    return Math.round(Math.abs(a)) + "°" + (a < -0.5 ? " P" : a > 0.5 ? " S" : "")
}

function sideWord(a) {
    return isNaN(a) ? "" : a < -0.5 ? "PORT" : a > 0.5 ? "STARBOARD" : ""
}

// What each look is drawn in: [width, height] in its own units.
var SIZES = { "dial": [260, 260], "boat": [260, 270], "half": [400, 210], "strip": [520, 130],
              "big": [260, 260], "mini": [130, 130] }

// Where each look comes nearest its bottom right corner: the [right, bottom] ends of its texts
// and rings, in its own units (`fit`).
var ENDS = { "dial": [[208, 208]], "boat": [[244, 256], [190, 267]], "half": [[380, 66], [342, 207]],
             "strip": [[490, 56], [470, 130]], "big": [[212, 212]], "mini": [[122, 120]] }

// The scale and place of a drawing of `size` in a w x h area: as large as fits, centered. The
// area's bottom right corner may have a mark in it (FR-DAT-015), `room` square: a drawing with
// one of its `ends` there is fitted beside the mark or above it, whichever leaves it larger.
function fit(size, ends, w, h, room) {
    var into = function (aw, ah) {
        var k = Math.min(aw / size[0], ah / size[1])
        return { "k": k, "x": (aw - size[0] * k) / 2, "y": (ah - size[1] * k) / 2 }
    }
    var f = into(w, h)
    var reaches = function (e) { return f.x + e[0] * f.k > w - room && f.y + e[1] * f.k > h - room }
    if (!(room > 0) || !ends.some(reaches)) return f
    var above = into(w, h - room), beside = into(w - room, h)
    return above.k >= beside.k ? above : beside
}

// Draws `shape` in a w x h area, clear of a mark in its corner (`fit`). A dial in a small area is
// the mini.
function paint(ctx, w, h, shape, d, room) {
    ctx.reset()
    var s = SIZES[shape] ? shape : "dial"
    if (s === "dial" && Math.min(w, h) < 120) s = "mini"
    var f = fit(SIZES[s], ENDS[s], w, h, room || 0)
    if (!(f.k > 0)) return
    ctx.save()
    ctx.translate(f.x, f.y)
    ctx.scale(f.k, f.k)
    DRAW[s](ctx, d)
    ctx.restore()
}

// ---- Small helpers ----
function arc(ctx, cx, cy, r, from, to, width, color, cap) {
    ctx.beginPath()
    ctx.arc(cx, cy, r, (from - 90) * DEG, (to - 90) * DEG, false)
    ctx.lineWidth = width
    ctx.strokeStyle = color
    ctx.lineCap = cap || "butt"
    ctx.stroke()
}

function line(ctx, x1, y1, x2, y2, width, color, cap) {
    ctx.beginPath()
    ctx.moveTo(x1, y1)
    ctx.lineTo(x2, y2)
    ctx.lineWidth = width
    ctx.strokeStyle = color
    ctx.lineCap = cap || "butt"
    ctx.stroke()
}

function dot(ctx, x, y, r, fill, stroke, strokeWidth) {
    ctx.beginPath()
    ctx.arc(x, y, r, 0, 2 * Math.PI)
    ctx.fillStyle = fill
    ctx.fill()
    if (stroke) {
        ctx.lineWidth = strokeWidth
        ctx.strokeStyle = stroke
        ctx.stroke()
    }
}

function poly(ctx, points, color) {
    ctx.beginPath()
    ctx.moveTo(points[0].x, points[0].y)
    for (var i = 1; i < points.length; i++) ctx.lineTo(points[i].x, points[i].y)
    ctx.closePath()
    ctx.fillStyle = color
    ctx.fill()
}

function text(ctx, d, s, x, y, size, bold, color, align) {
    ctx.font = (bold ? "bold " : "") + size + "px \"" + d.family + "\""
    ctx.fillStyle = color
    ctx.textAlign = align || "center"
    ctx.textBaseline = "alphabetic"
    ctx.fillText(s, x, y)
}

function ink(d) { return d.stale ? d.col.muted : d.col.ink }
function needleColor(d) { return d.stale ? d.col.muted : d.col.accent }
// The two winds when both are shown: apparent orange, true blue.
function aColor(d) { return d.stale ? d.col.muted : d.col.accent }
function tColor(d) { return d.stale ? d.col.muted : d.col.water }

// A round marker with a letter in it ("A", "T"): which wind a needle or an arrow is.
function chip(ctx, d, x, y, r, letter, color) {
    dot(ctx, x, y, r, color)
    text(ctx, d, letter, x, y + r * 0.38, r * 1.15, true, d.col.tile)
}

// A needle from the center of a dial out to `len`, `width` wide at its base.
function needle(ctx, cx, cy, deg, len, width, color) {
    var tip = pt(cx, cy, len, deg)
    var px = Math.cos(deg * DEG), py = Math.sin(deg * DEG)
    poly(ctx, [tip, { "x": cx + width * px, "y": cy + width * py }, { "x": cx - width * px, "y": cy - width * py }], color)
    return tip
}

// A line of text with the wind's letter first, in its color: "A" then `s`.
function windLine(ctx, d, letter, s, x, y, size, color, align) {
    if (align === "center") {
        // The letter and the text as one line, centered on x.
        ctx.font = "bold " + size + "px \"" + d.family + "\""
        var total = size * 1.05 + ctx.measureText(s).width
        text(ctx, d, letter, x - total / 2, y, size, true, color, "left")
        text(ctx, d, s, x - total / 2 + size * 1.05, y, size, true, ink(d), "left")
    } else if (align === "right") {
        text(ctx, d, s, x, y, size, true, ink(d), "right")
        ctx.font = "bold " + size + "px \"" + d.family + "\""
        var w = ctx.measureText(s).width
        text(ctx, d, letter, x - w - size * 0.35, y, size, true, color, "right")
    } else {
        text(ctx, d, letter, x, y, size, true, color, "left")
        text(ctx, d, s, x + size * 1.05, y, size, true, ink(d), "left")
    }
}

// ---- The looks ----

// A dial with the bow at the top: port red and starboard green sectors, a needle for the wind, a
// ring marker for the other wind, the angle and speed in it.
function dial(ctx, d) {
    var c = d.col
    arc(ctx, 130, 130, 108, 0, 360, 2, c.line)
    arc(ctx, 130, 130, 96, 25, 110, 12, c.stbd)
    arc(ctx, 130, 130, 96, -110, -25, 12, c.port)
    // Ticks every 30 degrees, but not near the bottom, where the numbers are.
    for (var i = 0; i < 12; i++) {
        if (i >= 4 && i <= 8) continue
        var a = pt(130, 130, 84, i * 30), b = pt(130, 130, 74, i * 30)
        line(ctx, a.x, a.y, b.x, b.y, 2, c.ink, "round")
    }
    if (d.both) {
        // True first (shorter), apparent over it; each tipped with its letter.
        if (!isNaN(d.t)) {
            var tt = needle(ctx, 130, 130, d.t, 70, 5, tColor(d))
            chip(ctx, d, tt.x, tt.y, 9, "T", tColor(d))
        }
        if (!isNaN(d.a)) {
            var ta = needle(ctx, 130, 130, d.a, 82, 6, aColor(d))
            chip(ctx, d, ta.x, ta.y, 9, "A", aColor(d))
        }
        dot(ctx, 130, 130, 7, c.ink)
        windLine(ctx, d, "A", sideShort(d.a) + " · " + d.speed, 130, 170, 16, aColor(d), "center")
        windLine(ctx, d, "T", sideShort(d.t) + " · " + d.tspeed, 130, 196, 16, tColor(d), "center")
        return
    }
    if (!isNaN(d.a)) needle(ctx, 130, 130, d.a, 84, 6, needleColor(d))
    dot(ctx, 130, 130, 7, c.ink)
    if (!isNaN(d.oa)) {
        var m = pt(130, 130, 108, d.oa)
        dot(ctx, m.x, m.y, 7, c.tile, c.water, 3)
    }
    text(ctx, d, sideText(d.a), 130, 168, 22, true, ink(d))
    text(ctx, d, d.speed, 130, 200, 30, true, ink(d))
    if (d.other) text(ctx, d, d.other, 130, 224, 12, false, c.muted)
}

// One arrow coming at the boat from where the wind blows.
function arrow(ctx, d, deg, color, letter) {
    var tail = pt(130, 100, 96, deg), base = pt(130, 100, 64, deg), tip = pt(130, 100, 50, deg)
    line(ctx, tail.x, tail.y, base.x, base.y, 6, color, "round")
    var px = Math.cos(deg * DEG), py = Math.sin(deg * DEG)
    poly(ctx, [tip, { "x": base.x + 7 * px, "y": base.y + 7 * py }, { "x": base.x - 7 * px, "y": base.y - 7 * py }], color)
    if (letter) chip(ctx, d, tail.x, tail.y, 9, letter, color)
}

// The boat from above and the wind as an arrow coming at it from where it blows from.
function boat(ctx, d) {
    var c = d.col
    ctx.beginPath()
    ctx.moveTo(130, 52)
    ctx.bezierCurveTo(146, 70, 150, 98, 148, 140)
    ctx.lineTo(112, 140)
    ctx.bezierCurveTo(110, 98, 114, 70, 130, 52)
    ctx.closePath()
    ctx.lineWidth = 3
    ctx.lineJoin = "round"
    ctx.strokeStyle = c.ink
    ctx.stroke()
    ctx.beginPath()
    ctx.moveTo(130, 52)
    ctx.bezierCurveTo(114, 70, 110, 98, 112, 140)
    ctx.lineWidth = 5
    ctx.strokeStyle = c.port
    ctx.stroke()
    ctx.beginPath()
    ctx.moveTo(130, 52)
    ctx.bezierCurveTo(146, 70, 150, 98, 148, 140)
    ctx.strokeStyle = c.stbd
    ctx.stroke()
    dot(ctx, 130, 100, 4, c.ink)
    if (d.both) {
        if (!isNaN(d.t)) arrow(ctx, d, d.t, tColor(d), "T")
        if (!isNaN(d.a)) arrow(ctx, d, d.a, aColor(d), "A")
        windLine(ctx, d, "A", sideText(d.a), 16, 228, 18, aColor(d))
        text(ctx, d, d.speed, 244, 228, 18, true, ink(d), "right")
        windLine(ctx, d, "T", sideText(d.t), 16, 252, 18, tColor(d))
        text(ctx, d, d.tspeed, 244, 252, 18, true, ink(d), "right")
        return
    }
    if (!isNaN(d.a)) arrow(ctx, d, d.a, needleColor(d), "")
    text(ctx, d, sideText(d.a), 16, 240, 20, true, ink(d), "left")
    text(ctx, d, d.speed, 244, 240, 20, true, ink(d), "right")
    if (d.other) text(ctx, d, d.other, 130, 264, 12, false, c.muted)
}

// The half of the dial the bow faces (wind from astern is held at the edge).
function half(ctx, d) {
    var c = d.col
    arc(ctx, 200, 160, 120, -100, 100, 14, c.track, "round")
    arc(ctx, 200, 160, 120, -100, -30, 14, c.port, "round")
    arc(ctx, 200, 160, 120, 30, 100, 14, c.stbd, "round")
    var held = function (deg) { return Math.max(-100, Math.min(100, deg)) }
    if (d.both) {
        if (!isNaN(d.t)) {
            var tt = pt(200, 160, 84, held(d.t))
            line(ctx, 200, 160, tt.x, tt.y, 4, tColor(d), "round")
            chip(ctx, d, tt.x, tt.y, 9, "T", tColor(d))
        }
        if (!isNaN(d.a)) {
            var ta = pt(200, 160, 92, held(d.a))
            line(ctx, 200, 160, ta.x, ta.y, 6, aColor(d), "round")
            chip(ctx, d, ta.x, ta.y, 9, "A", aColor(d))
        }
        dot(ctx, 200, 160, 10, c.ink)
        text(ctx, d, "P", 64, 204, 13, true, c.port)
        text(ctx, d, "S", 336, 204, 13, true, c.stbd)
        windLine(ctx, d, "A", sideShort(d.a), 20, 36, 20, aColor(d))
        text(ctx, d, d.speed, 380, 36, 20, true, ink(d), "right")
        windLine(ctx, d, "T", sideShort(d.t), 20, 60, 20, tColor(d))
        text(ctx, d, d.tspeed, 380, 60, 20, true, ink(d), "right")
        return
    }
    if (!isNaN(d.a)) {
        var tip = pt(200, 160, 104, held(d.a))
        line(ctx, 200, 160, tip.x, tip.y, 6, needleColor(d), "round")
    }
    dot(ctx, 200, 160, 10, c.ink)
    text(ctx, d, "P", 64, 204, 13, true, c.port)
    text(ctx, d, "S", 336, 204, 13, true, c.stbd)
    text(ctx, d, sideShort(d.a), 20, 44, 26, true, ink(d), "left")
    text(ctx, d, d.speed, 380, 44, 26, true, ink(d), "right")
    if (d.other) text(ctx, d, d.other, 200, 200, 13, false, c.muted)
}

// A scale from 180 on the port side to 180 on the starboard side, with a pointer.
function strip(ctx, d) {
    var c = d.col
    var x = function (deg) { return 260 + 1.2778 * Math.max(-180, Math.min(180, deg)) }
    ctx.globalAlpha = 0.35
    ctx.fillStyle = c.port
    ctx.fillRect(30, 79, 230, 10)
    ctx.fillStyle = c.stbd
    ctx.fillRect(260, 79, 230, 10)
    ctx.globalAlpha = 1
    // With both winds the scale's numbers sit lower, for the true pointer below the bar.
    var labelY = d.both ? 126 : 116
    for (var v = -150; v <= 150; v += 30) {
        line(ctx, x(v), v === 0 ? 72 : 92, x(v), 99, 2, c.ink)
        text(ctx, d, String(Math.abs(v)), x(v), labelY, 11, false, c.muted)
    }
    if (d.both) {
        if (!isNaN(d.a)) {
            poly(ctx, [{ "x": x(d.a), "y": 76 }, { "x": x(d.a) - 8.8, "y": 60 }, { "x": x(d.a) + 8.8, "y": 60 }], aColor(d))
            text(ctx, d, "A", x(d.a) + 12, 74, 12, true, aColor(d), "left")
        }
        if (!isNaN(d.t)) {
            poly(ctx, [{ "x": x(d.t), "y": 92 }, { "x": x(d.t) - 8.8, "y": 108 }, { "x": x(d.t) + 8.8, "y": 108 }], tColor(d))
            text(ctx, d, "T", x(d.t) + 12, 108, 12, true, tColor(d), "left")
        }
        windLine(ctx, d, "A", sideShort(d.a), 30, 50, 20, aColor(d))
        windLine(ctx, d, "T", sideShort(d.t), 140, 50, 20, tColor(d))
        windLine(ctx, d, "A", d.speed, 360, 50, 20, aColor(d), "right")
        windLine(ctx, d, "T", d.tspeed, 490, 50, 20, tColor(d), "right")
        return
    }
    if (!isNaN(d.a)) poly(ctx, [{ "x": x(d.a), "y": 76 }, { "x": x(d.a) - 8.8, "y": 60 }, { "x": x(d.a) + 8.8, "y": 60 }], needleColor(d))
    if (!isNaN(d.oa)) dot(ctx, x(d.oa), 84, 5, "rgba(0,0,0,0)", c.water, 3)
    text(ctx, d, sideText(d.a), 30, 50, 24, true, ink(d), "left")
    text(ctx, d, d.speed, 490, 50, 24, true, ink(d), "right")
}

// One big number, for reading from a distance: the angle, and which side, in a ring of the colors.
function big(ctx, d) {
    var c = d.col
    ctx.globalAlpha = 0.4
    arc(ctx, 130, 130, 108, 180, 360, 10, c.port)
    arc(ctx, 130, 130, 108, 0, 180, 10, c.stbd)
    ctx.globalAlpha = 1
    if (d.both) {
        if (!isNaN(d.t)) {
            var mt = pt(130, 130, 108, d.t)
            chip(ctx, d, mt.x, mt.y, 12, "T", tColor(d))
        }
        if (!isNaN(d.a)) {
            var ma = pt(130, 130, 108, d.a)
            chip(ctx, d, ma.x, ma.y, 12, "A", aColor(d))
        }
        var row = function (letter, deg, color, y) {
            text(ctx, d, letter, 52, y, 34, true, color, "left")
            text(ctx, d, isNaN(deg) ? "--" : Math.round(Math.abs(deg)) + "°", 92, y, 56, true, ink(d), "left")
        }
        row("A", d.a, aColor(d), 128)
        row("T", d.t, tColor(d), 190)
        return
    }
    if (!isNaN(d.a)) {
        var m = pt(130, 130, 108, d.a)
        dot(ctx, m.x, m.y, 12, needleColor(d))
    }
    text(ctx, d, isNaN(d.a) ? "--" : Math.round(Math.abs(d.a)) + "°", 130, 166, 96, true, ink(d))
    var word = sideWord(d.a)
    text(ctx, d, word, 130, 204, word === "STARBOARD" ? 22 : 24, true, d.a < 0 ? c.port : c.stbd)
}

// The dial on the smallest tiles: a ring, a needle and the angle (both winds: two needles and two
// numbers, in their colors).
function mini(ctx, d) {
    var c = d.col
    arc(ctx, 65, 56, 40, 0, 360, 2, c.line)
    if (d.both) {
        if (!isNaN(d.t)) {
            var tt = pt(65, 56, 30, d.t)
            line(ctx, 65, 56, tt.x, tt.y, 3, tColor(d), "round")
        }
        if (!isNaN(d.a)) {
            var ta = pt(65, 56, 36, d.a)
            line(ctx, 65, 56, ta.x, ta.y, 4, aColor(d), "round")
        }
        dot(ctx, 65, 56, 4, c.ink)
        text(ctx, d, isNaN(d.a) ? "--" : Math.round(Math.abs(d.a)) + "°", 32, 116, 20, true, aColor(d))
        text(ctx, d, isNaN(d.t) ? "--" : Math.round(Math.abs(d.t)) + "°", 98, 116, 20, true, tColor(d))
        return
    }
    if (!isNaN(d.a)) {
        var tip = pt(65, 56, 34, d.a)
        line(ctx, 65, 56, tip.x, tip.y, 4, needleColor(d), "round")
    }
    dot(ctx, 65, 56, 4, c.ink)
    text(ctx, d, sideShort(d.a), 65, 116, 22, true, ink(d))
}

var DRAW = { "dial": dial, "boat": boat, "half": half, "strip": strip, "big": big, "mini": mini }
