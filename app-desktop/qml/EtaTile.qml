// The ETA tile (FR-NAV-013): when the boat will be at the next route point,
// or at the end of the route (the tile's choice): the time of day large, how long and how far
// under it. From the core's route while following it, at the boat's speed; before setting off,
// the whole route at the cruising speed.
import QtQuick

Rectangle {
    id: tile
    property bool has: false
    property string note: ""
    property string timeText: "--"
    property string lineText: ""
    property string name: ""
    property string palette: "day"
    property string layout: "standard"
    property string labelAlign: "center"
    property string valueAlign: "center"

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
    Column {
        visible: tile.has
        anchors { left: parent.left; right: parent.right; top: label.bottom; bottom: parent.bottom; margins: tile.margin }
        Text {
            width: parent.width
            height: parent.height - line.height
            horizontalAlignment: tile.valueAlign === "left" ? Text.AlignLeft : tile.valueAlign === "right" ? Text.AlignRight : Text.AlignHCenter
            verticalAlignment: Text.AlignVCenter
            fontSizeMode: Text.Fit
            minimumPixelSize: 10
            font.pixelSize: 120
            font.bold: true
            text: tile.timeText
            color: tile.c("#1b1f24")
        }
        Text {
            id: line
            width: parent.width
            horizontalAlignment: Text.AlignHCenter
            // Two lines on a narrow tile, rather than cut off.
            wrapMode: Text.WordWrap
            maximumLineCount: 2
            elide: Text.ElideRight
            text: tile.lineText
            font.pixelSize: Math.max(12, Math.min(tile.far ? 26 : 18, tile.height * 0.1))
            color: tile.c("#5b6670")
        }
    }
}
