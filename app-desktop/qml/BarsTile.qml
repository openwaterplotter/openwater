// A bars tile (docs/10 §10.12): up to 10 percentages side by side (tanks, battery
// charge, engine load), as vertical or horizontal bars. Each bar has its value's own highlight
// limit (the one its Percentage tile uses): a mark on the bar, and the bar red beyond it. A mark,
// never an alarm (docs/10 §10.5). A value not sent reads "--"; one that stopped updating is grayed.
import QtQuick

Rectangle {
    id: tile
    // The bars: [{label, fraction (0 to 1; -1: not sent), text ("72 %"), side ("below", "above"
    // or ""), level (percent), stale}].
    property var bars: []
    property string shape: "vertical"
    property string name: ""
    property string palette: "day"
    property string layout: "standard"
    property string labelAlign: "center"

    readonly property bool far: layout === "far"
    readonly property bool across: shape === "horizontal"
    function c(day) { return Theme.at(day, palette, false) }
    // The space kept clear inside the tile's edges, inside its border.
    readonly property real margin: 8 + border.width
    readonly property int count: Math.max(1, bars.length)

    function beyond(b) {
        return b.fraction >= 0 && b.side !== ""
            && (b.side === "below" ? b.fraction * 100 < b.level : b.fraction * 100 > b.level)
    }
    function fillColor(b) { return b.stale ? c("#9aa3ab") : beyond(b) ? c("#d92d20") : c("#0b6fa4") }
    function textColor(b) { return b.stale ? c("#9aa3ab") : beyond(b) ? c("#d92d20") : c("#1b1f24") }

    color: c("#ffffff")
    border.color: c("#d5dbe0")

    // The tile's label, above the bars, as on the other tiles.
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
        font.pixelSize: tile.far ? Math.max(16, Math.min(40, tile.height * 0.12)) : Math.max(13, Math.min(20, tile.height * 0.08))
        font.bold: tile.far
        color: tile.far ? tile.c("#1b1f24") : tile.c("#5b6670")
    }

    Item {
        id: area
        x: tile.margin
        y: label.y + label.height + 6
        width: Math.max(1, tile.width - 2 * tile.margin)
        height: Math.max(1, tile.height - y - tile.margin)

        // Upright bars, side by side: the number on top, the name under.
        Row {
            visible: !tile.across
            anchors.fill: parent
            Repeater {
                model: tile.across ? [] : tile.bars
                Item {
                    id: col
                    required property var modelData
                    readonly property var b: modelData
                    width: area.width / tile.count
                    height: area.height
                    readonly property real textSize: Math.max(11, Math.min(tile.far ? 34 : 26, width * 0.24, area.height * 0.12))
                    Text {
                        id: valueText
                        width: parent.width
                        horizontalAlignment: Text.AlignHCenter
                        text: col.b.text
                        font.pixelSize: col.textSize
                        font.bold: true
                        color: tile.textColor(col.b)
                    }
                    Text {
                        id: nameText
                        anchors.bottom: parent.bottom
                        width: parent.width
                        horizontalAlignment: Text.AlignHCenter
                        // Cut in the middle: "Fresh water" and "Fresh water 2" both cut at the end
                        // read "Fresh wat..."; the number stays.
                        elide: Text.ElideMiddle
                        text: col.b.label
                        font.pixelSize: Math.max(10, col.textSize * 0.7)
                        font.bold: tile.far
                        color: tile.beyond(col.b) ? tile.c("#d92d20") : tile.far ? tile.c("#1b1f24") : tile.c("#5b6670")
                    }
                    Item {
                        id: track
                        anchors { top: valueText.bottom; bottom: nameText.top; topMargin: 4; bottomMargin: 4 }
                        width: Math.max(6, Math.min(32, col.width * 0.42))
                        x: (col.width - width) / 2
                        Rectangle { anchors.fill: parent; radius: Math.min(6, width / 2); color: tile.c("#d5dbe0") }
                        Rectangle {
                            anchors.bottom: parent.bottom
                            width: parent.width
                            height: Math.max(0, Math.min(1, col.b.fraction)) * parent.height
                            radius: Math.min(6, width / 2)
                            color: tile.fillColor(col.b)
                        }
                        // The limit: a line across, a little wider than the bar.
                        Rectangle {
                            visible: col.b.side !== ""
                            x: -4
                            width: parent.width + 8
                            height: 3
                            y: Math.max(0, Math.min(parent.height - 3, (1 - col.b.level / 100) * parent.height - 1.5))
                            color: tile.c("#1b1f24")
                        }
                    }
                }
            }
        }

        // Bars lying down, one under another: the name on the left, the number on the right.
        Column {
            visible: tile.across
            anchors.fill: parent
            Repeater {
                model: tile.across ? tile.bars : []
                Item {
                    id: line
                    required property var modelData
                    readonly property var b: modelData
                    width: area.width
                    height: area.height / tile.count
                    readonly property real textSize: Math.max(11, Math.min(tile.far ? 34 : 24, height * 0.5, area.width * 0.07))
                    Text {
                        id: rowName
                        width: area.width * 0.32
                        anchors.verticalCenter: parent.verticalCenter
                        elide: Text.ElideMiddle
                        text: line.b.label
                        font.pixelSize: Math.max(10, line.textSize * 0.75)
                        font.bold: tile.far
                        color: tile.beyond(line.b) ? tile.c("#d92d20") : tile.far ? tile.c("#1b1f24") : tile.c("#5b6670")
                    }
                    Text {
                        id: rowValue
                        anchors { right: parent.right; verticalCenter: parent.verticalCenter }
                        width: area.width * 0.2
                        horizontalAlignment: Text.AlignRight
                        text: line.b.text
                        font.pixelSize: line.textSize
                        font.bold: true
                        color: tile.textColor(line.b)
                    }
                    Item {
                        anchors { left: rowName.right; right: rowValue.left; leftMargin: 6; rightMargin: 8; verticalCenter: parent.verticalCenter }
                        height: Math.max(6, Math.min(24, line.height * 0.42))
                        Rectangle { anchors.fill: parent; radius: Math.min(6, height / 2); color: tile.c("#d5dbe0") }
                        Rectangle {
                            width: Math.max(0, Math.min(1, line.b.fraction)) * parent.width
                            height: parent.height
                            radius: Math.min(6, height / 2)
                            color: tile.fillColor(line.b)
                        }
                        Rectangle {
                            visible: line.b.side !== ""
                            y: -4
                            height: parent.height + 8
                            width: 3
                            x: Math.max(0, Math.min(parent.width - 3, line.b.level / 100 * parent.width - 1.5))
                            color: tile.c("#1b1f24")
                        }
                    }
                }
            }
        }
    }
}
