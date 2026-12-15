// The add-route-point sign, on the route and in the tap panel. Was an inline component of
// Main.qml.
import QtQuick

// The add-waypoint sign: a ring with a cross, on white (the "+" marks on the route, and the
// button that starts or extends it).
Item {
    property real size: 22
    property color ink: Theme.keep("#1d4ed8")  // the route's blue
    property color fill: Theme.keep("#ffffff")
    width: size; height: size
    Rectangle {
        anchors.fill: parent
        radius: width / 2
        color: parent.fill
        border.color: parent.ink
        border.width: Math.max(1.5, parent.size / 11)
    }
    Rectangle { anchors.centerIn: parent; width: parent.size * 0.55; height: Math.max(1.5, parent.size / 11); color: parent.ink }
    Rectangle { anchors.centerIn: parent; height: parent.size * 0.55; width: Math.max(1.5, parent.size / 11); color: parent.ink }
}
