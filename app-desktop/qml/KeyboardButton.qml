// The on-screen keyboard's button (FR-UI-010): at the right end of the field being typed into,
// while the keyboard isn't up. A Pi with a physical keyboard out of reach, its screen not found
// to be touch, has no other way to the on-screen one. Placed over the field and moved with it
// (it may scroll), in its parent's coordinates.
import QtQuick

Rectangle {
    id: keyboardButton
    property Item field: null
    signal asked()
    // Named for a screen reader, but not in the Tab order: Tab would take the focus off the field
    // it's for.
    Accessible.role: Accessible.Button
    Accessible.name: "Keyboard"
    Accessible.onPressAction: asked()
    width: 40; height: 32
    radius: 6
    color: keyboardTap.pressed ? Theme.c("#c9d1d8") : Theme.c("#e9edf0")
    border.color: Theme.c("#8c96a0")
    function place() {
        if (!field) return
        // A small box with its number on the right (a needle's scale, a band's ends) asks
        // for it at its left end, where it covers nothing.
        if (field.keyboardButtonLeft === true) { // qmllint disable missing-property
            const q = field.mapToItem(parent, 0, field.height / 2)
            x = q.x - 8
            y = q.y - height / 2
            return
        }
        const p = field.mapToItem(parent, field.width, field.height / 2)
        x = p.x - width + 8
        y = p.y - height / 2
    }
    // Placed again when the field, or anything it's in, moves, changes size or scrolls (a
    // Flickable's content). `watched`: the signals connected, let go when the field changes.
    property var watched: []
    readonly property var follow: () => keyboardButton.place()
    function unwatch() {
        for (const s of watched) {
            try { s.disconnect(follow) } catch (e) { /* its item is gone */ }
        }
        watched = []
    }
    function watch() {
        unwatch()
        if (!field || !visible) return
        const signals = []
        for (let p = field; p; p = p.parent) {
            for (const name of ["xChanged", "yChanged", "widthChanged", "heightChanged", "contentXChanged", "contentYChanged"]) {
                const s = p[name]
                if (s && s.connect) {
                    s.connect(follow)
                    signals.push(s)
                }
            }
        }
        watched = signals
        place()
    }
    onFieldChanged: watch()
    onVisibleChanged: watch()
    Component.onCompleted: watch()
    Component.onDestruction: unwatch()
    // A keyboard: keys in two rows and a space bar. Drawn: not every font has "⌨".
    Canvas {
        anchors.centerIn: parent
        width: 26; height: 18
        readonly property color ink: Theme.c("#1b1f24")
        onInkChanged: requestPaint()
        onPaint: {
            const g = getContext("2d")
            g.reset()
            g.strokeStyle = ink
            g.fillStyle = ink
            g.lineWidth = 1.5
            g.strokeRect(0.75, 0.75, 24.5, 16.5)
            for (let row = 0; row < 2; row++)
                for (let k = 0; k < 5; k++) g.fillRect(3.5 + k * 4, 3.5 + row * 4, 2.5, 2.5)
            g.fillRect(7, 12, 12, 2.5)
        }
    }
    TapHandler {
        id: keyboardTap
        gesturePolicy: TapHandler.ReleaseWithinBounds
        onTapped: keyboardButton.asked()
    }
}
