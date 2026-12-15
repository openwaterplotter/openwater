// The countdown timer tile (timer.rs): the time left large, a ring emptying,
// and Start/Pause and Reset. One timer for the boat: every timer tile and screen shows the same.
// At zero it sounds with the alarms and turns red: "Time's up", with Silence.
import QtQuick

Rectangle {
    id: tile
    // The core's timer: {length_s, running, ends_unix, left_s, done, silenced}.
    property var timer: ({})
    property string name: ""
    property string palette: "day"
    property string layout: "standard"
    property string labelAlign: "center"
    signal startPause()
    signal reset()
    signal silence()

    readonly property bool far: layout === "far"
    function c(day) { return Theme.at(day, palette, false) }
    readonly property real margin: 8 + border.width
    readonly property bool running: !!timer.running
    readonly property bool done: !!timer.done
    readonly property real lengthS: timer.length_s || 300
    // Counted here between the core's states, from when it ends.
    property real nowMs: Date.now()
    Timer { interval: 200; running: tile.running; repeat: true; onTriggered: tile.nowMs = Date.now() }
    readonly property real leftS: running && timer.ends_unix ? Math.max(0, timer.ends_unix - nowMs / 1000) : (timer.left_s ?? lengthS)
    function clockText(s) {
        const t = Math.ceil(s)
        const h = Math.floor(t / 3600), m = Math.floor(t % 3600 / 60), sec = t % 60
        const two = (n) => (n < 10 ? "0" : "") + n
        return h > 0 ? h + ":" + two(m) + ":" + two(sec) : m + ":" + two(sec)
    }

    color: done && !timer.silenced && flash.on ? Theme.keep("#b42318") : c("#ffffff")
    border.color: done ? Theme.keep("#b42318") : c("#d5dbe0")
    // At zero, the tile flashes red until silenced.
    Timer {
        id: flash
        property bool on: false
        interval: 500
        running: tile.done && !tile.timer.silenced
        repeat: true
        onTriggered: on = !on
        onRunningChanged: if (!running) on = false
    }
    readonly property color ink: done && !timer.silenced && flash.on ? Theme.keep("#ffffff") : c("#1b1f24")

    Text {
        id: label
        x: tile.margin
        y: tile.margin
        width: parent.width - 2 * tile.margin
        horizontalAlignment: tile.labelAlign === "left" ? Text.AlignLeft
                           : tile.labelAlign === "right" ? Text.AlignRight : Text.AlignHCenter
        elide: Text.ElideRight
        text: tile.done ? "Time's up" : tile.name
        font.pixelSize: tile.far ? Math.max(16, Math.min(40, tile.height * 0.12)) : Math.max(13, Math.min(20, tile.height * 0.09))
        font.bold: tile.far || tile.done
        // At zero: white on the red flash, red between.
        color: tile.done ? (flash.on ? Theme.keep("#ffffff") : Theme.keep("#b42318"))
                         : tile.far ? tile.c("#1b1f24") : tile.c("#5b6670")
    }
    Item {
        id: area
        anchors { left: parent.left; right: parent.right; top: label.bottom; bottom: buttons.top; margins: tile.margin }
        // The ring, as large as fits, the time inside.
        readonly property real d: Math.max(10, Math.min(width, height))
        Canvas {
            id: ring
            width: area.d; height: area.d
            anchors.centerIn: parent
            readonly property string key: [Math.round(tile.leftS * 4), tile.lengthS, tile.palette, tile.done, width].join("|")
            onKeyChanged: requestPaint()
            onPaint: {
                const g = getContext("2d")
                g.reset()
                const w = Math.max(4, width * 0.06), r = width / 2 - w / 2 - 1
                g.lineWidth = w
                g.lineCap = "round"
                g.strokeStyle = String(tile.c("#d5dbe0"))
                g.beginPath(); g.arc(width / 2, height / 2, r, 0, 2 * Math.PI); g.stroke()
                const f = Math.max(0, Math.min(1, tile.leftS / tile.lengthS))
                if (f > 0) {
                    g.strokeStyle = String(tile.leftS <= 10 ? Theme.keep("#d92d20") : Theme.keep("#ea580c"))
                    g.beginPath()
                    g.arc(width / 2, height / 2, r, -Math.PI / 2, -Math.PI / 2 + 2 * Math.PI * Math.min(0.999, f))
                    g.stroke()
                }
            }
        }
        Text {
            anchors.centerIn: ring
            width: ring.width * 0.72
            height: ring.height * 0.42
            horizontalAlignment: Text.AlignHCenter
            verticalAlignment: Text.AlignVCenter
            fontSizeMode: Text.Fit
            minimumPixelSize: 10
            font.pixelSize: 120
            font.bold: true
            font.family: "monospace"
            text: tile.clockText(tile.leftS)
            color: tile.ink
        }
    }
    Row {
        id: buttons
        anchors { horizontalCenter: parent.horizontalCenter; bottom: parent.bottom; bottomMargin: tile.margin }
        spacing: 8
        readonly property real h: Math.max(36, Math.min(56, tile.height * 0.18))
        TimerButton {
            visible: !(tile.done && !tile.timer.silenced)
            text: tile.done ? "Again" : tile.running ? "Pause" : "Start"
            filled: true
            onClicked: tile.done ? tile.reset() : tile.startPause()
        }
        TimerButton {
            visible: !tile.running && !tile.done && tile.leftS < tile.lengthS
            text: "Reset"
            onClicked: tile.reset()
        }
        TimerButton {
            visible: tile.done && !tile.timer.silenced
            text: "Silence"
            filled: true
            onClicked: tile.silence()
        }
    }
    component TimerButton: AppButton {
        property bool filled: false
        width: Math.max(buttons.h * 2, labelWidth + 28)
        height: buttons.h
        pressShade: false
        ink: filled ? "transparent" : tile.c("#1e2a33")
        fill: filled ? (pressed ? Theme.keep("#c2410c") : Theme.keep("#ea580c")) : (pressed ? tile.c("#e3e8ec") : tile.c("#ffffff"))
        textColor: filled ? Theme.keep("#ffffff") : tile.c("#1b1f24")
        font.pixelSize: Math.max(14, buttons.h * 0.4)
        font.bold: true
    }
}
