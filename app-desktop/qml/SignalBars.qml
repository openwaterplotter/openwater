// GPS signal strength: rising bars like a phone's, coloured by level,
// and the number of satellites in the fix. The level comes from the core
// (vessel::signal_level): "none" no fix; "weak" (1 red bar) means speed and course aren't
// trusted (FR-GPS-016); "fair" (2 yellow); "good" (3 green).
import QtQuick

Row {
    id: bars

    // "none", "weak", "fair" or "good".
    property string level: "none"
    // Satellites in the fix; undefined if the GPS doesn't say.
    property var satellites
    property int textSize: 15
    property color textColour: Theme.c("#1b1f24")

    readonly property int lit: level === "good" ? 3 : level === "fair" ? 2 : level === "weak" ? 1 : 0
    readonly property color litColour: level === "good" ? Theme.keep("#2f9e44") : level === "fair" ? Theme.keep("#e0a100") : Theme.keep("#d92d20")

    spacing: 8

    Row {
        anchors.verticalCenter: parent.verticalCenter
        spacing: 3
        Repeater {
            model: 3
            Rectangle {
                required property int index
                anchors.bottom: parent.bottom
                width: 6
                height: 7 + index * 5
                radius: 1.5
                color: index < bars.lit ? bars.litColour : Theme.c("#c3cbd2")
            }
        }
    }
    Text {
        anchors.verticalCenter: parent.verticalCenter
        font.pixelSize: bars.textSize
        color: bars.textColour
        text: {
            if (bars.level === "none") return "No GPS fix"
            const n = bars.satellites
            if (n === undefined || n === null) return bars.level === "weak" ? "Weak GPS signal" : "GPS fix"
            return n === 1 ? "1 satellite" : n + " satellites"
        }
    }
}
