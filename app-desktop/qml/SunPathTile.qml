// The sun's path across the sky today: its height from midnight to midnight
// where the boat is, the part above the horizon drawn as its arc, and where it is at the Clock's
// time (so it follows the timeline). Below: sunrise, sunset and how high it gets. The page gives
// the day's heights from the core's sky (sky.rs) and the words.
import QtQuick

Rectangle {
    id: tile
    // The day's heights: [{t, alt}] (unix s, degrees), midnight to midnight; and now.
    property var samples: []
    property real now: NaN
    // Sunrise and sunset ("07:21", or "--"), the highest point ("Highest 61° at 13:12"), where
    // the sun is now ("32° up", "Below the horizon") and which time the times are in.
    property string riseText: "--"
    property string setText: "--"
    property string highText: ""
    property string nowText: ""
    property string zoneText: ""
    // Instead of the picture: "Waiting for the boat's position".
    property string note: ""
    property string name: ""
    property string palette: "day"
    property string layout: "standard"
    property string labelAlign: "center"

    readonly property bool far: layout === "far"
    function c(day) { return Theme.at(day, palette, false) }
    readonly property real margin: 8 + border.width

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
        font.pixelSize: tile.far ? Math.max(16, Math.min(40, tile.height * 0.14)) : Math.max(13, Math.min(20, tile.height * 0.1))
        font.bold: tile.far
        color: tile.far ? tile.c("#1b1f24") : tile.c("#5b6670")
    }

    Text {
        visible: tile.note !== ""
        anchors { left: parent.left; right: parent.right; top: label.bottom; bottom: parent.bottom; margins: tile.margin }
        horizontalAlignment: Text.AlignHCenter
        verticalAlignment: Text.AlignVCenter
        wrapMode: Text.WordWrap
        text: tile.note
        font.pixelSize: Math.max(13, Math.min(20, tile.height * 0.1))
        color: tile.c("#5b6670")
    }

    // The path: the horizon across, the day's heights as a curve over it, the arc above the
    // horizon shaded, the sun where it is now. Drawn again only when the day or the time changes.
    Canvas {
        id: arc
        visible: tile.note === "" && tile.samples.length > 1
        x: tile.margin
        y: label.y + label.height + 4
        width: parent.width - 2 * tile.margin
        height: Math.max(1, (tile.height - y - tile.margin) * 0.66)
        readonly property string look: tile.palette + width + "x" + height + tile.samples.length
                                       + (tile.samples.length ? tile.samples[0].t : 0) + tile.now
        onLookChanged: requestPaint()
        onPaint: {
            const g = getContext("2d")
            g.reset()
            const s = tile.samples
            if (s.length < 2) return
            const t0 = s[0].t, t1 = s[s.length - 1].t
            // The horizon two thirds of the way down: the arc above it, up to the day's highest,
            // gets that room; the night below, down to its lowest, the rest, on a scale of its own.
            let hi = 10, lo = -10
            for (const p of s) { hi = Math.max(hi, p.alt); lo = Math.min(lo, p.alt) }
            const pad = 6
            const horizon = pad + (height - 2 * pad) * 0.68
            const x = t => (t - t0) / (t1 - t0) * width
            const y = a => a >= 0 ? horizon - a / hi * (horizon - pad)
                                  : horizon + a / lo * (height - pad - horizon)
            // The arc above the horizon, shaded, then the whole curve: amber up, gray down.
            g.fillStyle = Theme.keep("#fde68a")
            g.beginPath()
            g.moveTo(0, horizon)
            for (const p of s) g.lineTo(x(p.t), Math.min(horizon, y(p.alt)))
            g.lineTo(width, horizon)
            g.closePath()
            g.fill()
            g.lineWidth = 2
            for (let i = 1; i < s.length; i++) {
                const a = s[i - 1], b = s[i]
                g.strokeStyle = (a.alt + b.alt) / 2 > 0 ? Theme.keep("#f59e0b") : tile.c("#9aa5ae")
                g.beginPath(); g.moveTo(x(a.t), y(a.alt)); g.lineTo(x(b.t), y(b.alt)); g.stroke()
            }
            g.strokeStyle = tile.c("#5b6670")
            g.lineWidth = 1.5
            g.beginPath(); g.moveTo(0, horizon + 0.5); g.lineTo(width, horizon + 0.5); g.stroke()
            // The sun now, on the curve: filled while up, an outline while below.
            if (!isNaN(tile.now) && tile.now >= t0 && tile.now <= t1) {
                let alt = s[0].alt
                for (let i = 1; i < s.length; i++) {
                    if (s[i].t >= tile.now) {
                        const a = s[i - 1], b = s[i]
                        alt = a.alt + (b.alt - a.alt) * (tile.now - a.t) / Math.max(1, b.t - a.t)
                        break
                    }
                }
                const r = Math.max(5, Math.min(11, height * 0.08))
                g.beginPath(); g.arc(x(tile.now), y(alt), r, 0, 2 * Math.PI)
                g.fillStyle = alt > 0 ? Theme.keep("#f59e0b") : tile.c("#ffffff")
                g.fill()
                g.lineWidth = 2
                g.strokeStyle = alt > 0 ? Theme.keep("#b45309") : tile.c("#5b6670")
                g.stroke()
            }
        }
    }

    // Sunrise and sunset under the horizon's two ends; then the highest point and where it is
    // now, as many lines as fit whole, most useful first.
    Column {
        id: lines
        visible: tile.note === ""
        anchors { left: parent.left; right: parent.right; top: arc.bottom; bottom: parent.bottom
                  leftMargin: tile.margin; rightMargin: tile.margin; bottomMargin: tile.margin; topMargin: 2 }
        clip: true
        readonly property var texts: ["Sunrise " + tile.riseText + "  ·  Sunset " + tile.setText, tile.nowText, tile.highText, tile.zoneText]
            .filter(t => t !== "")
        readonly property int fits: Math.max(0, Math.min(texts.length, Math.floor(height / (10 * 1.35))))
        readonly property real lineSize: Math.max(10, Math.min(17, height / (Math.max(1, fits) * 1.35)))
        Repeater {
            model: lines.texts.slice(0, lines.fits)
            Text {
                required property string modelData
                required property int index
                width: lines.width
                horizontalAlignment: Text.AlignHCenter
                fontSizeMode: Text.HorizontalFit
                minimumPixelSize: 9
                text: modelData
                font.pixelSize: lines.lineSize
                font.bold: index === 0
                color: index === 0 ? tile.c("#1b1f24") : modelData === tile.zoneText ? tile.c("#5b6670") : tile.c("#3d4650")
            }
        }
    }
}
