// The track just saved (FR-NAV-005): saved at Stop with the name the core gave it, then that
// name shown to keep (Skip rename) or change (Rename). The core says what became of each Stop
// (`trackStopped`): the track saved, or `notice` says why not (too short to keep, or the file
// couldn't be written).
import QtQuick

Rectangle {
    id: saved
    required property var core
    // Main.qml: the units (nmText, durationText).
    required property var app
    // Shown only on the chart.
    property bool allowed: true
    signal notice(string text)

    property string namedId: ""
    readonly property var named: core.tracks.find(t => t.id === namedId) || null
    function rename() {
        const name = trackNameInput.text.trim()
        if (name === "" || !named || name === named.name) return
        core.trackRename(namedId, name)
        namedId = ""
    }

    Connections {
        target: saved.core
        function onTrackStoppedChanged() {
            const stop = saved.core.trackStopped
            // The core's words if the file couldn't be written (the recording is then kept).
            if (!stop.id) {
                saved.notice(stop.error || "The track was too short to keep")
                return
            }
            const t = saved.core.tracks.find(t => t.id === stop.id)
            saved.namedId = stop.id
            trackNameInput.text = t ? t.name : ""
            trackNameInput.forceActiveFocus()
            trackNameInput.selectAll()
        }
    }

    visible: !!named && allowed
    color: Theme.keep("#66000000")
    TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: saved.namedId = "" }
    Rectangle {
        anchors.centerIn: parent
        width: Math.min(460, parent.width - 32)
        height: trackNameColumn.implicitHeight + 40
        radius: 16
        color: Theme.c("#ffffff")
        TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds }
        MouseArea { anchors.fill: parent; acceptedButtons: Qt.NoButton; onWheel: wheel => wheel.accepted = true }
        Column {
            id: trackNameColumn
            anchors { left: parent.left; right: parent.right; top: parent.top; margins: 20 }
            spacing: 12
            Text { text: "Track saved"; font.pixelSize: 22; font.bold: true; color: Theme.c("#1b1f24") }
            Text {
                width: parent.width
                wrapMode: Text.WordWrap
                text: saved.named
                      ? saved.app.nmText(saved.named.length_m)
                        + (saved.named.start_unix && saved.named.end_unix
                           ? " · " + saved.app.durationText(saved.named.end_unix - saved.named.start_unix) : "")
                        + ". It's in Storage, under this name:"
                      : ""
                font.pixelSize: 15
                color: Theme.c("#5b6670")
            }
            Rectangle {
                width: parent.width
                height: 48
                radius: 8
                color: Theme.c("#ffffff")
                border.color: Theme.c("#8c96a0")
                TextInput {
                    id: trackNameInput
                    anchors { fill: parent; leftMargin: 12; rightMargin: 12 }
                    verticalAlignment: TextInput.AlignVCenter
                    font.pixelSize: 17
                    color: Theme.c("#1b1f24")
                    clip: true
                    selectByMouse: true
                    maximumLength: 200
                    // The on-screen keyboard's Enter key (OnScreenKeyboard.qml).
                    property string doneText: "Rename"
                    onAccepted: saved.rename()
                }
            }
            Row {
                spacing: 10
                // Only for a different name; Skip rename keeps the one it has.
                Rectangle {
                    readonly property bool active: !!saved.named && trackNameInput.text.trim() !== ""
                                                   && trackNameInput.text.trim() !== saved.named.name
                    width: trackRenameText.implicitWidth + 48
                    height: 48
                    radius: 8
                    color: Theme.c("#1e2a33")
                    opacity: active ? 1 : 0.4
                    Text { id: trackRenameText; anchors.centerIn: parent; text: "Rename"; font.pixelSize: 17; color: Theme.c("white") }
                    TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: saved.rename() }
                }
                DialogButton {
                    text: "Skip rename"
                    onClicked: saved.namedId = ""
                }
            }
        }
    }
}
