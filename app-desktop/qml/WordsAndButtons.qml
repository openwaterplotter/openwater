// What a card along the top of the chart holds (ChartBanner.qml, ChartOffer.qml): its words, with
// its buttons to their right, or under them where the words would have too little width left (an
// upright screen, FR-CHT-019).
import QtQuick

Item {
    id: content
    property alias text: words.text
    // Free at the words' left, for a colored dot.
    property real indent: 0
    // Up to this wide, the buttons go under the words.
    property real narrowWidth: 330
    readonly property bool narrow: width < narrowWidth
    default property alias buttons: buttonRow.data

    implicitHeight: narrow ? words.implicitHeight + 8 + buttonRow.implicitHeight
                           : Math.max(words.implicitHeight, buttonRow.implicitHeight)

    Text {
        id: words
        x: content.indent
        y: content.narrow ? 0 : (content.height - height) / 2
        width: content.width - content.indent - (content.narrow ? 0 : buttonRow.implicitWidth + 12)
        wrapMode: Text.WordWrap
        font.pixelSize: 16
        color: Theme.c("#1b1f24")
    }
    // For the dot.
    readonly property real wordsMiddle: words.y + words.height / 2
    Row {
        id: buttonRow
        spacing: 12
        anchors.right: parent.right
        y: content.narrow ? content.height - height : (content.height - height) / 2
    }
}
