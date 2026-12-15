// A name for the route, before saving it: the first Save, and Save as (from the route's Settings
// dialog). The core offers one from the places at its ends and the date, to keep or change; its
// offer replaces the name shown until something is typed.
import QtQuick

Rectangle {
    id: routeName
    // Main.qml: the core, and routeJustSaved (said in the route's Settings dialog).
    required property var app
    property bool shown: false
    property bool typed: false
    function ask() {
        typed = false
        routeNameInput.text = app.core.routeSuggestedName
        app.core.routeSuggestName(-new Date().getTimezoneOffset())
        shown = true
        routeNameInput.forceActiveFocus()
        routeNameInput.selectAll()
    }
    function save() {
        const name = routeNameInput.text.trim()
        if (name === "") return
        app.core.routeSave(-new Date().getTimezoneOffset(), name)
        shown = false
        app.routeJustSaved = true
    }
    Connections {
        target: routeName.app.core
        function onSavedChanged() {
            if (routeName.shown && !routeName.typed && routeNameInput.text !== routeName.app.core.routeSuggestedName) {
                routeNameInput.text = routeName.app.core.routeSuggestedName
                routeNameInput.selectAll()
            }
        }
    }

    color: Theme.keep("#66000000")
    TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: routeName.shown = false }
    Rectangle {
        anchors.centerIn: parent
        width: Math.min(460, parent.width - 32)
        height: routeNameColumn.implicitHeight + 40
        radius: 16
        color: Theme.c("#ffffff")
        TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds }
        MouseArea { anchors.fill: parent; acceptedButtons: Qt.NoButton; onWheel: wheel => wheel.accepted = true }
        Column {
            id: routeNameColumn
            anchors { left: parent.left; right: parent.right; top: parent.top; margins: 20 }
            spacing: 12
            Text { text: "Save route"; font.pixelSize: 22; font.bold: true; color: Theme.c("#1b1f24") }
            Text { text: "Name"; font.pixelSize: 15; color: Theme.c("#5b6670") }
            Rectangle {
                width: parent.width
                height: 48
                radius: 8
                color: Theme.c("#ffffff")
                border.color: Theme.c("#8c96a0")
                TextInput {
                    id: routeNameInput
                    anchors { fill: parent; leftMargin: 12; rightMargin: 12 }
                    verticalAlignment: TextInput.AlignVCenter
                    font.pixelSize: 17
                    color: Theme.c("#1b1f24")
                    clip: true
                    selectByMouse: true
                    maximumLength: 200
                    onTextEdited: routeName.typed = true
                    property string doneText: "Save"
                    onAccepted: routeName.save()
                }
            }
            Row {
                spacing: 10
                Rectangle {
                    width: routeNameSaveText.implicitWidth + 48
                    height: 48
                    radius: 8
                    color: Theme.c("#1e2a33")
                    opacity: routeNameInput.text.trim() !== "" ? 1 : 0.4
                    Text { id: routeNameSaveText; anchors.centerIn: parent; text: "Save"; font.pixelSize: 17; color: Theme.c("white") }
                    TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: routeName.save() }
                }
                DialogButton {
                    text: "Cancel"
                    onClicked: routeName.shown = false
                }
            }
        }
    }
}
