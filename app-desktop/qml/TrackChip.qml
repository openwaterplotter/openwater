// Recording a track (FR-NAV-005): the chip at the bottom of the chart while it goes: its length
// and time, and Stop, which asks first (Confirm), as Clear route does. Confirm stops and saves
// it; TrackSaved hears from the core what became of it.
import QtQuick

Rectangle {
    id: chip
    required property var core
    // Main.qml: the units (nmText, durationText) and `recording`.
    required property var app

    property bool stopAsked: false
    // Seconds since 1970, every 10 s while recording: the time shown needs no finer.
    property real now: Date.now() / 1000
    Connections {
        target: chip.app
        function onRecordingChanged() { chip.stopAsked = false }
    }
    Timer { running: chip.stopAsked; interval: 6000; onTriggered: chip.stopAsked = false }
    Timer {
        running: chip.app.recording
        interval: 10000
        repeat: true
        triggeredOnStart: true
        onTriggered: chip.now = Date.now() / 1000
    }

    width: recordingRow.implicitWidth + 32
    height: 56
    radius: 28
    color: Theme.c("#ffffff")
    border.color: Theme.c("#33000000")
    TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds }
    MouseArea { anchors.fill: parent; acceptedButtons: Qt.NoButton; onWheel: wheel => wheel.accepted = true }
    Row {
        id: recordingRow
        anchors.centerIn: parent
        spacing: 12
        Rectangle {
            anchors.verticalCenter: parent.verticalCenter
            width: 14; height: 14; radius: 7
            color: Theme.keep("#dc2626")
        }
        Text {
            anchors.verticalCenter: parent.verticalCenter
            font.pixelSize: 16
            color: Theme.c("#1b1f24")
            text: chip.stopAsked ? "Stop and save the track?"
                  : "Recording track · " + chip.app.nmText(chip.core.trackRecording.length_m || 0) + " · "
                    + chip.app.durationText(Math.max(0, chip.now - (chip.core.trackRecording.start_unix || chip.now)))
        }
        Rectangle {
            anchors.verticalCenter: parent.verticalCenter
            width: trackStopText.implicitWidth + 32
            height: 40
            radius: 8
            color: "transparent"
            border.width: 1.5
            border.color: Theme.c("#b42318")
            Text { id: trackStopText; anchors.centerIn: parent; text: chip.stopAsked ? "Confirm" : "Stop"; font.pixelSize: 16; color: Theme.c("#b42318") }
            TapHandler {
                gesturePolicy: TapHandler.ReleaseWithinBounds
                onTapped: {
                    if (!chip.stopAsked) { chip.stopAsked = true; return }
                    chip.core.trackStop(-new Date().getTimezoneOffset())
                }
            }
        }
    }
}
