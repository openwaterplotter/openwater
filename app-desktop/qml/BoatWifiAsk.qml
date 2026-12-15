// Is this the boat's Wi-Fi? (ADR-0008 §3): asked once, after the first-run notice, when the
// plotter is on Wi-Fi. Boat data from the network is only received on the boat's Wi-Fi. A new
// install asks in its first run's Connect to your boat; this is for an install from before
// those steps (0.5.0).
import QtQuick

Rectangle {
    id: boatWifiAsk
    required property var core
    // Not over the benchmark or a scripted test run.
    property bool hidden: false
    readonly property var net: core.network || {}
    readonly property string here: net.wifi && net.wifi.length > 0 ? net.wifi[0] : ""
    visible: core.settingsReady && core.settings["app.notice_accepted"] === true
             && core.settings["connections.boat_wifi_asked"] !== true
             && !(core.settings["app.setup_step"] > 0)
             && here !== "" && !net.boat_wifi && !hidden
    color: Theme.keep("#cc0b1220")
    MouseArea { anchors.fill: parent; acceptedButtons: Qt.AllButtons; onWheel: (w) => w.accepted = true }
    Rectangle {
        anchors.centerIn: parent
        width: Math.min(560, parent.width - 32)
        height: boatWifiColumn.implicitHeight + 48
        radius: 16
        color: Theme.c("#ffffff")
        Column {
            id: boatWifiColumn
            anchors { left: parent.left; right: parent.right; top: parent.top; margins: 24 }
            spacing: 14
            Text {
                width: parent.width
                wrapMode: Text.WordWrap
                text: "Are you on your boat network now?"
                font.pixelSize: 24
                font.bold: true
                color: Theme.c("#1b1f24")
            }
            Text {
                width: parent.width
                wrapMode: Text.WordWrap
                lineHeight: 1.25
                font.pixelSize: 17
                color: Theme.c("#1b1f24")
                text: "This plotter is on “" + boatWifiAsk.here + "”.\n\n"
                      + "Boat data from the network, such as from your boat's instruments, is only received on your boat network, "
                      + "so other networks, like a marina's, can't send this plotter data. You can change this later in Settings → Connections."
            }
            Row {
                anchors.right: parent.right
                spacing: 12
                Rectangle {
                    width: boatWifiNo.implicitWidth + 40
                    height: 52
                    radius: 10
                    color: Theme.c("#ffffff")
                    border.color: Theme.keep("#1d4ed8")
                    border.width: 2
                    Text {
                        id: boatWifiNo
                        anchors.centerIn: parent
                        text: "No"
                        font.pixelSize: 18
                        font.bold: true
                        color: Theme.keep("#1d4ed8")
                    }
                    TapHandler {
                        gesturePolicy: TapHandler.ReleaseWithinBounds
                        onTapped: boatWifiAsk.core.setSetting("connections.boat_wifi_asked", true)
                    }
                }
                Rectangle {
                    width: boatWifiYes.implicitWidth + 40
                    height: 52
                    radius: 10
                    color: Theme.keep("#1d4ed8")
                    Text {
                        id: boatWifiYes
                        anchors.centerIn: parent
                        text: "Yes, this is my boat network"
                        font.pixelSize: 18
                        font.bold: true
                        color: Theme.keep("#ffffff")
                    }
                    TapHandler {
                        gesturePolicy: TapHandler.ReleaseWithinBounds
                        onTapped: boatWifiAsk.core.boatWifiTrust()
                    }
                }
            }
        }
    }
}
