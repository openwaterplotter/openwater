// Dropping a marker (FR-NAV-014): what it marks (a grid of icons) and its name, which is what it
// marks until something else is typed; Drop marker puts it there, Cancel (or a tap beside the
// panel) drops nothing. The spot (Main.qml markerSpot) is where the chart was tapped, or where
// the boat was when its card's Drop marker was pressed.
import QtQuick

Rectangle {
    id: markerDrop
    // Main.qml: the spot (markerSpot), the kinds of marker and their icons, tapAt.
    required property var app
    property string icon: "marker"
    // The name was typed: choosing another icon no longer changes it.
    property bool nameTyped: false
    function open(spot) {
        icon = "marker"
        nameTyped = false
        markerNameInput.text = app.markerLabel(icon)
        app.markerSpot = spot
    }
    function drop() {
        const spot = app.markerSpot
        app.core.markerAdd(spot[0], spot[1], icon, markerNameInput.text.trim())
        markerNameInput.focus = false
        app.markerSpot = null
        app.tapAt = null
    }

    color: Theme.keep("#66000000")
    TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: markerDrop.app.markerSpot = null }
    Rectangle {
        anchors.centerIn: parent
        width: Math.min(440, parent.width - 32)
        height: Math.min(parent.height - 16, pickColumn.implicitHeight + 40)
        radius: 16
        color: Theme.c("#ffffff")
        // Taps between the icons stay here.
        TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds }
        MouseArea { anchors.fill: parent; acceptedButtons: Qt.NoButton; onWheel: wheel => wheel.accepted = true }
        // Scrolls on a short screen with the keyboard up.
        Flickable {
            anchors { fill: parent; margins: 20 }
            contentHeight: pickColumn.implicitHeight
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            Column {
                id: pickColumn
                width: parent.width
                spacing: 14
                Text {
                    text: "What are you marking?"
                    font.pixelSize: 19
                    font.bold: true
                    color: Theme.c("#1b1f24")
                }
                Grid {
                    id: pickGrid
                    columns: 4
                    spacing: 8
                    Repeater {
                        model: markerDrop.app.markerKinds
                        Rectangle {
                            id: kindCell
                            required property var modelData
                            readonly property bool chosen: markerDrop.icon === modelData.id
                            width: (pickColumn.width - pickGrid.spacing * 3) / 4
                            height: 88
                            radius: 10
                            color: chosen ? Theme.c("#dbe7ff") : pickTap.pressed ? Theme.c("#dde4ea") : Theme.c("#eef1f3")
                            border.width: chosen ? 2 : 0
                            border.color: Theme.keep("#1d4ed8")
                            Column {
                                anchors.centerIn: parent
                                spacing: 6
                                Image {
                                    anchors.horizontalCenter: parent.horizontalCenter
                                    width: 40; height: 40
                                    source: markerDrop.app.fileUrl(markerDrop.app.markerIcons[modelData.id])
                                }
                                Text {
                                    anchors.horizontalCenter: parent.horizontalCenter
                                    text: modelData.label
                                    font.pixelSize: 13
                                    font.bold: kindCell.chosen
                                    color: Theme.c("#1b1f24")
                                }
                            }
                            TapHandler {
                                id: pickTap
                                gesturePolicy: TapHandler.ReleaseWithinBounds
                                onTapped: {
                                    markerDrop.icon = modelData.id
                                    if (!markerDrop.nameTyped) markerNameInput.text = modelData.label
                                }
                            }
                        }
                    }
                }
                Text {
                    text: "Name"
                    font.pixelSize: 15
                    color: Theme.c("#5b6670")
                }
                Rectangle {
                    width: parent.width
                    height: 48
                    radius: 8
                    color: Theme.c("#ffffff")
                    border.color: markerNameInput.activeFocus ? Theme.c("#1e2a33") : Theme.c("#8c96a0")
                    TextInput {
                        id: markerNameInput
                        anchors { fill: parent; leftMargin: 12; rightMargin: 44 }
                        verticalAlignment: TextInput.AlignVCenter
                        font.pixelSize: 17
                        color: Theme.c("#1b1f24")
                        clip: true
                        selectByMouse: true
                        maximumLength: 200
                        // Typed by hand: picking another icon no longer changes it.
                        onTextEdited: markerDrop.nameTyped = true
                        property string doneText: "Drop marker"
                        onAccepted: markerDrop.drop()
                    }
                }
                Row {
                    spacing: 10
                    Rectangle {
                        width: dropMarkerText.implicitWidth + 48
                        height: 48
                        radius: 8
                        color: Theme.c("#1e2a33")
                        Text { id: dropMarkerText; anchors.centerIn: parent; text: "Drop marker"; font.pixelSize: 17; color: Theme.c("white") }
                        TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: markerDrop.drop() }
                    }
                    DialogButton {
                        text: "Cancel"
                        onClicked: { markerNameInput.focus = false; markerDrop.app.markerSpot = null }
                    }
                }
            }
        }
    }
}
