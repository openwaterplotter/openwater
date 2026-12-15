// One of a style's choices: a title, a note, and its buttons, the chosen one filled.
import QtQuick

Column {
    id: styleChoice
    required property var page
    property string title: ""
    property string note: ""
    property var choices: []
    property string chosen: ""
    // A kind of tile ("wind", "percent"...): each choice is then a picture of that tile in that
    // look, with its name under it; "" for words.
    property string pictureType: ""
    // What the pictures show (page.draftSample), or null for their samples.
    property var sample: null
    signal picked(string id)
    spacing: 6
    Text { text: styleChoice.title; font.pixelSize: 15; color: Theme.c("#5b6670") }
    Flow {
        visible: styleChoice.pictureType === ""
        width: parent.width
        spacing: 8
        Repeater {
            model: styleChoice.pictureType === "" ? styleChoice.choices : []
            BarButton {
                required property var modelData
                text: modelData.text
                filled: styleChoice.chosen === modelData.id
                // A choice that can't be had yet ({"off": true}): grayed, no tap.
                active: modelData.off !== true
                onClicked: styleChoice.picked(modelData.id)
            }
        }
    }
    Flow {
        visible: styleChoice.pictureType !== ""
        width: parent.width
        spacing: 8
        Repeater {
            // Only while shown: the setup sheets keep a hidden choice for each kind of tile, and
            // one would draw the tile being set up (`sample`) as a kind it isn't.
            model: styleChoice.pictureType !== "" && styleChoice.visible ? styleChoice.choices : []
            Rectangle {
                id: pictureChoice
                required property var modelData
                readonly property bool on: styleChoice.chosen === modelData.id
                width: 112; height: 104
                radius: 10
                color: on ? Theme.c("#e3e8ec") : Theme.c("#f6f8f9")
                border.color: on ? Theme.c("#1e2a33") : Theme.c("#d5dbe0")
                border.width: on ? 2.5 : 1
                TilePreview {
                    anchors { left: parent.left; right: parent.right; top: parent.top; bottom: pictureName.top; margins: 6 }
                    type: styleChoice.pictureType
                    shape: pictureChoice.modelData.id
                    sample: styleChoice.sample
                    palette: page.tilePalette
                    window: page.window
                }
                Text {
                    id: pictureName
                    anchors { left: parent.left; right: parent.right; bottom: parent.bottom; bottomMargin: 6 }
                    horizontalAlignment: Text.AlignHCenter
                    elide: Text.ElideRight
                    text: pictureChoice.modelData.text
                    font.pixelSize: 13
                    font.bold: pictureChoice.on
                    color: Theme.c("#1b1f24")
                }
                TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: styleChoice.picked(pictureChoice.modelData.id) }
            }
        }
    }
    Text {
        visible: styleChoice.note !== ""
        width: parent.width
        wrapMode: Text.WordWrap
        text: styleChoice.note
        font.pixelSize: 14
        color: Theme.c("#5b6670")
    }
}
