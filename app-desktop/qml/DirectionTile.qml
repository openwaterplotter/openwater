// A direction tile (docs/10 §10.12): any value that is a
// direction (heading, course over ground, the wind's direction, the current's set), as a turning
// card, a north-up rose, one big number or a tape (DirArt.js), with a second direction marked on it
// if chosen (course over ground with the heading). The dashboard's style sets its colors. A value
// the boat doesn't send reads "--"; one that stopped updating is grayed.
import QtQuick
import "DirArt.js" as Art

Rectangle {
    id: tile
    // Degrees from north (NaN: not sent), and whether it's magnetic.
    property real direction: NaN
    property bool magnetic: false
    // The second direction (NaN: none), whether it's magnetic, and its short name ("COG").
    property real also: NaN
    property bool alsoMagnetic: false
    property string alsoLabel: ""
    property bool stale: false
    property string shape: "rose"
    property string name: ""
    property string palette: "day"
    property string layout: "standard"
    property string labelAlign: "center"
    // Room for the mark in its bottom right corner, which says who gave the value; 0: none.
    property real markRoom: 0

    readonly property bool far: layout === "far"
    function c(day) { return Theme.at(day, palette, false) }
    function k(day) { return Theme.at(day, palette, true) }
    // The space kept clear inside the tile's edges, inside its border.
    readonly property real margin: 8 + border.width

    color: c("#ffffff")
    border.color: c("#d5dbe0")

    // The label above the drawing, as on the other tiles.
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

    // The drawing, in what's left.
    Canvas {
        id: art
        x: tile.margin
        y: label.y + label.height + 2
        width: Math.max(1, tile.width - 2 * tile.margin)
        height: Math.max(1, tile.height - y - tile.margin)
        // What it draws, as one value: it's drawn again when any of it changes.
        readonly property var data: ({
            "dir": tile.direction, "mag": tile.magnetic, "also": tile.also, "alsoMag": tile.alsoMagnetic,
            "alsoLabel": tile.alsoLabel, "stale": tile.stale, "family": Qt.application.font.family, // qmllint disable missing-property
            "col": { "ink": String(tile.c("#1b1f24")), "muted": String(tile.c("#5b6670")),
                     "line": String(tile.c("#d5dbe0")), "accent": String(tile.k("#ea580c")),
                     "water": String(tile.c("#0b6fa4")), "tile": String(tile.c("#ffffff")) }
        })
        readonly property string key: JSON.stringify([data, tile.shape, width, height, tile.markRoom])
        onKeyChanged: requestPaint()
        onPaint: Art.paint(getContext("2d"), width, height, tile.shape, data, tile.markRoom)
    }
}
