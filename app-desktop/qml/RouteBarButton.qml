// A button on the route bar and in the route's dialogs: a word, bold when it's the main one
// (AppButton).
import QtQuick

AppButton {
    property bool strong: false
    width: labelWidth + 32
    height: 44
    frame: 0
    fill: Theme.c("#ffffff")
    font.bold: strong
}
