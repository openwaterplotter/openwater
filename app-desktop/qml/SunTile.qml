// A sunrise and sunset tile (docs/10 §10.12): the day's sunrise and sunset
// where the boat is, the hours of daylight, and how long until the next one; with first and last
// light (civil or nautical twilight) if set up so. The page picks the day's times from the core's
// sky (sky.rs) at the Clock's time, so it follows the timeline.
import QtQuick

Rectangle {
    id: tile
    // The day's times as text ("07:21"), or "--"; and the rest of what's said.
    property string riseText: "--"
    property string setText: "--"
    // First and last light, when twilight is shown ("" otherwise).
    property string dawnText: ""
    property string duskText: ""
    property string twilightName: ""
    property string daylightText: ""
    property string nextText: ""
    // Which time the times are in ("Boat time UTC−8"); "" for this device's.
    property string zoneText: ""
    // Instead of the times: "Waiting for the boat's position", "Sun up all day"...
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

    // Sunrise and sunset side by side, each a small sun on the horizon over its time.
    Item {
        id: times
        visible: tile.note === ""
        x: tile.margin
        y: label.y + label.height + 2
        width: parent.width - 2 * tile.margin
        height: Math.max(1, (tile.height - y - tile.margin) * (tile.dawnText !== "" ? 0.6 : 0.72))
        Repeater {
            model: [{ "up": true, "text": tile.riseText, "word": "Sunrise" }, { "up": false, "text": tile.setText, "word": "Sunset" }]
            Item {
                id: sunCell
                required property var modelData
                required property int index
                x: index * times.width / 2
                width: times.width / 2
                height: times.height
                // The time's size: no larger than suits the tile's height.
                readonly property real timeSize: Math.max(14, Math.min(48, tile.height * 0.2))
                // The sun half over the horizon, an arrow up or down beside it, right over its
                // time; the two together in the middle of the space (on a big tile they drifted
                // apart).
                Canvas {
                    id: icon
                    readonly property real s: Math.min(parent.height * 0.32, 34, sunCell.timeSize * 0.75)
                    anchors.horizontalCenter: parent.horizontalCenter
                    y: Math.max(0, (parent.height - height - timeText.height) / 2)
                    width: s * 1.6; height: s
                    readonly property string look: tile.palette + s
                    onLookChanged: requestPaint()
                    onPaint: {
                        const g = getContext("2d")
                        g.reset()
                        const r = height * 0.42, cx = width / 2 - r * 0.25, base = height * 0.8
                        g.fillStyle = Theme.keep("#f59e0b")
                        g.beginPath(); g.arc(cx, base, r, Math.PI, 2 * Math.PI); g.fill()
                        g.strokeStyle = tile.c("#5b6670")
                        g.lineWidth = 1.5
                        g.beginPath(); g.moveTo(0, base + 0.5); g.lineTo(width, base + 0.5); g.stroke()
                        // The arrow: up at sunrise, down at sunset.
                        const ax = width - r * 0.55, top = height * 0.12, bottom = base - 3
                        g.beginPath()
                        g.moveTo(ax, top); g.lineTo(ax, bottom)
                        if (sunCell.modelData.up) { g.moveTo(ax - 4, top + 4); g.lineTo(ax, top); g.lineTo(ax + 4, top + 4) }
                        else { g.moveTo(ax - 4, bottom - 4); g.lineTo(ax, bottom); g.lineTo(ax + 4, bottom - 4) }
                        g.stroke()
                    }
                }
                // Kept clear of the other time, so the two never fill their halves and touch in
                // the middle, on a bigger tile too: a margin each side of a fifth of its
                // half, and no larger than suits the tile's height.
                Text {
                    id: timeText
                    anchors { top: icon.bottom; left: parent.left; right: parent.right
                              leftMargin: Math.max(6, parent.width * 0.1); rightMargin: Math.max(6, parent.width * 0.1) }
                    height: Math.min(parent.height - icon.height, sunCell.timeSize * 1.25)
                    horizontalAlignment: Text.AlignHCenter
                    verticalAlignment: Text.AlignVCenter
                    fontSizeMode: Text.Fit
                    minimumPixelSize: 12
                    font.pixelSize: sunCell.timeSize
                    font.bold: true
                    text: sunCell.modelData.text
                    color: tile.c("#1b1f24")
                }
            }
        }
    }

    // What's next, the daylight, and twilight if wanted: a line each, as large as the space
    // allows, none cut off.
    Column {
        id: lines
        visible: tile.note === ""
        anchors { left: parent.left; right: parent.right; top: times.bottom; bottom: parent.bottom
                  leftMargin: tile.margin; rightMargin: tile.margin; bottomMargin: tile.margin }
        clip: true
        readonly property var texts: [tile.nextText, tile.daylightText]
            .concat(tile.dawnText !== "" ? ["First light " + tile.dawnText + "  ·  Last light " + tile.duskText] : [])
            .concat([tile.zoneText])
            .filter(t => t !== "")
        // Only the lines that fit whole at the smallest size (a small tile cut the second in half),
        // most useful first; then as large as those few allow.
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
                color: index < 2 && modelData !== tile.zoneText ? tile.c("#3d4650") : tile.c("#5b6670")
            }
        }
    }
}
