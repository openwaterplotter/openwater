// An on/off switch in Settings' look: orange when on. Usable by keyboard (Tab, then
// Space or Enter) and named for a screen reader (`accessibleName`, the words beside it). It
// says it was toggled; the page changes `on`.
import QtQuick

Rectangle {
    id: appSwitch
    property bool on: false
    property string accessibleName: ""
    signal toggled()

    width: 64; height: 36; radius: 18
    color: on ? Theme.keep("#ea580c") : Theme.keep("#c3cbd2")
    opacity: enabled ? 1 : 0.4

    activeFocusOnTab: true
    Accessible.role: Accessible.CheckBox
    Accessible.name: accessibleName
    Accessible.checkable: true
    Accessible.checked: on
    Accessible.onToggleAction: flip()
    Accessible.onPressAction: flip()
    Keys.onSpacePressed: flip()
    Keys.onReturnPressed: flip()
    Keys.onEnterPressed: flip()

    function flip() {
        if (enabled) toggled()
    }

    Rectangle {
        x: appSwitch.on ? appSwitch.width - width - 4 : 4
        anchors.verticalCenter: parent.verticalCenter
        width: 28; height: 28; radius: 14
        color: Theme.keep("white")
    }
    Rectangle {
        anchors { fill: parent; margins: -4 }
        radius: appSwitch.radius + 4
        visible: appSwitch.activeFocus
        color: "transparent"
        border.width: 2
        border.color: Theme.keep("#2563eb")
    }
    // The tap is this switch's alone: with the default policy it also reaches what lies behind a
    // dialog the switch is in.
    TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: appSwitch.flip() }
}
