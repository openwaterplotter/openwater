// A tide times tile (FR-ENV-001): the next highs and lows at the station
// nearest the boat, as many as fit, each with its day, time and height; the next one in bold.
// From the Clock's time, so it follows the timeline.
import QtQuick

Rectangle {
    id: tile
    property bool has: false
    property string note: ""
    // [{high, dayText, timeText, heightText}], soonest first.
    property var turns: []
    property string stationText: ""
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
        font.pixelSize: tile.far ? Math.max(16, Math.min(40, tile.height * 0.12)) : Math.max(13, Math.min(20, tile.height * 0.09))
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
        anchors { left: parent.left; right: parent.right; top: label.bottom; topMargin: 4; bottom: station.top; margins: tile.margin }
        // A row's height: rows of about 1 cm, at least 22 px, as many as fit.
        readonly property real rowH: Math.max(22, Math.min(tile.far ? 64 : 46, height / Math.max(1, Math.min(tile.turns.length, 6))))
        readonly property int shown: Math.max(1, Math.floor(height / rowH))
        Column {
            width: parent.width
            Repeater {
                model: tile.turns.slice(0, area.shown)
                Item {
                    required property var modelData
                    required property int index
                    width: area.width
                    height: area.rowH
                    readonly property real size: Math.max(12, height * 0.5)
                    readonly property color ink: index === 0 ? tile.c("#1b1f24") : tile.c("#3d4650")
                    Text {
                        id: kind
                        anchors { left: parent.left; verticalCenter: parent.verticalCenter }
                        width: parent.width * 0.22
                        text: parent.modelData.high ? "▲ High" : "▼ Low"
                        font.pixelSize: parent.size * 0.8
                        font.bold: parent.index === 0
                        color: parent.modelData.high ? Theme.keep("#1d4ed8") : tile.c("#5b6670")
                        elide: Text.ElideRight
                    }
                    Text {
                        anchors { left: kind.right; right: heightText.left; rightMargin: 6; verticalCenter: parent.verticalCenter }
                        text: parent.modelData.dayText + "  " + parent.modelData.timeText
                        font.pixelSize: parent.size
                        font.bold: parent.index === 0
                        color: parent.ink
                        elide: Text.ElideRight
                    }
                    Text {
                        id: heightText
                        anchors { right: parent.right; verticalCenter: parent.verticalCenter }
                        text: parent.modelData.heightText
                        font.pixelSize: parent.size
                        font.bold: parent.index === 0
                        color: parent.ink
                    }
                }
            }
        }
    }
    Text {
        id: station
        visible: tile.has
        anchors { left: parent.left; right: parent.right; bottom: parent.bottom; margins: tile.margin }
        horizontalAlignment: Text.AlignHCenter
        elide: Text.ElideRight
        text: tile.stationText
        font.pixelSize: Math.max(11, Math.min(15, tile.height * 0.07))
        color: tile.c("#5b6670")
    }
}
