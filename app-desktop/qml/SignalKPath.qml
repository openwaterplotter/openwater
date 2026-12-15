// The exact Signal K name of what a tile shows (on every edit dialog), small
// and gray, for whoever wires up instruments. Plain text: a tap on it is the row's tap.
import QtQuick

Text {
    property var paths: []
    wrapMode: Text.WrapAnywhere
    textFormat: Text.PlainText
    text: paths.filter(p => p).join("\n")
    font.pixelSize: 13
    font.family: Qt.platform.os === "windows" ? "Consolas" : "DejaVu Sans Mono"
    color: Theme.c("#5b6670")
}
