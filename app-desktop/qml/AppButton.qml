// The app's buttons: every page's button is one of these in that page's colors, so all
// of them take keyboard focus with Tab, press with Enter or Space, show a ring while focused, and
// give a screen reader a name and a role. Words (`text`), or drawn content as children with an
// `accessibleName` for it.
import QtQuick

Rectangle {
    id: button
    property alias text: label.text
    property alias font: label.font
    // The frame and, unless `textColor` is set, the words.
    property color ink: Theme.c("#1b1f24")
    property color textColor: ink
    property color fill: "transparent"
    // The frame's width: 0 for none.
    property real frame: 1.5
    // Off: faded and a press does nothing. Apart from Item's `enabled`, which some pages bind for
    // other reasons.
    property bool active: true
    property real fadedOpacity: 0.4
    // What a screen reader says: the words, or a name for a drawn button.
    property string accessibleName: text
    // Whether a press darkens it a moment; off where the page shows the press itself.
    property bool pressShade: true
    readonly property bool pressed: tap.pressed
    // The words' own width, for a page that sizes the button by them.
    readonly property real labelWidth: label.implicitWidth
    readonly property bool usable: active && enabled
    signal clicked()

    implicitWidth: label.implicitWidth + 36
    implicitHeight: 48
    radius: 8
    color: fill
    border.width: frame
    border.color: ink
    opacity: usable ? 1 : fadedOpacity

    activeFocusOnTab: true
    Accessible.role: Accessible.Button
    Accessible.name: accessibleName
    Accessible.onPressAction: press()
    Keys.onReturnPressed: press()
    Keys.onEnterPressed: press()
    Keys.onSpacePressed: press()

    function press() {
        if (usable) clicked()
    }

    Text {
        id: label
        anchors.centerIn: parent
        // Shrinks to fit a narrow button rather than spilling out.
        width: Math.min(implicitWidth, Math.max(0, button.width - 12))
        horizontalAlignment: Text.AlignHCenter
        fontSizeMode: Text.HorizontalFit
        minimumPixelSize: 11
        font.pixelSize: 16
        color: button.textColor
        visible: text !== ""
    }
    Rectangle {
        anchors.fill: parent
        radius: button.radius
        visible: button.pressShade && tap.pressed && button.usable
        color: Theme.c("#1a000000")
    }
    // The keyboard's place: drawn outside, so it doesn't change the button's own look.
    Rectangle {
        anchors { fill: parent; margins: -4 }
        radius: button.radius + 4
        visible: button.activeFocus
        color: "transparent"
        border.width: 2
        border.color: Theme.keep("#2563eb")
    }
    TapHandler {
        id: tap
        gesturePolicy: TapHandler.ReleaseWithinBounds
        onTapped: button.press()
    }
}
