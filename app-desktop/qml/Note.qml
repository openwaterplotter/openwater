// A note under a heading or a choice: smaller, gray words that wrap to the width they're given.
import QtQuick

Text {
    width: parent ? parent.width : 0
    wrapMode: Text.WordWrap
    font.pixelSize: 15
    color: Theme.c("#5b6670")
}
