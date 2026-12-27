// No position: why, in plain words (hard rule 6), and a GPS's signal while it's still looking.
// Main.qml puts it in the speed's place at the top middle.
import QtQuick

Rectangle {
    id: status
    required property var core
    // The widest its words may be, to stay clear of the buttons in the corners.
    property real most: 360

    width: Math.min(statusColumn.implicitWidth, 360, most) + 24
    height: statusColumn.implicitHeight + 16
    radius: 12
    color: Theme.c("#ffffff")
    border.color: Theme.c("#33000000")

    Column {
        id: statusColumn
        anchors.centerIn: parent
        spacing: 4

        Text {
            width: Math.min(implicitWidth, 360, status.most)
            wrapMode: Text.WordWrap
            font.pixelSize: 16
            font.bold: true
            color: Theme.c("#b42318")
            // What's wrong, in plain words (the core's, as Android's).
            text: status.core.noPosition
        }
        // GPS signal strength and satellites: a GPS still looking.
        SignalBars {
            visible: status.core.positionSignal.level !== undefined
            level: status.core.positionSignal.level || "none"
            satellites: status.core.positionSignal.satellites
        }
    }
}
