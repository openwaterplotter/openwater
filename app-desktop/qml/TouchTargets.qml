// --touch-targets: calibrating a touch screen (on the F10R, small targets needed aiming off to
// one side). Five numbered crosshairs, a tenth of the way in from each corner and one in the
// middle; each tap leaves a red dot where it landed and is printed ("TOUCH n x y target tx ty"),
// for a calibration script to fit a correction from. Over everything, taking every
// touch. With --turn 0, the window's pixels are the screen's own.
import QtQuick

Rectangle {
    id: touchTest
    color: Theme.keep("#f4f6f8")
    // Each target as a fraction of the width and height.
    readonly property var targets: [[0.1, 0.1], [0.9, 0.1], [0.1, 0.9], [0.9, 0.9], [0.5, 0.5]]
    // Where each tap landed, in pixels.
    property var taps: []
    Text {
        anchors.centerIn: parent
        anchors.verticalCenterOffset: -80
        width: parent.width * 0.7
        horizontalAlignment: Text.AlignHCenter
        wrapMode: Text.WordWrap
        font.pixelSize: 20
        color: Theme.keep("#1b1f24")
        text: touchTest.taps.length < 5
              ? "Tap the middle of crosshair " + (touchTest.taps.length + 1) + ", as exactly as you can."
              : "Done. Red dots show where the taps landed."
    }
    Repeater {
        model: touchTest.targets
        Item {
            required property var modelData
            required property int index
            x: modelData[0] * touchTest.width - 30
            y: modelData[1] * touchTest.height - 30
            width: 60; height: 60
            Rectangle { anchors.centerIn: parent; width: 60; height: 2; color: Theme.keep("#1b1f24") }
            Rectangle { anchors.centerIn: parent; width: 2; height: 60; color: Theme.keep("#1b1f24") }
            Text {
                x: 36; y: -4
                text: parent.index + 1
                font.pixelSize: 22
                font.bold: true
                color: parent.index === touchTest.taps.length ? Theme.keep("#ea580c") : Theme.keep("#1b1f24")
            }
        }
    }
    Repeater {
        model: touchTest.taps
        Rectangle {
            required property var modelData
            x: modelData[0] - 5; y: modelData[1] - 5
            width: 10; height: 10; radius: 5
            color: Theme.keep("#d92d20")
        }
    }
    // Takes every touch while it's shown (WithinBounds holds the finger from the press:
    // nothing behind it reacts).
    TapHandler {
        enabled: touchTest.visible
        gesturePolicy: TapHandler.WithinBounds
        onTapped: (point) => {
            const n = touchTest.taps.length
            if (n >= 5) return
            const t = touchTest.targets[n]
            const p = point.position
            // A touch nowhere near the crosshair (a palm, a stray finger) isn't a tap on it.
            if (Math.hypot(p.x - t[0] * touchTest.width, p.y - t[1] * touchTest.height) > 120)
                return
            console.log("TOUCH", n + 1, p.x.toFixed(1), p.y.toFixed(1), "target",
                        (t[0] * touchTest.width).toFixed(1), (t[1] * touchTest.height).toFixed(1),
                        "size", touchTest.width, touchTest.height)
            touchTest.taps = touchTest.taps.concat([[p.x, p.y]])
        }
    }
}
