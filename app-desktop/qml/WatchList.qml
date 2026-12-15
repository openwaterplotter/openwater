// The watched ships (FR-DAT-010): a slim row each, top left above the tap card (or alone in its
// place): what it is, and how close it will pass and when, else how far it is. A tap opens the
// row in place, with the ship's whole section, closes any other, and lights its brackets on the
// chart (bringing it into view); a tap on the open row closes it.
import QtQuick

Column {
    id: watchList
    // Main.qml: the watched ships (watchedViews, openWatch), units, and bringing a ship into view.
    required property var app

    spacing: 6
    // How a watched ship stands, in a few words.
    function figure(s) {
        if (s.lost) return "not heard for " + watchList.app.durationText(s.age_s)
        if (s.cpa_m !== undefined && s.cpa_m !== null)
            return watchList.app.nmText(s.cpa_m) + " in " + watchList.app.durationText(s.tcpa_s)
        return s.distance_m !== undefined && s.distance_m !== null ? watchList.app.nmText(s.distance_m) + " away" : ""
    }
    Repeater {
        // By MMSI: a row rebuilt at each report could lose a tap in progress.
        model: watchList.app.watchedShips
        Rectangle {
            id: watchRowBox
            required property var modelData
            readonly property var ship: watchList.app.watchedViews.find(s => s.mmsi === modelData) || null
            // Never null, for the bindings below while it's being found.
            readonly property var s: ship || ({})
            readonly property bool open: watchList.app.openWatch === modelData
            visible: !!ship
            width: watchList.width
            height: watchHead.height + (open ? openSection.height + 6 : 0)
            radius: 10
            color: s.lost ? Theme.c("#eef1f3") : s.alarm ? Theme.c("#fdecea") : Theme.c("#eaf4ec")
            border.color: open ? Theme.c("#1e2a33") : Theme.c("#33000000")
            border.width: open ? 2 : 1
            clip: true
            Item {
                id: watchHead
                width: parent.width
                height: 44
                Text {
                    id: watchMark
                    anchors { left: parent.left; leftMargin: 12; verticalCenter: parent.verticalCenter }
                    text: "▲"
                    font.pixelSize: 15
                    color: watchRowBox.s.lost ? watchList.app.shipLostInk : watchRowBox.s.alarm ? watchList.app.shipAlarmInk : watchList.app.shipInk
                }
                Text {
                    anchors { left: watchMark.right; leftMargin: 8; right: watchFigure.left; rightMargin: 8
                              verticalCenter: parent.verticalCenter }
                    textFormat: Text.PlainText
                    text: watchRowBox.s.name || watchRowBox.s.kind || "Unknown ship"
                    elide: Text.ElideRight
                    font.pixelSize: 15
                    font.bold: true
                    color: Theme.c("#1b1f24")
                }
                Text {
                    id: watchFigure
                    anchors { right: watchOpen.left; rightMargin: 8; verticalCenter: parent.verticalCenter }
                    text: watchList.figure(watchRowBox.s)
                    font.pixelSize: 15
                    color: watchRowBox.s.alarm ? Theme.keep("#b42318") : Theme.c("#3d4650")
                }
                // Open or closed.
                Text {
                    id: watchOpen
                    anchors { right: parent.right; rightMargin: 12; verticalCenter: parent.verticalCenter }
                    text: watchRowBox.open ? "▲" : "▼"
                    font.pixelSize: 12
                    color: Theme.c("#5b6670")
                }
                TapHandler {
                    gesturePolicy: TapHandler.ReleaseWithinBounds
                    onTapped: {
                        if (watchRowBox.open) {
                            watchList.app.openWatch = 0
                            return
                        }
                        watchList.app.openWatch = watchRowBox.modelData
                        watchList.app.shownChart.bringIntoView(watchRowBox.s.position.lat, watchRowBox.s.position.lon)
                    }
                }
            }
            ShipSection {
                id: openSection
                app: watchList.app
                visible: watchRowBox.open
                anchors { top: watchHead.bottom; left: parent.left; right: parent.right; margins: 6; topMargin: 0 }
                ship: watchRowBox.s
                titled: false
            }
        }
    }
}
