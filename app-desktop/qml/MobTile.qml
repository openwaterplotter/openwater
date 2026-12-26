// The crew overboard tile (FR-NAV-010): the whole tile is the button, as the chart's round one.
// Pressed: marked, and the Chart page with the way back. While one is active it's dark, as a
// selected map button, with the time since; dark at night too, where a whole tile turned light
// would dazzle.
import QtQuick

Rectangle {
    id: tile
    // The time since, "0:42"; "" while none is active.
    property string elapsed: ""
    // Off while the dashboard is being edited.
    property bool active: true
    property string palette: "day"
    signal pressed()
    function c(day) { return Theme.at(day, palette, false) }
    readonly property bool on: elapsed !== ""

    color: on ? Theme.at("#1e2a33", palette, true) : tap.pressed ? c("#e3e8ec") : c("#ffffff")
    border.color: c("#d5dbe0")

    Accessible.role: Accessible.Button
    Accessible.name: "Crew overboard"
    Accessible.onPressAction: if (active) tile.pressed()

    Column {
        anchors.centerIn: parent
        spacing: Math.max(2, tile.height * 0.04)
        LifeRing {
            anchors.horizontalCenter: parent.horizontalCenter
            size: 2 * Math.round(Math.max(28, Math.min(120, tile.height * 0.5, tile.width * 0.6)) / 2)
        }
        Text {
            anchors.horizontalCenter: parent.horizontalCenter
            width: tile.width - 12
            horizontalAlignment: Text.AlignHCenter
            fontSizeMode: Text.HorizontalFit
            minimumPixelSize: 12
            font.pixelSize: Math.max(14, Math.min(40, tile.height * 0.2))
            font.bold: true
            text: tile.on ? tile.elapsed : "MOB"
            color: tile.on ? Theme.at("#ffffff", tile.palette, true) : tile.c("#1b1f24")
        }
    }
    TapHandler {
        id: tap
        enabled: tile.active
        gesturePolicy: TapHandler.ReleaseWithinBounds
        onTapped: tile.pressed()
    }
}
