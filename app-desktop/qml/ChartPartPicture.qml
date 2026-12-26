import QtQuick

// A picture of one part of a chart tile, for its setup (Android's
// ChartPartPicture): the sea and a shore, and the part on it. Drawn on a 112 x 72 grid, scaled.
// `part`: "route", "route_bar", "info_card", "wind_button", "wind", "layers_button",
// "zoom_buttons", "follow_buttons", "speed", "timeline_button", "mob_button".
Canvas {
    id: pic
    property string part: ""
    // The wind's two lightest bands (Main.qml's windScaleColors), for "wind".
    property var windColors: []
    property color routeInk: Theme.keep("#1d4ed8")
    implicitHeight: width * 72 / 112
    onPartChanged: requestPaint()
    onWidthChanged: requestPaint()
    onHeightChanged: requestPaint()
    onWindColorsChanged: requestPaint()
    Connections { target: Theme; function onPaletteChanged() { pic.requestPaint() } }

    onPaint: {
        const c = getContext("2d")
        c.reset()
        const u = width / 112
        c.scale(u, u)
        const ink = Theme.c("#141a21")
        const soft = Theme.c("#4a5560")
        const card = Theme.c("#ffffff")
        function box(color, x, y, w, h, r, line) {
            c.beginPath()
            c.roundedRect(x, y, w, h, r || 0, r || 0)
            if (line) { c.lineWidth = line; c.strokeStyle = color; c.stroke() }
            else { c.fillStyle = color; c.fill() }
        }
        function dot(color, x, y, r, line) {
            c.beginPath()
            c.arc(x, y, r, 0, 2 * Math.PI)
            if (line) { c.lineWidth = line; c.strokeStyle = color; c.stroke() }
            else { c.fillStyle = color; c.fill() }
        }
        function line(color, w, p) {
            c.beginPath()
            c.lineWidth = w; c.strokeStyle = color; c.lineCap = "round"; c.lineJoin = "round"
            c.moveTo(p[0], p[1])
            for (let i = 2; i < p.length; i += 2) c.lineTo(p[i], p[i + 1])
            c.stroke()
        }
        function knob(x, y, r) { dot(card, x, y, r); dot(Theme.c("#7b8791"), x, y, r, 1) }

        if (part === "wind") {
            // The wind's colors over the chart, and two arrows (Android's WindPicture).
            c.fillStyle = Theme.c("#ffffff"); c.fillRect(0, 0, 112, 72)
            const bands = windColors.length > 2 ? windColors : [Theme.m("#cfe8f0"), Theme.m("#bfe3c3"), Theme.m("#f2e7a6")]
            c.globalAlpha = 0.6
            c.fillStyle = bands[2]; c.fillRect(0, 0, 112, 72)
            c.beginPath(); c.moveTo(0, 0); c.lineTo(60, 0); c.lineTo(36, 72); c.lineTo(0, 72); c.closePath()
            c.fillStyle = bands[1]; c.fill()
            c.globalAlpha = 1
            for (const x of [0, 44]) {
                line(ink, 2.5, [22 + x, 50, 42 + x, 28])
                line(ink, 2.5, [33 + x, 27, 42 + x, 28, 41 + x, 37])
            }
            return
        }
        // The sea, and the shore on the right.
        c.fillStyle = Theme.c("#cfe2f1"); c.fillRect(0, 0, 112, 72)
        c.beginPath()
        c.moveTo(84, 0); c.bezierCurveTo(78, 24, 100, 40, 92, 72); c.lineTo(112, 72); c.lineTo(112, 0); c.closePath()
        c.fillStyle = Theme.c("#e4d5a3"); c.fill()

        switch (part) {
        case "route":
            line(routeInk, 3, [14, 58, 44, 30, 74, 44])
            for (const p of [[14, 58], [44, 30], [74, 44]]) { dot(Theme.keep("#ffffff"), p[0], p[1], 6.5); dot(routeInk, p[0], p[1], 5) }
            break
        case "route_bar":
            box(card, 24, 7, 64, 15, 7.5)
            box(ink, 33, 12, 46, 5, 2.5)
            box(card, 8, 46, 96, 20, 6)
            box(ink, 16, 53, 44, 5, 2.5)
            box(Theme.c("#b42318"), 78, 51, 19, 10, 5, 1.5)
            break
        case "info_card":
            dot(ink, 48, 18, 9, 2.5)
            box(card, 8, 36, 96, 44, 6)
            box(ink, 16, 44, 40, 6, 3)
            box(soft, 16, 56, 72, 5, 2.5)
            break
        case "layers_button":
            knob(56, 36, 18)
            for (const y of [33, 26]) {
                c.beginPath(); c.moveTo(56, y); c.lineTo(66, y + 6); c.lineTo(56, y + 12); c.lineTo(46, y + 6); c.closePath()
                c.lineWidth = 2.5; c.lineJoin = "round"; c.strokeStyle = ink; c.stroke()
            }
            break
        case "wind_button":
            knob(56, 36, 18)
            c.beginPath()
            c.moveTo(45, 33); c.lineTo(58, 33)
            c.bezierCurveTo(64, 33, 64, 25, 58, 25); c.bezierCurveTo(56, 25, 55, 26, 55, 27.5)
            c.moveTo(45, 39); c.lineTo(63, 39)
            c.bezierCurveTo(70, 39, 70, 48, 63, 48); c.bezierCurveTo(61, 48, 60, 47, 60, 45.5)
            c.lineWidth = 2.5; c.lineCap = "round"; c.strokeStyle = ink; c.stroke()
            break
        case "zoom_buttons":
            for (const y of [19, 53]) {
                knob(56, y, 14)
                line(ink, 2.5, [50, y, 62, y])
                if (y < 36) line(ink, 2.5, [56, y - 6, 56, y + 6])
            }
            break
        case "follow_buttons":
            knob(56, 36, 18)
            dot(ink, 56, 36, 6, 2.5)
            line(ink, 2.5, [56, 25, 56, 30]); line(ink, 2.5, [56, 42, 56, 47])
            line(ink, 2.5, [45, 36, 50, 36]); line(ink, 2.5, [62, 36, 67, 36])
            break
        case "mob_button":
            // As LifeRing.qml.
            knob(56, 36, 18)
            dot(Theme.keep("#d3261b"), 56, 36, 6.4, 6.2)
            c.lineWidth = 4.6; c.lineCap = "butt"; c.strokeStyle = Theme.keep("#ffffff")
            for (const from of [27.7, 117.7, 207.7, 297.7]) {
                c.beginPath()
                c.arc(56, 36, 6.4, from * Math.PI / 180, (from + 34.6) * Math.PI / 180)
                c.stroke()
            }
            break
        case "speed":
            // The strip at the top: a number and its unit.
            box(card, 30, 7, 52, 22, 11)
            box(ink, 40, 13, 22, 10, 3)
            box(soft, 66, 16, 8, 6, 2)
            break
        case "timeline_button":
            // The clock button, and the timeline along the bottom.
            knob(56, 26, 14)
            dot(ink, 56, 26, 7, 2)
            line(ink, 2, [56, 21, 56, 26, 60, 28])
            box(card, 0, 52, 112, 20, 0)
            line(soft, 2, [8, 62, 104, 62])
            box(Theme.keep("#ea580c"), 52, 56, 4, 12, 2)
            break
        }
    }
}
