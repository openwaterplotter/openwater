// An engine tile (docs/10 §10.12, "Engine, with zones"): one
// engine or generator, a row for each part chosen at setup (RPM, temperature, oil pressure...): its
// label, a bar with the normal zone shaded green and the danger zone red, and the value; in danger
// the value turns red. A mark, never an alarm. A stopped engine says so; old values are grayed.
import QtQuick

Rectangle {
    id: tile
    // The rows: [{label, text, fraction (0 to 1; -1: no bar), zones: [{from, to, kind}], danger}].
    property var rows: []
    property bool stopped: false
    property bool stale: false
    property string name: ""
    property string palette: "day"
    property string layout: "standard"
    property string labelAlign: "center"

    readonly property bool far: layout === "far"
    function c(day) { return Theme.at(day, palette, false) }
    readonly property real margin: 8 + border.width
    readonly property int count: Math.max(1, rows.length)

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
        text: tile.name + (tile.stopped ? " · stopped" : "")
        font.pixelSize: tile.far ? Math.max(16, Math.min(40, tile.height * 0.12)) : Math.max(13, Math.min(20, tile.height * 0.09))
        font.bold: tile.far
        color: tile.far ? tile.c("#1b1f24") : tile.c("#5b6670")
    }

    Column {
        id: area
        x: tile.margin
        y: label.y + label.height + 4
        width: Math.max(1, tile.width - 2 * tile.margin)
        height: Math.max(1, tile.height - y - tile.margin)
        readonly property real rowH: height / tile.count
        readonly property real textSize: Math.max(11, Math.min(tile.far ? 34 : 24, rowH * 0.5, width * 0.065))
        Repeater {
            model: tile.rows
            Item {
                id: line
                required property var modelData
                readonly property var r: modelData
                width: area.width
                height: area.rowH
                Text {
                    id: name
                    width: area.width * 0.24
                    anchors.verticalCenter: parent.verticalCenter
                    elide: Text.ElideRight
                    text: line.r.label
                    font.pixelSize: area.textSize * 0.72
                    font.bold: tile.far
                    color: line.r.danger ? tile.c("#d92d20") : tile.far ? tile.c("#1b1f24") : tile.c("#5b6670")
                }
                Text {
                    id: value
                    anchors { right: parent.right; verticalCenter: parent.verticalCenter }
                    width: line.r.fraction >= 0 ? area.width * 0.3 : area.width - name.width
                    horizontalAlignment: Text.AlignRight
                    elide: Text.ElideLeft
                    text: line.r.text
                    font.pixelSize: area.textSize
                    font.bold: true
                    color: tile.stale ? tile.c("#9aa3ab") : line.r.danger ? tile.c("#d92d20") : tile.c("#1b1f24")
                }
                // The bar: the track, its zones, the level.
                Item {
                    visible: line.r.fraction >= 0 || line.r.zones.length > 0
                    anchors { left: name.right; right: value.left; leftMargin: 6; rightMargin: 10; verticalCenter: parent.verticalCenter }
                    height: Math.max(6, Math.min(16, line.height * 0.32))
                    Rectangle { anchors.fill: parent; radius: height / 2; color: tile.c("#d5dbe0") }
                    Repeater {
                        model: line.r.zones
                        Rectangle {
                            required property var modelData
                            x: modelData.from * parent.width
                            width: Math.max(0, (modelData.to - modelData.from) * parent.width)
                            height: parent.height
                            radius: 3
                            color: modelData.kind === "danger" ? tile.c("#d92d20") : tile.c("#16a34a")
                            opacity: 0.45
                        }
                    }
                    Rectangle {
                        visible: line.r.fraction >= 0
                        width: Math.max(height, line.r.fraction * parent.width)
                        height: parent.height
                        radius: height / 2
                        color: tile.stale || tile.stopped ? tile.c("#9aa3ab") : line.r.danger ? tile.c("#d92d20") : tile.c("#1b1f24")
                    }
                }
            }
        }
    }
}
