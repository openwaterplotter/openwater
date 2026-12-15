// A row with an on/off switch, as Settings' switches. The whole row is the switch for the keyboard
// (Tab, Space) and a screen reader.
import QtQuick

Rectangle {
    id: switchRow
    property string text: ""
    property string detail: ""
    property bool on: false
    // Why it can't be switched now, in red beside the switch ("Chart is
    // too short."); with one, the switch is dimmed and takes no tap.
    property string blocked: ""
    signal toggled()
    activeFocusOnTab: true
    Accessible.role: Accessible.CheckBox
    Accessible.name: text
    Accessible.description: blocked !== "" ? blocked : detail
    Accessible.checkable: true
    Accessible.checked: on
    Accessible.onToggleAction: flip()
    Accessible.onPressAction: flip()
    Keys.onSpacePressed: flip()
    Keys.onReturnPressed: flip()
    Keys.onEnterPressed: flip()
    function flip() {
        if (blocked === "") toggled()
    }
    height: Math.max(56, switchText.implicitHeight + 20)
    radius: 8
    color: Theme.c("#f1f4f6")
    Column {
        id: switchText
        anchors { left: parent.left; leftMargin: 14; right: blockedText.visible ? blockedText.left : knob.left; rightMargin: 12
                  verticalCenter: parent.verticalCenter }
        spacing: 2
        Text { text: switchRow.text; font.pixelSize: 17; color: Theme.c("#1b1f24") }
        Text {
            visible: switchRow.detail !== ""
            width: parent.width
            wrapMode: Text.WordWrap
            textFormat: Text.PlainText
            text: switchRow.detail
            font.pixelSize: 14
            color: Theme.c("#5b6670")
        }
    }
    Text {
        id: blockedText
        visible: switchRow.blocked !== ""
        anchors { right: knob.left; rightMargin: 10; verticalCenter: parent.verticalCenter }
        width: Math.min(implicitWidth, 120)
        wrapMode: Text.WordWrap
        horizontalAlignment: Text.AlignRight
        text: switchRow.blocked
        font.pixelSize: 14
        color: Theme.keep("#b42318")
    }
    Rectangle {
        id: knob
        anchors { right: parent.right; rightMargin: 14; verticalCenter: parent.verticalCenter }
        width: 52; height: 30; radius: 15
        opacity: switchRow.blocked !== "" ? 0.4 : 1
        color: switchRow.on ? Theme.c("#1e2a33") : Theme.c("#b8c1c9")
        Rectangle {
            x: switchRow.on ? parent.width - width - 3 : 3
            anchors.verticalCenter: parent.verticalCenter
            width: 24; height: 24; radius: 12
            color: Theme.keep("#ffffff")
            Behavior on x { NumberAnimation { duration: 120 } }
        }
    }
    Rectangle {
        anchors { fill: parent; margins: -3 }
        radius: switchRow.radius + 3
        visible: switchRow.activeFocus
        color: "transparent"
        border.width: 2
        border.color: Theme.keep("#2563eb")
    }
    TapHandler {
        enabled: switchRow.blocked === ""
        gesturePolicy: TapHandler.ReleaseWithinBounds
        onTapped: switchRow.flip()
    }
}
