// The Layers card: what else to draw on the chart (ships, tides and currents), each switched
// on or off, beside the Layers button. On a dashboard's chart tile the layers are that chart's
// own (Main.qml setLayer).
import QtQuick

Rectangle {
    id: layersCard
    // Main.qml: the chart shown (its layers), setLayer, and layersOpen.
    required property var app
    readonly property real fullHeight: layersColumn.implicitHeight + 24

    radius: 12
    color: Theme.c("#ffffff")
    border.color: Theme.c("#33000000")
    TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds }
    // A mouse wheel over a panel scrolls it (or nothing), never zooms the map below: zoomed far
    // out, wide areas of wind would start downloading. The same line is on every panel over the
    // map.
    MouseArea { anchors.fill: parent; acceptedButtons: Qt.NoButton; onWheel: wheel => wheel.accepted = true }
    Flickable {
        anchors { fill: parent; margins: 12 }
        contentHeight: layersColumn.implicitHeight
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        Column {
            id: layersColumn
            width: parent.width
            spacing: 6
            // Other ships (FR-DAT-010): on by default.
            Item {
                width: parent.width
                height: 48
                Text {
                    anchors { left: parent.left; right: shipSwitch.left; verticalCenter: parent.verticalCenter }
                    text: "Ships (AIS)"
                    font.pixelSize: 17
                    color: Theme.c("#1b1f24")
                }
                Rectangle {
                    id: shipSwitch
                    anchors { right: parent.right; verticalCenter: parent.verticalCenter }
                    width: 64; height: 36; radius: 18
                    color: layersCard.app.shownChart.shipsLayerOn ? Theme.keep("#ea580c") : Theme.keep("#c3cbd2")
                    Rectangle {
                        x: layersCard.app.shownChart.shipsLayerOn ? parent.width - width - 4 : 4
                        anchors.verticalCenter: parent.verticalCenter
                        width: 28; height: 28; radius: 14
                        color: Theme.keep("#ffffff")
                    }
                }
                TapHandler {
                    gesturePolicy: TapHandler.ReleaseWithinBounds
                    onTapped: layersCard.app.setLayer("ais", !layersCard.app.shownChart.shipsLayerOn)
                }
            }
            Text {
                width: parent.width
                wrapMode: Text.WordWrap
                font.pixelSize: 14
                color: Theme.c("#5b6670")
                text: "Ships and boats that send their position by AIS. The line ahead of a moving one shows where it will be in 6 minutes."
            }
            Item {
                width: parent.width
                height: 48
                Text {
                    anchors { left: parent.left; right: tideSwitch.left; verticalCenter: parent.verticalCenter }
                    text: "Tides"
                    font.pixelSize: 17
                    color: Theme.c("#1b1f24")
                }
                Rectangle {
                    id: tideSwitch
                    anchors { right: parent.right; verticalCenter: parent.verticalCenter }
                    width: 64; height: 36; radius: 18
                    color: layersCard.app.shownChart.tidesLayerOn ? Theme.keep("#ea580c") : Theme.keep("#c3cbd2")
                    Rectangle {
                        x: layersCard.app.shownChart.tidesLayerOn ? parent.width - width - 4 : 4
                        anchors.verticalCenter: parent.verticalCenter
                        width: 28; height: 28; radius: 14
                        color: Theme.keep("#ffffff")
                    }
                }
                TapHandler {
                    gesturePolicy: TapHandler.ReleaseWithinBounds
                    onTapped: layersCard.app.setLayer("tides", !layersCard.app.shownChart.tidesLayerOn)
                }
            }
            Text {
                width: parent.width
                wrapMode: Text.WordWrap
                font.pixelSize: 14
                color: Theme.c("#5b6670")
                text: "United States. Zoomed in, shows tide stations; depths on the chart include the predicted tide, in purple italics, and drying areas cover and uncover."
            }
            Item {
                width: parent.width
                height: 48
                Text {
                    anchors { left: parent.left; right: currentSwitch.left; verticalCenter: parent.verticalCenter }
                    text: "Currents"
                    font.pixelSize: 17
                    color: Theme.c("#1b1f24")
                }
                Rectangle {
                    id: currentSwitch
                    anchors { right: parent.right; verticalCenter: parent.verticalCenter }
                    width: 64; height: 36; radius: 18
                    color: layersCard.app.shownChart.currentsLayerOn ? Theme.keep("#ea580c") : Theme.keep("#c3cbd2")
                    Rectangle {
                        x: layersCard.app.shownChart.currentsLayerOn ? parent.width - width - 4 : 4
                        anchors.verticalCenter: parent.verticalCenter
                        width: 28; height: 28; radius: 14
                        color: Theme.keep("#ffffff")
                    }
                }
                TapHandler {
                    gesturePolicy: TapHandler.ReleaseWithinBounds
                    onTapped: layersCard.app.setLayer("currents", !layersCard.app.shownChart.currentsLayerOn)
                }
            }
            Text {
                width: parent.width
                wrapMode: Text.WordWrap
                font.pixelSize: 14
                color: Theme.c("#5b6670")
                text: "United States. Zoomed in, arrows show which way the water is running and how fast: the longer, the faster. A short arrow with a head at each end is slack, the pause between."
            }
            // (The wind isn't a layer here: it changes the whole chart, so it has a button of
            // its own, bottom left, as on Android.)
        }
    }
}
