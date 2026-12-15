// A button with words: outlined, or filled for the main one (AppButton, which makes it usable by
// keyboard and screen reader).
import QtQuick

AppButton {
    property bool filled: false
    implicitHeight: 48
    font.pixelSize: 17
    fill: filled ? Theme.c("#1e2a33") : "transparent"
    frame: filled ? 0 : 1.5
    textColor: filled ? Theme.c("#ffffff") : ink
}
