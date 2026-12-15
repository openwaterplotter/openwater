// The Getting started tile: on the Default dashboard, how to make it your
// own, with a button that unlocks it for editing. Like any tile, removed with its ✕ once read.
import QtQuick

Rectangle {
    id: tile
    // Unlocked: the steps; locked: what the dashboard is, and the button.
    property bool editing: false
    property string palette: "day"
    property string layout: "standard"
    signal editTapped()

    readonly property bool far: layout === "far"
    function c(day) { return Theme.at(day, palette, false) }
    readonly property real margin: 10 + border.width
    // Text sized to the tile, the same for both faces.
    readonly property real body: Math.max(13, Math.min(22, Math.min(height * 0.075, width * 0.05)))

    color: c("#ffffff")
    border.color: c("#d5dbe0")

    Column {
        id: words
        x: tile.margin
        // While editing, below the tile's ✕ in its corner.
        y: tile.editing ? 52 : tile.margin
        width: tile.width - 2 * tile.margin
        spacing: tile.body * 0.5
        Text {
            width: parent.width
            wrapMode: Text.WordWrap
            text: tile.editing ? "Editing your dashboard" : "Make this dashboard yours"
            font.pixelSize: tile.body * 1.3
            font.bold: true
            color: tile.c("#1b1f24")
        }
        Text {
            width: parent.width
            wrapMode: Text.WordWrap
            textFormat: Text.PlainText
            lineHeight: 1.15
            text: tile.editing
                  ? "• Drag a tile to move it.\n• Drag its bottom-right corner to resize it.\n• Tap a tile to change what it shows.\n• Tap an empty space to add a tile.\n• Tap ✕ to remove a tile, this one too.\n\nTap Done at the top when you've finished."
                  : "Show the numbers you care about, the tide, the wind, and more. Swipe left or right for your other dashboards."
            font.pixelSize: tile.body
            color: tile.c("#3d4650")
        }
    }
    // Unlocks the dashboard (the same as the padlock under it).
    Rectangle {
        visible: !tile.editing
        anchors { left: parent.left; leftMargin: tile.margin; top: words.bottom; topMargin: tile.body }
        width: Math.min(parent.width - 2 * tile.margin, editText.implicitWidth + 40)
        height: Math.max(44, tile.body * 2.4)
        radius: 8
        color: editTap.pressed ? Theme.keep("#c2410c") : Theme.keep("#ea580c")
        Text {
            id: editText
            anchors.centerIn: parent
            text: "Edit dashboard"
            font.pixelSize: tile.body
            font.bold: true
            color: Theme.keep("#ffffff")
        }
        TapHandler {
            id: editTap
            gesturePolicy: TapHandler.ReleaseWithinBounds
            onTapped: tile.editTapped()
        }
    }
}
