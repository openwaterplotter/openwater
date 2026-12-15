// A moon tile (docs/10 §10.12): the moon as it looks tonight, its phase in
// words and how much is lit, when it rises and sets, and the next full or new moon. From the
// core's sky (sky.rs) at the Clock's time, so it follows the timeline.
import QtQuick

Rectangle {
    id: tile
    // 0 new, 0.25 first quarter, 0.5 full, 0.75 last quarter; and the share lit, 0 to 1.
    property real age: 0
    property real illumination: 0
    // In the southern hemisphere the lit side is the other one.
    property bool south: false
    property bool has: false
    property string phaseText: ""
    property string riseText: "--"
    property string setText: "--"
    property string nextText: ""
    // Which time the times are in ("Boat time UTC−8"); "" for this device's.
    property string zoneText: ""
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
        visible: !tile.has
        anchors { left: parent.left; right: parent.right; top: label.bottom; bottom: parent.bottom; margins: tile.margin }
        horizontalAlignment: Text.AlignHCenter
        verticalAlignment: Text.AlignVCenter
        wrapMode: Text.WordWrap
        text: tile.note
        font.pixelSize: Math.max(13, Math.min(20, tile.height * 0.1))
        color: tile.c("#5b6670")
    }

    // The moon on the left, the words on the right (below it on a tall tile).
    readonly property bool tallTile: height > width * 1.1
    readonly property real topY: label.y + label.height + 4
    readonly property real moonSize: Math.max(10, tallTile ? Math.min(width - 2 * margin, (height - topY - margin) * 0.4)
                                                       : Math.min(height - topY - margin, (width - 2 * margin) * 0.42))
    Canvas {
        id: moon
        visible: tile.has
        x: tile.tallTile ? (tile.width - width) / 2 : tile.margin
        y: tile.topY
        width: tile.moonSize; height: tile.moonSize
        readonly property string look: [tile.age.toFixed(3), tile.illumination.toFixed(3), tile.south, tile.palette, width].join("|")
        onLookChanged: requestPaint()
        onPaint: {
            const g = getContext("2d")
            g.reset()
            const r = width / 2 - 1, cx = width / 2, cy = height / 2
            // The unlit part dark on a light tile and a dark one alike (through the palette it
            // turned light gray on a dark dashboard).
            const dark = Theme.keep("#3d4650"), lit = Theme.keep("#f5e7a1")
            // The dark disc, then the lit half (the right one while it grows, as seen from the
            // north), then the terminator: an ellipse as wide as the lit share is from a half,
            // dark over a crescent, lit over a gibbous moon.
            g.fillStyle = dark
            g.beginPath(); g.arc(cx, cy, r, 0, 2 * Math.PI); g.fill()
            const waxing = tile.age < 0.5
            const rightLit = waxing !== tile.south
            g.fillStyle = lit
            g.beginPath()
            g.arc(cx, cy, r, -Math.PI / 2, Math.PI / 2, !rightLit)
            g.closePath()
            g.fill()
            const k = tile.illumination
            const rx = Math.abs(1 - 2 * k) * r
            g.fillStyle = k < 0.5 ? dark : lit
            g.beginPath()
            g.ellipse(cx - rx, cy - r, 2 * rx, 2 * r)
            g.fill()
            g.strokeStyle = tile.c("#8c96a0")
            g.lineWidth = 1
            g.beginPath(); g.arc(cx, cy, r, 0, 2 * Math.PI); g.stroke()
        }
    }
    Column {
        id: lineBox
        visible: tile.has
        x: tile.tallTile ? tile.margin : moon.x + moon.width + 10
        y: tile.tallTile ? moon.y + moon.height + 6 : tile.topY
        width: tile.tallTile ? tile.width - 2 * tile.margin : tile.width - x - tile.margin
        height: tile.height - y - tile.margin
        clip: true
        // The phase large, then the lines (and which time they're in, if not this device's), each
        // as large as the space allows: none cut off.
        readonly property var lines: [Math.round(tile.illumination * 100) + "% lit", "Rises " + tile.riseText,
                                      "Sets " + tile.setText, tile.nextText].concat(tile.zoneText !== "" ? [tile.zoneText] : [])
        // A line takes about 1.4 times its font's size; the phase about two lines.
        readonly property real small: Math.max(9, Math.min(17, height / (lines.length * 1.4 + 2.1)))
        readonly property real big: Math.max(12, Math.min(26, small * 1.45))
        readonly property int align: tile.tallTile ? Text.AlignHCenter : Text.AlignLeft
        Text {
            width: parent.width
            horizontalAlignment: parent.align
            fontSizeMode: Text.HorizontalFit
            minimumPixelSize: 10
            text: tile.phaseText
            font.pixelSize: parent.big
            font.bold: true
            color: tile.c("#1b1f24")
        }
        Repeater {
            model: parent.lines
            Text {
                required property string modelData
                required property int index
                width: lineBox.width
                horizontalAlignment: lineBox.align
                fontSizeMode: Text.HorizontalFit
                minimumPixelSize: 9
                text: modelData
                font.pixelSize: lineBox.small
                color: index >= 3 ? tile.c("#5b6670") : tile.c("#3d4650")
            }
        }
    }
}
