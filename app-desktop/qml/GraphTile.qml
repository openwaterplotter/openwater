// A number as a line over time, sampled every second, 10 seconds, 30 seconds or minute: the
// name at the top as on a number tile, the value now under it, and the line of the last
// `points.length` samples below, now at the right edge. The core keeps the samples
// (graphs.rs), in memory only. A gap where the value didn't come.
//
// A gap is the end of one of PathMultiline's lists and the start of the next.
import QtQuick
import QtQuick.Shapes

Rectangle {
    id: tile
    property string name: ""
    property string palette: "day"
    property string layout: "standard"
    property string labelAlign: "center"
    property string valueAlign: "center"
    property real labelSize: 0
    // The value now, {text, unit, side}, in the user's units.
    property var shown: ({ "text": "--", "unit": "" })
    // The samples kept, oldest first, in SI units (NaN: a gap), and how to show them in the
    // user's: shown = value × f + o.
    property var points: []
    property var scale: ({ "f": 1, "o": 0 })
    // How many are drawn across: a number, or 0 for about one per 4 pixels.
    property int shownPoints: 0
    readonly property int capacity: shownPoints > 0 ? shownPoints : Math.max(30, Math.min(720, Math.round(plot.width / 4)))
    // Seconds the timeline is moved from now: the right edge is then (past: older points; ahead:
    // the line moves off to the left).
    property real shiftS: 0
    // The point at the right edge (an index into `points`, past the last ahead), and those drawn.
    readonly property int endIndex: points.length - 1 + Math.round(shiftS / every)
    readonly property int startIndex: Math.max(0, endIndex - capacity + 1)
    // Only those drawn are turned into the user's units: all 720, each second, for every graph,
    // would be wasted work.
    readonly property var drawn: points.slice(startIndex, Math.max(startIndex, Math.min(points.length, endIndex + 1)))
                                       .map(x => isFinite(x) ? x * scale.factor + scale.offset : NaN)
    // Seconds between samples, for the time across ("last 2 h").
    property int every: 10
    // Room kept free at the right of the bottom line, for the mark in the tile's corner.
    property real markRoom: 0
    property bool stale: false
    // The value now: "above" the line, "over" it (the line filled and faint,
    // the number large in front), or "none" (all the room for the line).
    property string numberAt: "above"

    readonly property bool far: layout === "far"
    function c(day) { return Theme.at(day, palette, false) }
    function k(day) { return Theme.at(day, palette, true) }
    readonly property real margin: 8 + border.width
    color: c("#ffffff")
    border.color: c("#d5dbe0")
    function alignOf(a) { return a === "left" ? Text.AlignLeft : a === "right" ? Text.AlignRight : Text.AlignHCenter }
    readonly property real nameSize: labelSize > 0 ? labelSize : Math.max(13, Math.min(40, height * 0.14))

    Text {
        id: nameText
        x: tile.margin
        y: tile.margin
        width: tile.width - 2 * tile.margin
        horizontalAlignment: tile.alignOf(tile.labelAlign)
        elide: Text.ElideRight
        textFormat: Text.PlainText
        text: tile.name
        font.pixelSize: tile.nameSize
        font.bold: true
        color: tile.c("#1b1f24")
    }
    // The value now: a third of the room under the name, at most.
    Row {
        id: valueRow
        visible: tile.numberAt === "above"
        height: visible ? implicitHeight : 0
        readonly property real size: Math.max(14, Math.min((tile.height - nameText.y - nameText.height) * 0.3 / 1.2,
                                                         tile.far ? 120 : 90))
        x: tile.margin + (tile.valueAlign === "left" ? 0 : tile.valueAlign === "right" ? tile.width - 2 * tile.margin - width
                                                     : (tile.width - 2 * tile.margin - width) / 2)
        y: nameText.y + nameText.height
        spacing: 6
        Text {
            id: number
            text: tile.shown.text
            font.pixelSize: valueRow.size
            font.bold: true
            color: tile.stale ? tile.c("#9aa3ab") : tile.c("#1b1f24")
        }
        Text {
            anchors.baseline: number.baseline
            text: tile.shown.unit
            font.pixelSize: Math.max(11, number.font.pixelSize * (tile.shown.side ? 0.45 : 0.38))
            font.bold: !!tile.shown.side
            color: tile.shown.side === "port" ? tile.k("#c81e1e") : tile.shown.side === "starboard" ? tile.k("#15803d")
                 : tile.c("#5b6670")
        }
    }

    // The line's room, and its scale: the lowest to the highest shown, a little apart.
    readonly property var range: {
        let lo = Infinity, hi = -Infinity
        for (const p of drawn) if (isFinite(p)) { lo = Math.min(lo, p); hi = Math.max(hi, p) }
        if (lo === Infinity) return null
        const pad = hi > lo ? (hi - lo) * 0.1 : Math.max(Math.abs(hi) * 0.05, 0.5)
        return { "lo": lo - pad, "hi": hi + pad, "min": lo, "max": hi }
    }
    // The highest and lowest written with as many decimals as tell them apart.
    function fmt(v) {
        const span = range ? range.max - range.min : 0
        const d = span >= 10 ? 0 : span >= 1 ? 1 : span >= 0.1 ? 2 : 3
        return v.toFixed(Math.min(d, Math.abs(v) >= 1000 ? 0 : 3))
    }
    // Under the line's left end, how long ago it is: "90 seconds ago",
    // "12 minutes ago", "6 hours ago"; "now" under its right end.
    // Moved on the timeline, both ends say when they are ("in 5 minutes" ahead).
    function whenText(ago) {
        if (Math.abs(ago) < every) return "now"
        const s = Math.abs(ago)
        const d = s < 120 ? Math.round(s) + " seconds" : s < 7200 ? Math.round(s / 60) + " minutes"
                : ((s / 3600) % 1 === 0 ? s / 3600 : (s / 3600).toFixed(1)) + " hours"
        return ago > 0 ? d + " ago" : "in " + d
    }
    readonly property string agoText: whenText((capacity - 1) * every - shiftS)
    readonly property real smallSize: Math.max(11, Math.min(16, tile.nameSize * 0.6))

    Item {
        id: plot
        x: tile.margin
        y: tile.numberAt === "above" ? valueRow.y + valueRow.height + 4 : nameText.y + nameText.height + 4
        width: tile.width - 2 * tile.margin
        height: Math.max(20, tile.height - tile.margin - y - spanLabel.height - 2)

        // The line's pieces, a list of points each (a gap between them).
        readonly property var runs: {
            const r = tile.range
            const pts = tile.drawn
            if (!r || pts.length === 0) return []
            const step = plot.width / Math.max(1, tile.capacity - 1)
            const x0 = plot.width - (tile.endIndex - tile.startIndex) * step
            const out = []
            let run = []
            for (let i = 0; i < pts.length; i++) {
                const v = pts[i]
                if (!isFinite(v)) {
                    if (run.length > 1) out.push(run)
                    run = []
                    continue
                }
                run.push(Qt.point(x0 + i * step, plot.height * (1 - (v - r.lo) / (r.hi - r.lo))))
            }
            if (run.length > 1) out.push(run)
            return out
        }
        readonly property bool over: tile.numberAt === "over"
        readonly property color ink: tile.stale ? tile.c("#9aa3ab") : tile.k("#0b6fa4")
        // Under the number: the line filled down to the bottom, faint, so the number stays clear.
        Shape {
            visible: plot.over
            anchors.fill: parent
            ShapePath {
                strokeColor: "transparent"
                fillColor: Qt.alpha(plot.ink, 0.16)
                PathMultiline {
                    // Worked out only while it's shown.
                    paths: !plot.over ? [] : plot.runs.map(run => run.concat([Qt.point(run[run.length - 1].x, plot.height),
                                                                              Qt.point(run[0].x, plot.height)]))
                }
            }
        }
        // The highest and lowest shown: a faint line each, with its value.
        Repeater {
            model: tile.range ? [{ "v": tile.range.max }, { "v": tile.range.min }] : []
            Item {
                required property var modelData
                readonly property real py: plot.height * (1 - (modelData.v - tile.range.lo) / (tile.range.hi - tile.range.lo))
                Rectangle { y: parent.py; width: plot.width; height: 1; color: tile.c("#e3e8ec") }
                Text {
                    y: parent.py - height - 1
                    text: tile.fmt(modelData.v)
                    font.pixelSize: tile.smallSize
                    color: tile.c("#5b6670")
                }
            }
        }
        Shape {
            anchors.fill: parent
            ShapePath {
                strokeColor: plot.over ? Qt.alpha(plot.ink, 0.45) : plot.ink
                strokeWidth: Math.max(2, Math.min(4, plot.height / 60))
                fillColor: "transparent"
                joinStyle: ShapePath.RoundJoin
                capStyle: ShapePath.RoundCap
                PathMultiline {
                    paths: plot.runs
                }
            }
        }
        // The number in front of the filled line, as large as fits.
        Row {
            id: overRow
            visible: plot.over
            anchors.centerIn: parent
            spacing: 6
            readonly property real size: Math.max(14, Math.min(plot.height * 0.62, tile.far ? 260 : 180,
                (plot.width - 12) / Math.max(1, overNumber.text.length * 0.62 + overUnit.text.length * 0.25)))
            Text {
                id: overNumber
                text: tile.shown.text
                font.pixelSize: overRow.size
                font.bold: true
                color: tile.stale ? tile.c("#9aa3ab") : tile.c("#1b1f24")
            }
            Text {
                id: overUnit
                anchors.baseline: overNumber.baseline
                text: tile.shown.unit
                font.pixelSize: Math.max(11, overNumber.font.pixelSize * (tile.shown.side ? 0.45 : 0.38))
                font.bold: !!tile.shown.side
                color: tile.shown.side === "port" ? tile.k("#c81e1e") : tile.shown.side === "starboard" ? tile.k("#15803d")
                     : tile.c("#5b6670")
            }
        }
        Text {
            // (Moved ahead past the line: nothing to wait for.)
            visible: !tile.range && !plot.over && tile.shiftS <= 0
            anchors.centerIn: parent
            text: "Waiting for values"
            font.pixelSize: tile.smallSize
            color: tile.c("#5b6670")
        }
    }
    Text {
        anchors { left: parent.left; leftMargin: tile.margin; bottom: parent.bottom; bottomMargin: tile.margin }
        text: tile.agoText
        font.pixelSize: tile.smallSize
        color: tile.c("#5b6670")
    }
    Text {
        id: spanLabel
        anchors { right: parent.right; rightMargin: tile.margin + tile.markRoom; bottom: parent.bottom; bottomMargin: tile.margin }
        text: tile.stale ? "Not updating" : tile.whenText(-tile.shiftS)
        font.pixelSize: tile.smallSize
        color: tile.stale ? tile.c("#9a3412") : tile.c("#5b6670")
    }
}
