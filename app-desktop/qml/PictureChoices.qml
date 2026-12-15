// One of a style's choices, by pictures side by side, each with its name under it; the one
// chosen outlined in orange with a tick (Android's PictureChoices).
import QtQuick

Column {
    id: pictureChoices
    required property var page
    property string title: ""
    property string key: ""
    property var choices: []
    property string chosen: ""
    width: parent ? parent.width : 0
    spacing: 8
    Text { text: pictureChoices.title; font.pixelSize: 15; font.weight: Font.Medium; color: Theme.c("#4a5560") }
    Row {
        spacing: 12
        Repeater {
            model: pictureChoices.choices
            Column {
                id: pictureChoice
                required property var modelData
                readonly property bool on: pictureChoices.chosen === modelData.id
                width: (pictureChoices.width - 12 * (pictureChoices.choices.length - 1)) / pictureChoices.choices.length
                spacing: 6
                Item {
                    width: parent.width
                    height: width * 72 / 112
                    StylePicture {
                        page: pictureChoices.page
                        anchors.fill: parent
                        choice: pictureChoices.key + "/" + pictureChoice.modelData.id
                    }
                    Rectangle {
                        anchors.fill: parent
                        radius: 14
                        color: "transparent"
                        border.width: pictureChoice.on ? 3 : 1
                        border.color: pictureChoice.on ? Theme.keep("#ea580c") : Theme.c("#8b96a0")
                    }
                    Rectangle {
                        visible: pictureChoice.on
                        anchors { right: parent.right; top: parent.top; margins: 5 }
                        width: 20; height: 20; radius: 10
                        color: Theme.keep("#ea580c")
                        Text { anchors.centerIn: parent; text: "✓"; font.pixelSize: 13; font.bold: true; color: Theme.keep("#ffffff") }
                    }
                }
                Text {
                    anchors.horizontalCenter: parent.horizontalCenter
                    text: pictureChoice.modelData.text
                    font.pixelSize: 15
                    font.weight: pictureChoice.on ? Font.Medium : Font.Normal
                    color: Theme.c("#141a21")
                }
                TapHandler {
                    gesturePolicy: TapHandler.ReleaseWithinBounds
                    onTapped: page.setStyle(pictureChoices.key, pictureChoice.modelData.id)
                }
            }
        }
    }
}
