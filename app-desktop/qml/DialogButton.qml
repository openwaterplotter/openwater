// The outlined button of the app's dialogs (Cancel, Skip rename, Not now): a word in a rounded
// frame (AppButton). Inactive, it's faded and a press does nothing.
import QtQuick

AppButton {
    implicitWidth: labelWidth + 40
    font.pixelSize: 17
    fadedOpacity: 0.35
}
