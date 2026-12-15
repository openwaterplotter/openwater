// The Follow route tile (FR-NAV-013): just the route bar's Follow / Stop
// button, so it can sit wherever suits the dashboard. Grayed while there's no route.
import QtQuick

Rectangle {
    id: tile
    property bool hasRoute: false
    property bool following: false
    // Off while the dashboard is being edited.
    property bool active: true
    property color followColor: Theme.keep("#2563eb")
    property string palette: "day"
    signal followOrStop()
    function c(day) { return Theme.at(day, palette, false) }

    color: c("#ffffff")
    border.color: c("#d5dbe0")

    Rectangle {
        id: button
        anchors { fill: parent; margins: Math.max(4, Math.min(16, tile.height * 0.12)) + tile.border.width }
        radius: 8
        color: !tile.hasRoute ? tile.c("#e3e8ec")
             : tile.following ? Theme.keep(tap.pressed ? "#8f1c13" : "#b42318")
             : (tap.pressed ? Qt.darker(tile.followColor, 1.2) : tile.followColor)
        Text {
            anchors { fill: parent; margins: 6 }
            horizontalAlignment: Text.AlignHCenter
            verticalAlignment: Text.AlignVCenter
            fontSizeMode: Text.Fit
            minimumPixelSize: 12
            font.pixelSize: Math.max(14, Math.min(40, button.height * 0.42))
            font.bold: true
            text: !tile.hasRoute ? "No route" : tile.following ? "Stop" : "Follow route"
            color: tile.hasRoute ? Theme.keep("#ffffff") : tile.c("#8c96a0")
        }
        TapHandler {
            id: tap
            enabled: tile.active && tile.hasRoute
            gesturePolicy: TapHandler.ReleaseWithinBounds
            onTapped: tile.followOrStop()
        }
    }
}
