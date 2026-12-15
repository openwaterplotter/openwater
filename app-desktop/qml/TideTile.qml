// A tide tile (docs/10 §10.12): the tide now at the tide station nearest the boat,
// predicted on this device (FR-ENV-001): its height, rising or falling, the next high or low and
// which station; as words and numbers, or with the curve. A curve tile wider than tall puts the
// numbers on the left and the curve from now on the right, reaching further ahead the wider it is
// (the page asks for `curveWidth`'s worth). The page asks the core and words
// the figures in the sailor's units; this only lays them out.
import QtQuick

Rectangle {
    id: tile
    // The words: the height now ("2.4 m"), "Rising"/"Falling", the next turn ("High 14:32 · 3.1 m"),
    // the station ("Seattle · 3.2 nm"). `note` instead when there's no tide to show.
    property string heightText: ""
    property bool rising: true
    property bool hasTrend: false
    property string nextText: ""
    property string stationText: ""
    property string note: ""
    // The curve: [[unix, metres]...], its highs and lows [{unix, height_m, high, label}], now, and
    // a day's name for a unix time ("Sat"), for the midnights in a long curve.
    property var curve: []
    property var turns: []
    property real at: 0
    property var dayName: function (unix) { return "" }
    property string shape: "number"
    property string name: ""
    property string palette: "day"
    property string layout: "standard"
    property string labelAlign: "center"
    property string valueAlign: "center"

    readonly property bool far: layout === "far"
    readonly property bool graph: shape === "curve"
    // Wider than tall: the numbers beside the curve, which runs from now.
    readonly property bool wide: graph && width > height * 1.3
    // How wide the curve is drawn, for the page to ask for as many hours.
    readonly property real curveWidth: art.width
    function c(day) { return Theme.at(day, palette, false) }
    function k(day) { return Theme.at(day, palette, true) }
    readonly property real margin: 8 + border.width
    readonly property int align: wide ? Text.AlignLeft
                               : valueAlign === "left" ? Text.AlignLeft : valueAlign === "right" ? Text.AlignRight : Text.AlignHCenter

    color: c("#ffffff")
    border.color: c("#d5dbe0")

    Text {
        id: label
        x: tile.margin
        y: tile.margin
        width: parent.width - 2 * tile.margin
        horizontalAlignment: tile.labelAlign === "left" ? Text.AlignLeft
                           : tile.labelAlign === "right" ? Text.AlignRight : Text.AlignHCenter
        elide: Text.ElideRight
        textFormat: Text.PlainText
        text: tile.name
        font.pixelSize: tile.far ? Math.max(16, Math.min(40, tile.height * 0.12)) : Math.max(13, Math.min(20, tile.height * 0.09))
        font.bold: tile.far
        color: tile.far ? tile.c("#1b1f24") : tile.c("#5b6670")
    }

    Item {
        id: area
        x: tile.margin
        y: label.y + label.height + 2
        width: Math.max(1, tile.width - 2 * tile.margin)
        height: Math.max(1, tile.height - y - tile.margin)
        // The numbers' part: all of it, or the left of a wide tile.
        readonly property real numbersWidth: tile.wide ? Math.max(110, Math.min(width * 0.34, 260)) : width
        readonly property real small: Math.max(11, Math.min(tile.far ? 26 : 18, height * (tile.wide ? 0.13 : 0.11),
                                                            numbersWidth * 0.08))

        // No tide: why ("No tide station near", "Waiting for the boat's position").
        Text {
            visible: tile.note !== ""
            anchors.fill: parent
            horizontalAlignment: Text.AlignHCenter
            verticalAlignment: Text.AlignVCenter
            wrapMode: Text.WordWrap
            text: tile.note
            font.pixelSize: area.small
            color: tile.c("#5b6670")
        }

        // The numbers: above the curve, or on the left of a wide tile.
        Column {
            id: numbers
            visible: tile.note === ""
            width: area.numbersWidth
            spacing: 2
            Text {
                id: big
                width: parent.width
                height: tile.wide ? area.height * 0.42 : tile.graph ? area.height * 0.3 : area.height * 0.45
                horizontalAlignment: tile.align
                verticalAlignment: Text.AlignVCenter
                fontSizeMode: Text.Fit
                minimumPixelSize: 10
                font.pixelSize: 80
                font.bold: true
                text: tile.heightText + (tile.hasTrend ? (tile.rising ? " ↑" : " ↓") : "")
                color: tile.c("#1b1f24")
            }
            Text {
                visible: !tile.graph || tile.wide
                width: parent.width
                horizontalAlignment: tile.align
                elide: Text.ElideRight
                text: tile.hasTrend ? (tile.rising ? "Rising" : "Falling") : ""
                font.pixelSize: area.small * 1.15
                font.bold: true
                color: tile.c("#0b6fa4")
            }
            // A curve tile that isn't wide has its curve here, between the height and the words.
            Item {
                id: slot
                visible: tile.graph && !tile.wide
                width: parent.width
                height: visible ? area.height - big.height - nextLine.height - stationLine.height - 6 : 0
            }
            Text {
                id: nextLine
                width: parent.width
                horizontalAlignment: tile.align
                wrapMode: tile.wide ? Text.WordWrap : Text.NoWrap
                elide: Text.ElideRight
                maximumLineCount: 2
                text: tile.nextText
                font.pixelSize: area.small
                color: tile.c("#1b1f24")
            }
            Text {
                id: stationLine
                width: parent.width
                horizontalAlignment: tile.align
                wrapMode: tile.wide ? Text.WordWrap : Text.NoWrap
                elide: Text.ElideRight
                maximumLineCount: 2
                text: tile.stationText
                font.pixelSize: area.small * 0.85
                color: tile.c("#5b6670")
            }
        }

        // The curve, now marked; in its slot, or the right of a wide tile.
        Canvas {
            id: art
            visible: tile.graph && tile.note === ""
            x: tile.wide ? numbers.width + 12 : 0
            y: tile.wide ? 0 : slot.y
            width: tile.wide ? area.width - x : area.width
            height: tile.wide ? area.height : slot.height
            readonly property string key: JSON.stringify([tile.curve.length, tile.at, tile.palette, width, height, tile.wide,
                                                          tile.curve.length ? tile.curve[0][0] : 0])
            onKeyChanged: requestPaint()
            onPaint: {
                const ctx = getContext("2d")
                ctx.reset()
                const pts = tile.curve
                if (!pts || pts.length < 2 || width < 4 || height < 4) return
                const t0 = pts[0][0], t1 = pts[pts.length - 1][0]
                let lo = Infinity, hi = -Infinity
                for (const p of pts) { lo = Math.min(lo, p[1]); hi = Math.max(hi, p[1]) }
                const pad = Math.max(0.1, (hi - lo) * 0.12)
                lo -= pad; hi += pad
                const font = Math.round(area.small * 0.8)
                // A curve over a midnight has the day's name at the top, above the highs' times.
                const midnight = new Date(t0 * 1000)
                midnight.setHours(24, 0, 0, 0)
                const days = midnight.getTime() / 1000 < t1
                // Room for two lines (time, height) over a high and under a low; a short curve has
                // them on one line, so it isn't flattened.
                const lines = height < 9 * font ? 1 : 2
                const top = (days ? font + 4 : 0) + lines * (font + 2) + 4, bottom = height - lines * (font + 2) - 6
                const x = t => (t - t0) / (t1 - t0) * width
                const y = h => bottom - (h - lo) / (hi - lo) * (bottom - top)
                ctx.font = font + "px \"" + Qt.application.font.family + "\""
                // Midnights, with the day starting there (a curve over days).
                ctx.textAlign = "left"
                for (let d = new Date(t0 * 1000); ; ) {
                    d.setHours(24, 0, 0, 0)
                    const t = d.getTime() / 1000
                    if (t >= t1) break
                    ctx.beginPath()
                    ctx.moveTo(x(t), 0)
                    ctx.lineTo(x(t), height)
                    ctx.lineWidth = 1
                    ctx.strokeStyle = String(tile.c("#d5dbe0"))
                    ctx.stroke()
                    ctx.fillStyle = String(tile.c("#5b6670"))
                    ctx.fillText(tile.dayName(t), x(t) + 4, font)
                }
                // The water under the curve, then its line.
                ctx.beginPath()
                ctx.moveTo(0, bottom)
                for (const p of pts) ctx.lineTo(x(p[0]), y(p[1]))
                ctx.lineTo(width, bottom)
                ctx.closePath()
                ctx.fillStyle = String(tile.c("#cfe3f0"))
                ctx.fill()
                ctx.beginPath()
                pts.forEach((p, i) => i ? ctx.lineTo(x(p[0]), y(p[1])) : ctx.moveTo(x(p[0]), y(p[1])))
                ctx.lineWidth = 2.5
                ctx.strokeStyle = String(tile.c("#0b6fa4"))
                ctx.stroke()
                // Highs and lows: their time and height, above a high and under
                // a low, the height nearest the curve.
                ctx.fillStyle = String(tile.c("#5b6670"))
                ctx.textAlign = "center"
                for (const t of tile.turns) {
                    if (t.unix < t0 || t.unix > t1) continue
                    const ty = y(t.height_m)
                    const tx = Math.max(26, Math.min(width - 26, x(t.unix)))
                    if (lines === 1) {
                        ctx.fillText(t.label + " · " + t.height, Math.max(44, Math.min(width - 44, x(t.unix))),
                                     t.high ? ty - 5 : ty + font + 3)
                    } else if (t.high) {
                        ctx.fillText(t.label, tx, ty - 7 - font)
                        ctx.fillText(t.height, tx, ty - 5)
                    } else {
                        ctx.fillText(t.height, tx, ty + font + 3)
                        ctx.fillText(t.label, tx, ty + 2 * font + 5)
                    }
                }
                // Now: a line and a dot on the curve (the curve's start, on a wide tile).
                let now = pts[0][1]
                for (const p of pts) if (p[0] <= tile.at) now = p[1]
                const nx = Math.max(2, x(tile.at))
                ctx.beginPath()
                ctx.moveTo(nx, top - font)
                ctx.lineTo(nx, bottom)
                ctx.lineWidth = 2
                ctx.strokeStyle = String(tile.k("#ea580c"))
                ctx.stroke()
                ctx.beginPath()
                ctx.arc(nx, y(now), 5, 0, 2 * Math.PI)
                ctx.fillStyle = String(tile.k("#ea580c"))
                ctx.fill()
            }
        }
    }
}
