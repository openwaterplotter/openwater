// Setting up a bars tile: its values (up to 10), each one's limit, the look and the label.
import QtQuick
import "DashLayout.js" as L

SheetDialog {
    id: root
    required property var page
    visible: page.draftBars && page.tileDraft.path !== "" && !page.choosingValue && page.barEdit === null
    title: "Bars"
    closeX: true
    onDismissed: page.cancelDraft()
    Column {
        width: parent.width
        spacing: 14
        Column {
            width: parent.width
            spacing: 6
            Text { text: "Shows"; font.pixelSize: 15; color: Theme.c("#5b6670") }
            ListView {
                id: barList
                width: parent.width
                height: Math.min(contentHeight, 4.5 * 64)
                clip: true
                spacing: 4
                boundsBehavior: Flickable.StopAtBounds
                model: page.draftBars ? page.tileDraft.paths : []
                delegate: Rectangle {
                    id: barRow
                    required property var modelData
                    width: barList.width
                    height: 60
                    radius: 8
                    color: Theme.c("#f1f4f6")
                    Column {
                        anchors { left: parent.left; leftMargin: 14; right: barLimit.left; rightMargin: 8; verticalCenter: parent.verticalCenter }
                        spacing: 2
                        Text {
                            width: parent.width
                            elide: Text.ElideRight
                            text: page.barName(barRow.modelData)
                            font.pixelSize: 17
                            color: Theme.c("#1b1f24")
                        }
                        SignalKPath { width: parent.width; paths: [barRow.modelData] }
                    }
                    Text {
                        id: barLimit
                        anchors { right: barRemove.left; verticalCenter: parent.verticalCenter }
                        text: page.tileDraft ? L.limitText(page.tileDraft.limits[barRow.modelData]) : ""
                        font.pixelSize: 15
                        color: Theme.c("#5b6670")
                    }
                    TapHandler {
                        gesturePolicy: TapHandler.ReleaseWithinBounds
                        onTapped: page.editBar(barRow.modelData)
                    }
                    Item {
                        id: barRemove
                        anchors { right: parent.right; verticalCenter: parent.verticalCenter }
                        width: 48; height: 48
                        Text { anchors.centerIn: parent; text: "✕"; font.pixelSize: 18; color: Theme.c("#5b6670") }
                        TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: page.removeBar(barRow.modelData) }
                    }
                }
            }
            BarButton {
                visible: page.draftBars && page.tileDraft.paths.length < L.MAX_BARS
                text: "Add a value"
                onClicked: page.choosingValue = true
            }
        }
        StyleChoice {
            page: root.page
            width: parent.width
            title: "Show as"
            pictureType: "bars"
            sample: page.draftSample
            choices: [{ "id": "vertical", "text": "Vertical" }, { "id": "horizontal", "text": "Horizontal" }]
            chosen: page.draftBars && page.tileDraft.shape ? page.tileDraft.shape : "vertical"
            onPicked: (id) => page.setDraft("shape", id)
        }
        Column {
            width: parent.width
            spacing: 6
            Text { text: "Label"; font.pixelSize: 15; color: Theme.c("#5b6670") }
            Rectangle {
                width: parent.width
                height: 48
                radius: 8
                color: Theme.c("#ffffff")
                border.color: barsLabelInput.activeFocus ? Theme.keep("#ea580c") : Theme.c("#8c96a0")
                border.width: barsLabelInput.activeFocus ? 2 : 1
                TextInput {
                    id: barsLabelInput
                    anchors { fill: parent; leftMargin: 12; rightMargin: 12 }
                    verticalAlignment: TextInput.AlignVCenter
                    font.pixelSize: 17
                    color: Theme.c("#1b1f24")
                    clip: true
                    selectByMouse: true
                    maximumLength: 40
                    property string doneText: "Save"
                    text: page.draftBars ? page.tileDraft.label : ""
                    onTextEdited: page.setDraft("label", text)
                    onAccepted: page.saveDraft()
                }
                Text {
                    visible: barsLabelInput.text === ""
                    anchors { left: parent.left; leftMargin: 12; verticalCenter: parent.verticalCenter }
                    text: "Levels"
                    font.pixelSize: 17
                    color: Theme.c("#8c96a0")
                }
            }
        }
        Text {
            width: parent.width
            wrapMode: Text.WordWrap
            text: "Tap a value to change its label, or when its bar turns red (never an alarm)."
            font.pixelSize: 14
            color: Theme.c("#5b6670")
        }
        Row {
            spacing: 10
            BarButton { text: "Save"; filled: true; onClicked: page.saveDraft() }
            BarButton { text: "Cancel"; onClicked: page.cancelDraft() }
        }
    }
}
