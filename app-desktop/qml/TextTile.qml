// A text tile: a message the user typed, as large as fits the tile, with its
// label over it if it has one. Left, centered or right; as large as fits, or a size chosen.
// For notes and instructions, a heading over a group of tiles, or a dashboard's title.
import QtQuick

Rectangle {
    id: tile
    property string message: ""
    property string name: ""
    property string align: "center"
    // Pixels; 0: as large as fits.
    property int textSize: 0
    // Its border and background; without them, the words sit on the dashboard itself.
    property bool boxed: true
    property string palette: "day"
    property string layout: "standard"
    property string labelAlign: "center"

    readonly property bool far: layout === "far"
    function c(day) { return Theme.at(day, palette, false) }
    readonly property real margin: 10 + border.width

    color: boxed ? c("#ffffff") : "transparent"
    border.color: c("#d5dbe0")

    Text {
        id: label
        visible: tile.name !== ""
        x: tile.margin
        y: tile.margin
        width: parent.width - 2 * tile.margin
        height: visible ? implicitHeight : 0
        horizontalAlignment: tile.labelAlign === "left" ? Text.AlignLeft
                           : tile.labelAlign === "right" ? Text.AlignRight : Text.AlignHCenter
        elide: Text.ElideRight
        textFormat: Text.PlainText
        text: tile.name
        font.pixelSize: tile.far ? Math.max(16, Math.min(40, tile.height * 0.14)) : Math.max(13, Math.min(20, tile.height * 0.1))
        font.bold: tile.far
        color: tile.far ? tile.c("#1b1f24") : tile.c("#5b6670")
    }
    // The message: the largest size at which all of it fits (Text.Fit shrinks it from the top).
    Text {
        anchors {
            left: parent.left; right: parent.right; bottom: parent.bottom
            top: label.visible ? label.bottom : parent.top
            margins: tile.margin
        }
        text: tile.message !== "" ? tile.message : "No message yet"
        textFormat: Text.PlainText
        wrapMode: Text.WordWrap
        fontSizeMode: tile.textSize > 0 ? Text.FixedSize : Text.Fit
        minimumPixelSize: 10
        font.pixelSize: tile.textSize > 0 ? tile.textSize : Math.max(12, Math.min(160, height))
        lineHeight: 1.1
        // A size chosen too large for the tile: cut off at its edge, as the user sees in editing.
        clip: true
        elide: tile.textSize > 0 ? Text.ElideRight : Text.ElideNone
        horizontalAlignment: tile.align === "left" ? Text.AlignLeft : tile.align === "right" ? Text.AlignRight : Text.AlignHCenter
        verticalAlignment: Text.AlignVCenter
        color: tile.message !== "" ? tile.c("#1b1f24") : tile.c("#8c96a0")
    }
}
