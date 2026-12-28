// A wind tile (docs/10 §10.12): the wind's angle off the bow and
// its speed, drawn as a dial, a boat view, a half dial, a strip or one big number (WindArt.js). The
// dashboard's style sets its colors; its label is the tile's own, or Apparent wind / True wind (AWA
// / TWA short). A value the boat doesn't send reads "--"; one that stopped updating is grayed.
import QtQuick
import "WindArt.js" as Art

Rectangle {
    id: tile
    // The wind shown: degrees off the bow (port negative; NaN: none) and its speed as text.
    property real angle: NaN
    property string speedText: "--"
    // The other wind (true beside apparent, or apparent beside true), a marker and a line of text.
    property real otherAngle: NaN
    property string otherText: ""
    property bool stale: false
    // Both winds at once: `angle` and `speedText` are then the apparent wind (orange, "A") and
    // these the true wind (blue, "T"); `otherAngle` and `otherText` aren't used.
    property bool both: false
    property real trueAngle: NaN
    property string trueSpeedText: "--"
    property string shape: "dial"
    // Under the name, small: which true wind it is, where that's over the ground.
    property string note: ""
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

    // The label above the drawing.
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
        id: noteText
        visible: text !== ""
        x: tile.margin
        y: label.y + label.height - 2
        width: label.width
        height: visible ? implicitHeight : 0
        horizontalAlignment: label.horizontalAlignment
        elide: Text.ElideRight
        text: tile.note
        font.pixelSize: Math.max(12, label.font.pixelSize * 0.75)
        color: tile.c("#5b6670")
    }

    // The drawing, in what's left.
    Canvas {
        id: art
        x: tile.margin
        y: noteText.visible ? noteText.y + noteText.height + 2 : label.y + label.height + 2
        width: Math.max(1, tile.width - 2 * tile.margin)
        height: Math.max(1, tile.height - y - tile.margin)
        // What it draws, as one value: it's drawn again when any of it changes.
        readonly property var data: ({
            "a": tile.angle, "speed": tile.speedText, "both": tile.both, "t": tile.trueAngle,
            "tspeed": tile.trueSpeedText, "oa": tile.otherAngle, "other": tile.otherText,
            "stale": tile.stale, "family": Qt.application.font.family, // qmllint disable missing-property
            "col": { "ink": String(tile.c("#1b1f24")), "muted": String(tile.c("#5b6670")),
                     "line": String(tile.c("#d5dbe0")), "track": String(tile.c("#d5dbe0")),
                     "accent": String(tile.k("#ea580c")), "port": String(tile.c("#d92d20")),
                     "stbd": String(tile.c("#16a34a")), "water": String(tile.c("#0b6fa4")),
                     "tile": String(tile.c("#ffffff")) }
        })
        readonly property string key: JSON.stringify([data, tile.shape, width, height, tile.markRoom])
        onKeyChanged: requestPaint()
        onPaint: Art.paint(getContext("2d"), width, height, tile.shape, data, tile.markRoom)
    }
}
