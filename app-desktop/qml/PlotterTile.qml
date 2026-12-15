// The plotter tile ("Rings"): this computer's own state, from the core's
// samples (chartcore::system): a ring each for CPU, memory and storage, and under them the CPU's
// temperature and, on a Raspberry Pi, its power ("Power OK", or what's wrong). A ring turns amber
// from 75 % and red from 90 %; the temperature amber from 70 °C and red from 80 °C (a Pi slows
// itself down from 80 °C).
import QtQuick

Rectangle {
    id: tile
    // 0 to 1, or -1 when not sent.
    property real cpu: -1
    property real memory: -1
    property real storage: -1
    // The temperature in the user's unit ("61 °C"), and how hot: 0 fine, 1 warm, 2 hot.
    property string tempText: ""
    property int heat: 0
    // "OK", or the Pi's warnings; "" where there's no such thing.
    property string power: ""
    property bool stale: false
    property string name: ""
    property string palette: "day"
    property string layout: "standard"
    property string labelAlign: "center"

    readonly property bool far: layout === "far"
    function c(day) { return Theme.at(day, palette, false) }
    readonly property real margin: 8 + border.width
    function levelColor(v) {
        return stale ? c("#9aa3ab") : v >= 0.9 ? c("#d92d20") : v >= 0.75 ? c("#e0a100") : c("#16a34a")
    }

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

    Item {
        id: area
        x: tile.margin
        y: label.y + label.height + 4
        width: Math.max(1, tile.width - 2 * tile.margin)
        height: Math.max(1, tile.height - y - tile.margin)
        readonly property real small: Math.max(11, Math.min(tile.far ? 24 : 17, height * 0.1, width * 0.06))
        // Three rings across, as big as fit above their names and the bottom line.
        readonly property real ringGap: width * 0.05
        readonly property real d: Math.max(10, Math.min((width - 2 * ringGap) / 3,
                                                        height - small * 1.4 - (bottom.text !== "" ? bottom.height + 8 : 4)))

        // The rings and the line under them, in the middle of what's left.
        readonly property real contentHeight: rings.height + (bottom.text !== "" ? 6 + bottom.height : 0)
        Row {
            id: rings
            anchors.horizontalCenter: parent.horizontalCenter
            y: Math.max(0, (area.height - area.contentHeight) / 2)
            spacing: area.ringGap
            Repeater {
                model: [{ "name": "CPU", "v": tile.cpu }, { "name": "Memory", "v": tile.memory },
                        { "name": "Storage", "v": tile.storage }]
                Column {
                    id: one
                    required property var modelData
                    spacing: 2
                    Item {
                        width: area.d
                        height: area.d
                        Canvas {
                            id: ring
                            anchors.fill: parent
                            readonly property string key: JSON.stringify([one.modelData.v, String(tile.levelColor(one.modelData.v)), tile.palette, width])
                            onKeyChanged: requestPaint()
                            onPaint: {
                                const ctx = getContext("2d")
                                ctx.reset()
                                const w = Math.max(4, width * 0.09)
                                const r = width / 2 - w / 2 - 1
                                ctx.lineWidth = w
                                ctx.lineCap = "round"
                                ctx.beginPath()
                                ctx.arc(width / 2, height / 2, r, 0, 2 * Math.PI)
                                ctx.strokeStyle = String(tile.c("#d5dbe0"))
                                ctx.stroke()
                                const v = one.modelData.v
                                if (v > 0) {
                                    ctx.beginPath()
                                    ctx.arc(width / 2, height / 2, r, -Math.PI / 2, -Math.PI / 2 + 2 * Math.PI * Math.min(0.999, v))
                                    ctx.strokeStyle = String(tile.levelColor(v))
                                    ctx.stroke()
                                }
                            }
                        }
                        Text {
                            anchors.centerIn: parent
                            width: parent.width * 0.62
                            height: parent.height * 0.4
                            horizontalAlignment: Text.AlignHCenter
                            verticalAlignment: Text.AlignVCenter
                            fontSizeMode: Text.Fit
                            minimumPixelSize: 9
                            font.pixelSize: 60
                            font.bold: true
                            text: one.modelData.v >= 0 ? Math.round(one.modelData.v * 100) + "%" : "--"
                            color: tile.stale ? tile.c("#9aa3ab") : one.modelData.v >= 0.9 ? tile.c("#d92d20") : tile.c("#1b1f24")
                        }
                    }
                    Text {
                        width: area.d
                        horizontalAlignment: Text.AlignHCenter
                        elide: Text.ElideRight
                        text: one.modelData.name
                        font.pixelSize: area.small
                        color: tile.c("#5b6670")
                    }
                }
            }
        }
        // The temperature and the power, in a line under the rings.
        Text {
            id: bottom
            anchors { top: rings.bottom; topMargin: 6; horizontalCenter: parent.horizontalCenter }
            width: parent.width
            horizontalAlignment: Text.AlignHCenter
            elide: Text.ElideRight
            textFormat: Text.StyledText
            readonly property string temp: tile.tempText === "" ? ""
                : "<font color='" + (tile.heat === 2 ? tile.c("#d92d20") : tile.heat === 1 ? tile.c("#b45309") : tile.c("#1b1f24"))
                  + "'><b>" + tile.tempText + "</b></font>"
            readonly property string pow: tile.power === "" ? ""
                : tile.power === "OK" ? "Power OK"
                : "<font color='" + tile.c("#d92d20") + "'><b>" + tile.power + "</b></font>"
            text: [temp, pow].filter(s => s !== "").join("  ·  ")
            font.pixelSize: area.small * 1.1
            color: tile.c("#5b6670")
        }
    }
}
