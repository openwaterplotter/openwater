// A dialog over the dashboard, as its setup sheets are: a card with a title over what is put in
// it, scrolling when taller than the window; a tap outside closes it (`dismissed`).
import QtQuick
import QtQuick.Window

Rectangle {
    id: dialog
    default property alias content: body.data
    property string title: ""
    // An X in the top right that closes it (dialogs with nothing to save).
    property bool closeX: false
    // How wide it may be, and the space kept above and below it.
    property real maxWidth: 480
    property real margin: 16
    signal dismissed()
    anchors.fill: parent
    z: 50
    color: Theme.keep("#66000000")
    // Closed, its text boxes give up the keyboard: else typing on a locked dashboard goes into
    // the last tile's Label box and opens its setup again.
    onVisibleChanged: {
        if (visible) return
        for (let it = dialog.Window.activeFocusItem; it; it = it.parent)
            if (it === dialog) { dialog.Window.activeFocusItem.focus = false; break }
    }
    // It takes every press and drag itself, so nothing under it moves (a drag on a tile's setup
    // would move the tile behind it); a tap outside the card closes it.
    // A MouseArea: it keeps the press from the items below, where tap handlers only watch.
    MouseArea {
        anchors.fill: parent
        preventStealing: true
        // A tap, not the end of a drag.
        property point from
        onPressed: (m) => from = Qt.point(m.x, m.y)
        onReleased: (m) => { if (Math.hypot(m.x - from.x, m.y - from.y) < 10) dialog.dismissed() }
        onWheel: wheel => wheel.accepted = true
    }
    Rectangle {
        anchors.centerIn: parent
        width: Math.min(dialog.maxWidth, parent.width - 32)
        height: Math.min(parent.height - 2 * dialog.margin, dialogColumn.implicitHeight + 40)
        radius: 16
        color: Theme.c("#ffffff")
        // Presses on the card itself (not its buttons and boxes) stop here: they don't close it.
        MouseArea { anchors.fill: parent; preventStealing: true; onWheel: wheel => wheel.accepted = true }
        Item {
            visible: dialog.closeX
            // Over the scrolling content.
            z: 2
            anchors { right: parent.right; top: parent.top; margins: 8 }
            width: 48; height: 48
            Text { anchors.centerIn: parent; text: "✕"; font.pixelSize: 22; color: Theme.c("#1b1f24") }
            TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: dialog.dismissed() }
        }
        // Taller than the screen (the Add dialog on a 7-inch one), it scrolls.
        Flickable {
            id: dialogFlick
            anchors.fill: parent
            clip: true
            contentWidth: width
            contentHeight: dialogColumn.implicitHeight + 40
            interactive: contentHeight > height
            boundsBehavior: Flickable.StopAtBounds
            Column {
                id: dialogColumn
                x: 20
                y: 20
                width: parent.width - 40
                spacing: 14
                Text { text: dialog.title; font.pixelSize: 22; font.bold: true; color: Theme.c("#1b1f24") }
                Item {
                    id: body
                    width: parent.width
                    height: childrenRect.height
                }
            }
        }
        // That it scrolls, plainly (with no scroll bar it's hard to know):
        // a bar on the right while there's more, and at the bottom a fade with "More" until
        // the end is reached.
        readonly property bool scrolls: dialogFlick.contentHeight > dialogFlick.height + 1
        readonly property bool moreBelow: scrolls && dialogFlick.contentY < dialogFlick.contentHeight - dialogFlick.height - 4
        Rectangle {
            visible: parent.scrolls
            anchors { right: parent.right; rightMargin: 4 }
            width: 6
            radius: 3
            color: Theme.c("#8c96a0")
            opacity: 0.8
            y: 12 + (parent.height - 24 - height) * dialogFlick.contentY / Math.max(1, dialogFlick.contentHeight - dialogFlick.height)
            height: Math.max(32, (parent.height - 24) * dialogFlick.height / Math.max(1, dialogFlick.contentHeight))
        }
        Rectangle {
            visible: parent.moreBelow
            anchors { left: parent.left; right: parent.right; bottom: parent.bottom; rightMargin: 12 }
            height: 56
            radius: 16
            gradient: Gradient {
                GradientStop { position: 0; color: "transparent" }
                GradientStop { position: 0.6; color: Theme.c("#ffffff") }
            }
            Text {
                anchors { horizontalCenter: parent.horizontalCenter; bottom: parent.bottom; bottomMargin: 8 }
                text: "More  ▾"
                font.pixelSize: 15
                font.bold: true
                color: Theme.c("#3d4650")
            }
            // A tap scrolls on by most of a screen.
            TapHandler {
                gesturePolicy: TapHandler.ReleaseWithinBounds
                onTapped: dialogFlick.contentY = Math.min(dialogFlick.contentHeight - dialogFlick.height,
                                                          dialogFlick.contentY + dialogFlick.height * 0.8)
            }
        }
    }
}
