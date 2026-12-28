// Who gave a value (FR-DAT-015, the core's `origin`), as a small drawing: a dial for the
// instruments, a server for one worked out by Signal K, a calculator for one worked out here, a
// screen for this device's own. Beside the words in a tile's setup, and alone in a tile's corner.
import QtQuick

Item {
    id: icon
    property string origin: "instruments"
    property color color: Theme.c("#5b6670")
    implicitWidth: 16
    implicitHeight: 16
    // Drawn on a grid of 16.
    readonly property real u: Math.min(width, height) / 16
    readonly property real line: Math.max(1, 1.6 * u)

    // The instruments' dial.
    Rectangle {
        visible: icon.origin === "instruments"
        anchors.fill: parent
        radius: width / 2
        color: "transparent"
        border { color: icon.color; width: icon.line }
        Rectangle {
            x: parent.width / 2 - icon.line / 2
            y: parent.height / 2 - height + icon.line / 2
            width: icon.line
            height: 5 * icon.u
            radius: width / 2
            color: icon.color
            transformOrigin: Item.Bottom
            rotation: 45
        }
    }
    // The server: two units, one on the other.
    Repeater {
        model: icon.origin === "signalk" ? 2 : 0
        Rectangle {
            required property int index
            x: 0.5 * icon.u
            y: (1.5 + 7 * index) * icon.u
            width: 15 * icon.u
            height: 6 * icon.u
            radius: 1.5 * icon.u
            color: "transparent"
            border { color: icon.color; width: icon.line }
            Rectangle {
                x: 3 * icon.u
                anchors.verticalCenter: parent.verticalCenter
                width: 2 * icon.u
                height: width
                radius: width / 2
                color: icon.color
            }
        }
    }
    // The calculator: its display, and six keys.
    Rectangle {
        visible: icon.origin === "openwater"
        x: 2 * icon.u
        width: 12 * icon.u
        height: 16 * icon.u
        radius: 2 * icon.u
        color: "transparent"
        border { color: icon.color; width: icon.line }
        Rectangle { x: 3 * icon.u; y: 3.2 * icon.u; width: 6 * icon.u; height: 2 * icon.u; color: icon.color }
        Repeater {
            model: 6
            Rectangle {
                required property int index
                x: (3 + 2.2 * (index % 3)) * icon.u
                y: (7.6 + 3 * Math.floor(index / 3)) * icon.u
                width: 1.6 * icon.u
                height: 1.8 * icon.u
                color: icon.color
            }
        }
    }
    // This device's screen, on its foot.
    Rectangle {
        visible: icon.origin === "device"
        y: 1.5 * icon.u
        width: 16 * icon.u
        height: 10 * icon.u
        radius: 1.5 * icon.u
        color: "transparent"
        border { color: icon.color; width: icon.line }
        Rectangle { x: 5 * icon.u; y: 11.2 * icon.u; width: 6 * icon.u; height: icon.line; color: icon.color }
    }
}
