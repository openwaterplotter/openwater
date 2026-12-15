// A current tile (FR-ENV-002): the tidal current at the place nearest the
// boat: which way it runs (an arrow, and degrees), how fast, and what it does next ("Slack at
// 2:14 PM", "Strongest 3.1 kn at 4:40 PM"). No flood or ebb words: the
// arrows say it. Predicted on this device; at the Clock's time, so it follows the timeline.
import QtQuick

Rectangle {
    id: tile
    property bool has: false
    property string note: ""
    // Degrees true the water runs toward; NaN at slack.
    property real towardDeg: NaN
    property string speedText: "--"
    property string towardText: ""
    property string nextText: ""
    property string placeText: ""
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
    Item {
        id: area
        visible: tile.has
        anchors { left: parent.left; right: parent.right; top: label.bottom; bottom: parent.bottom; margins: tile.margin }
        readonly property real small: Math.max(11, Math.min(tile.far ? 24 : 17, height * 0.12))
        readonly property real lines: small * 2.8
        // The arrow, the way the water runs (north up), and the speed beside it.
        Item {
            id: arrowBox
            width: Math.max(16, Math.min(parent.height - area.lines, parent.width * 0.4))
            height: width
            Canvas {
                anchors.fill: parent
                rotation: isNaN(tile.towardDeg) ? 0 : tile.towardDeg
                readonly property string key: [isNaN(tile.towardDeg), tile.palette, width].join("|")
                onKeyChanged: requestPaint()
                onPaint: {
                    const g = getContext("2d")
                    g.reset()
                    const w = width, h = height
                    g.strokeStyle = String(tile.c("#d5dbe0"))
                    g.lineWidth = 2
                    g.beginPath(); g.arc(w / 2, h / 2, w / 2 - 2, 0, 2 * Math.PI); g.stroke()
                    if (isNaN(tile.towardDeg)) {
                        // Slack: a ring, no way.
                        g.fillStyle = String(tile.c("#5b6670"))
                        g.beginPath(); g.arc(w / 2, h / 2, w * 0.08, 0, 2 * Math.PI); g.fill()
                        return
                    }
                    g.fillStyle = String(Theme.keep("#1d4ed8"))
                    g.beginPath()
                    g.moveTo(w / 2, h * 0.12)
                    g.lineTo(w * 0.72, h * 0.5)
                    g.lineTo(w * 0.58, h * 0.5)
                    g.lineTo(w * 0.58, h * 0.86)
                    g.lineTo(w * 0.42, h * 0.86)
                    g.lineTo(w * 0.42, h * 0.5)
                    g.lineTo(w * 0.28, h * 0.5)
                    g.closePath()
                    g.fill()
                }
            }
        }
        Column {
            anchors { left: arrowBox.right; leftMargin: 10; right: parent.right; verticalCenter: arrowBox.verticalCenter }
            Text {
                width: parent.width
                height: arrowBox.height * 0.6
                fontSizeMode: Text.Fit
                minimumPixelSize: 10
                font.pixelSize: 80
                font.bold: true
                verticalAlignment: Text.AlignVCenter
                text: tile.speedText
                color: tile.c("#1b1f24")
            }
            Text {
                width: parent.width
                elide: Text.ElideRight
                text: tile.towardText
                font.pixelSize: area.small
                color: tile.c("#5b6670")
            }
        }
        Column {
            anchors { left: parent.left; right: parent.right; bottom: parent.bottom }
            Text {
                width: parent.width
                elide: Text.ElideRight
                text: tile.nextText
                font.pixelSize: area.small * 1.05
                font.bold: true
                color: tile.c("#1b1f24")
            }
            Text {
                width: parent.width
                elide: Text.ElideRight
                text: tile.placeText
                font.pixelSize: area.small * 0.85
                color: tile.c("#5b6670")
            }
        }
    }
}
