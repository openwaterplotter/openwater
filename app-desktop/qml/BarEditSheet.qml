// One of the bars' values: its label and limit, in a dialog of its own.
// Save puts them in the Bars dialog, which saves the tile.
import QtQuick
import "DashLayout.js" as L

SheetDialog {
    id: root
    required property var page
    visible: page.barEdit !== null
    title: page.barEdit ? page.fullNameOf(page.barEdit.path) : ""
    closeX: true
    onDismissed: page.barEdit = null
    Column {
        width: parent.width
        spacing: 14
        SignalKPath { width: parent.width; paths: page.barEdit ? [page.barEdit.path] : [] }
        Column {
            width: parent.width
            spacing: 6
            Text { text: "Label"; font.pixelSize: 15; color: Theme.c("#5b6670") }
            Rectangle {
                width: parent.width
                height: 48
                radius: 8
                color: Theme.c("#ffffff")
                border.color: barLabelInput.activeFocus ? Theme.keep("#ea580c") : Theme.c("#8c96a0")
                border.width: barLabelInput.activeFocus ? 2 : 1
                TextInput {
                    id: barLabelInput
                    anchors { fill: parent; leftMargin: 12; rightMargin: 12 }
                    verticalAlignment: TextInput.AlignVCenter
                    font.pixelSize: 17
                    color: Theme.c("#1b1f24")
                    clip: true
                    selectByMouse: true
                    maximumLength: 30
                    property string doneText: "Save"
                    text: page.barEdit ? page.barEdit.label : ""
                    onTextEdited: page.setBarEdit("label", text)
                    onAccepted: page.saveBarEdit()
                }
                Text {
                    visible: barLabelInput.text === ""
                    anchors { left: parent.left; leftMargin: 12; verticalCenter: parent.verticalCenter }
                    // What the bar says when left empty.
                    text: page.barEdit ? L.barLabel(page.fullNameOf(page.barEdit.path)) : ""
                    font.pixelSize: 17
                    color: Theme.c("#8c96a0")
                }
            }
        }
        StyleChoice {
            page: root.page
            width: parent.width
            title: "Highlight when"
            choices: [{ "id": "none", "text": "Not set" }, { "id": "below", "text": "Below" }, { "id": "above", "text": "Above" }]
            chosen: page.barEdit && page.barEdit.side ? page.barEdit.side : "none"
            onPicked: (id) => page.setBarEdit("side", id === "none" ? "" : id)
        }
        LevelField {
            visible: !!page.barEdit && page.barEdit.side !== ""
            width: parent.width
            title: "Limit"
            value: page.barEdit ? page.barEdit.level : 25
            onEdited: (v) => page.setBarEdit("level", v)
        }
        Row {
            spacing: 10
            BarButton { text: "Save"; filled: true; onClicked: page.saveBarEdit() }
            BarButton { text: "Cancel"; onClicked: page.barEdit = null }
        }
    }
}
