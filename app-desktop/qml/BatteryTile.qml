// A battery tile (docs/10 §10.12; the Motoring mockup "Battery ring"): one bank,
// its voltage large, its charge as a ring (when the boat sends it) and in figures, and its current:
// charging or how long the charge lasts. As a ring, or as rows of figures. The charge turns red
// below the limit remembered for it (the same as its Percentage tile's). Old values are grayed.
import QtQuick

Rectangle {
    id: tile
    property string voltText: "--"
    // Charge 0 to 1 (-1: not sent), and whether it's beyond its limit.
    property real charge: -1
    property bool low: false
    property string chargeText: ""
    // "−6.5 A · about 11 h left", "+18.0 A · charging".
    property string currentText: ""
    property string tempText: ""
    property bool stale: false
    property string shape: "ring"
    property string name: ""
    property string palette: "day"
    property string layout: "standard"
    property string labelAlign: "center"
    // The dashboard's size for tiles' names (0: from the tile's height).
    property real labelSize: 0

    readonly property bool far: layout === "far"
    readonly property bool ring: shape === "ring"
    function c(day) { return Theme.at(day, palette, false) }
    readonly property real margin: 8 + border.width
    readonly property color levelColor: stale ? c("#9aa3ab") : low ? c("#d92d20") : c("#16a34a")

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
        font.pixelSize: tile.labelSize > 0 ? tile.labelSize
                        : tile.far ? Math.max(16, Math.min(40, tile.height * 0.12)) : Math.max(13, Math.min(20, tile.height * 0.09))
        font.bold: true
        color: tile.c("#1b1f24")
    }

    Item {
        id: area
        x: tile.margin
        y: label.y + label.height + 2
        width: Math.max(1, tile.width - 2 * tile.margin)
        height: Math.max(1, tile.height - y - tile.margin)
        readonly property real small: Math.max(11, Math.min(tile.far ? 24 : 17, height * 0.09, width * 0.07))

        // The ring: the charge around, the voltage and charge inside, the current under.
        Item {
            visible: tile.ring
            anchors.fill: parent
            readonly property real d: Math.max(10, Math.min(width, height - bottomLine.height - 4))
            Canvas {
                id: ringArt
                width: parent.d
                height: parent.d
                anchors.horizontalCenter: parent.horizontalCenter
                // In the middle of the room above the current's line (not at
                // the top of a tall tile), as a number tile's number is.
                y: Math.max(0, (parent.height - bottomLine.height - 4 - height) / 2)
                readonly property string key: JSON.stringify([tile.charge, String(tile.levelColor), tile.palette, width])
                onKeyChanged: requestPaint()
                onPaint: {
                    const ctx = getContext("2d")
                    ctx.reset()
                    // A bank that doesn't send its charge: no ring, the voltage alone.
                    if (tile.charge < 0) return
                    const r = width / 2 - Math.max(4, width * 0.04)
                    const w = Math.max(5, width * 0.07)
                    ctx.lineWidth = w
                    ctx.lineCap = "round"
                    ctx.beginPath()
                    ctx.arc(width / 2, height / 2, r, 0, 2 * Math.PI)
                    ctx.strokeStyle = String(tile.c("#d5dbe0"))
                    ctx.stroke()
                    if (tile.charge >= 0) {
                        ctx.beginPath()
                        ctx.arc(width / 2, height / 2, r, -Math.PI / 2, -Math.PI / 2 + 2 * Math.PI * Math.min(0.999, tile.charge))
                        ctx.strokeStyle = String(tile.levelColor)
                        ctx.stroke()
                    }
                }
            }
            Column {
                anchors.centerIn: ringArt
                width: ringArt.width * 0.7
                Text {
                    width: parent.width
                    height: ringArt.height * 0.3
                    horizontalAlignment: Text.AlignHCenter
                    verticalAlignment: Text.AlignVCenter
                    fontSizeMode: Text.Fit
                    minimumPixelSize: 10
                    font.pixelSize: 80
                    font.bold: true
                    text: tile.voltText
                    color: tile.stale ? tile.c("#9aa3ab") : tile.c("#1b1f24")
                }
                Text {
                    visible: tile.chargeText !== ""
                    width: parent.width
                    height: ringArt.height * 0.16
                    horizontalAlignment: Text.AlignHCenter
                    verticalAlignment: Text.AlignVCenter
                    fontSizeMode: Text.Fit
                    minimumPixelSize: 9
                    font.pixelSize: 60
                    font.bold: true
                    text: tile.chargeText
                    color: tile.low ? tile.c("#d92d20") : tile.c("#1b1f24")
                }
            }
            Text {
                id: bottomLine
                anchors.bottom: parent.bottom
                width: parent.width
                horizontalAlignment: Text.AlignHCenter
                elide: Text.ElideRight
                text: tile.currentText
                font.pixelSize: area.small
                color: tile.c("#5b6670")
            }
        }

        // Rows: voltage large, then charge, current, temperature.
        Column {
            visible: !tile.ring
            anchors.fill: parent
            spacing: 2
            Text {
                width: parent.width
                height: parent.height * 0.42
                horizontalAlignment: Text.AlignHCenter
                verticalAlignment: Text.AlignVCenter
                fontSizeMode: Text.Fit
                minimumPixelSize: 10
                font.pixelSize: 80
                font.bold: true
                text: tile.voltText
                color: tile.stale ? tile.c("#9aa3ab") : tile.c("#1b1f24")
            }
            // The charge as a bar, when sent.
            Item {
                visible: tile.charge >= 0
                width: parent.width
                height: area.small * 1.6
                Rectangle {
                    anchors { left: parent.left; right: chargeFigure.left; rightMargin: 8; verticalCenter: parent.verticalCenter }
                    height: Math.max(6, area.small * 0.7)
                    radius: height / 2
                    color: tile.c("#d5dbe0")
                    Rectangle {
                        width: Math.max(parent.height, Math.min(1, tile.charge) * parent.width)
                        height: parent.height
                        radius: height / 2
                        color: tile.levelColor
                    }
                }
                Text {
                    id: chargeFigure
                    anchors { right: parent.right; verticalCenter: parent.verticalCenter }
                    text: tile.chargeText
                    font.pixelSize: area.small * 1.1
                    font.bold: true
                    color: tile.low ? tile.c("#d92d20") : tile.c("#1b1f24")
                }
            }
            Text {
                width: parent.width
                horizontalAlignment: Text.AlignHCenter
                elide: Text.ElideRight
                text: tile.currentText
                font.pixelSize: area.small
                color: tile.c("#1b1f24")
            }
            Text {
                visible: tile.tempText !== ""
                width: parent.width
                horizontalAlignment: Text.AlignHCenter
                text: tile.tempText
                font.pixelSize: area.small * 0.9
                color: tile.c("#5b6670")
            }
        }
    }
}
