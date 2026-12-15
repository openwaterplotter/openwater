// An image tile: a picture the user chose, kept in the app's pictures folder
// (pictures.rs), framed in the tile as set up in its PictureFrame (zoomed and moved by hand). An
// optional caption along the bottom.
import QtQuick
import QtQuick.Effects

Rectangle {
    id: tile
    // The picture's file URL, "" for none yet.
    property url source: ""
    // Where it sits in the tile (PictureFrame): 0 is all of it.
    property real zoom: 0
    property real px: 0.5
    property real py: 0.5
    // The setup's frame: moved by hand, `moved` saying where.
    property bool interactive: false
    signal moved(real zoom, real px, real py)
    property string caption: ""
    property string palette: "day"
    function c(day) { return Theme.at(day, palette, false) }

    color: c("#ffffff")
    border.color: c("#d5dbe0")
    clip: true

    // The picture and its caption, cut to the inside of the tile's rounded border (clip alone
    // cuts square corners): drawn into a texture (`layer.enabled`), which the MultiEffect shows
    // only where the mask (a rounded rectangle, itself never drawn) is.
    Item {
        id: inside
        anchors { fill: parent; margins: tile.border.width }
        readonly property real corner: Math.max(0, tile.radius - tile.border.width)
        layer.enabled: corner > 0
        layer.effect: MultiEffect {
            maskEnabled: true
            maskSource: mask
            maskThresholdMin: 0.5
            maskSpreadAtMin: 1.0
        }

        PictureFrame {
            id: picture
            anchors.fill: parent
            source: tile.source
            zoom: tile.zoom
            px: tile.px
            py: tile.py
            interactive: tile.interactive
            onMoved: (z, x, y) => tile.moved(z, x, y)
        }
        Rectangle {
            visible: tile.caption !== ""
            anchors { left: parent.left; right: parent.right; bottom: parent.bottom }
            height: captionText.implicitHeight + 10
            color: Theme.keep("#99000000")
            Text {
                id: captionText
                anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter; margins: 8 }
                horizontalAlignment: Text.AlignHCenter
                elide: Text.ElideRight
                text: tile.caption
                font.pixelSize: Math.max(12, Math.min(20, tile.height * 0.08))
                color: Theme.keep("#ffffff")
            }
        }
    }
    Item {
        id: mask
        anchors.fill: inside
        layer.enabled: true
        visible: false
        Rectangle { anchors.fill: parent; radius: inside.corner; color: "black" } // bare color: a mask, never drawn
    }
    Text {
        visible: tile.source.toString() === "" || picture.status === Image.Error
        anchors.centerIn: parent
        width: parent.width - 16
        horizontalAlignment: Text.AlignHCenter
        wrapMode: Text.WordWrap
        text: picture.status === Image.Error ? "The picture can't be shown" : "No picture yet"
        font.pixelSize: 14
        color: tile.c("#8c96a0")
    }
}
