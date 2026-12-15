// A position tile (docs/10 §10.12): the boat's latitude and longitude, one above
// the other, as large as the tile allows. Its format (degrees and minutes, with seconds, or decimal
// degrees) is chosen at setup (DashLayout.positionText). No position: "--"; an old one is grayed.
import QtQuick

Rectangle {
    id: tile
    property string latText: "--"
    property string lonText: "--"
    property bool stale: false
    property string name: ""
    property string palette: "day"
    property string layout: "standard"
    property string labelAlign: "center"
    property string valueAlign: "center"

    readonly property bool far: layout === "far"
    function c(day) { return Theme.at(day, palette, false) }
    readonly property real margin: 8 + border.width
    readonly property int align: valueAlign === "left" ? Text.AlignLeft : valueAlign === "right" ? Text.AlignRight : Text.AlignHCenter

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

    // The two lines share what's left; each as big as fits (Text.Fit shrinks from the most).
    Column {
        x: tile.margin
        y: label.y + label.height + 2
        width: Math.max(1, tile.width - 2 * tile.margin)
        height: Math.max(1, tile.height - y - tile.margin)
        Repeater {
            model: [tile.latText, tile.lonText]
            Text {
                required property string modelData
                width: parent.width
                height: parent.height / 2
                horizontalAlignment: tile.align
                verticalAlignment: Text.AlignVCenter
                fontSizeMode: Text.Fit
                minimumPixelSize: 10
                font.pixelSize: 72
                font.bold: true
                text: modelData
                color: tile.stale ? tile.c("#9aa3ab") : tile.c("#1b1f24")
            }
        }
    }
}
