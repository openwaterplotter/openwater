// An on-screen keyboard for touch screens without one (the Pi and the F10R
// panel PC; FR-UI-010). Ours, not Qt Virtual Keyboard (GPL-3 only: hard rule 2). It types
// into whatever text field has focus (`target`), so any TextInput works with it as is.
//
// Letters (Shift for one capital, twice for caps lock), digits and the common symbols, and
// the rest of ASCII's symbols: everything a Wi-Fi password can have. Hide puts it away, leaving
// the text as it is; the last key does what the field's own button does (its
// Enter), and says so: a field with `property string doneText: "Save name"` names it, others say
// Done.
import QtQuick

Rectangle {
    id: keyboard

    // The text field to type into (a TextInput or TextEdit), or null.
    property Item target: null
    // Hide was pressed: the window puts the keyboard away.
    signal hideAsked()
    // "letters", "numbers" or "symbols".
    property string mode: "letters"
    // Shift: off, for the next letter, or on until tapped again (caps lock).
    property int shift: 0 // 0 off, 1 once, 2 locked
    readonly property bool upper: shift > 0

    readonly property real keyGap: 6
    readonly property real keyWidth: (width - 2 * 8 - 9 * keyGap) / 10
    readonly property real keyHeight: Math.max(44, Math.min(58, keyWidth * 0.85))

    height: column.implicitHeight + 16
    color: Theme.c("#d3d9de")

    // Each key: what it shows, what it types (if not its label), its width in keys, and an
    // action for the special ones.
    readonly property var layouts: ({
        "letters": [
            ["q", "w", "e", "r", "t", "y", "u", "i", "o", "p"],
            ["a", "s", "d", "f", "g", "h", "j", "k", "l"],
            [{ "label": "⇧", "action": "shift", "w": 1.5 }, "z", "x", "c", "v", "b", "n", "m",
             { "label": "⌫", "action": "back", "w": 1.5 }],
            [{ "label": "123", "action": "numbers", "w": 1.5 }, { "label": ",", "w": 1 },
             { "label": "space", "type": " ", "w": 3.5 }, { "label": ".", "w": 1 },
             { "label": "Hide", "action": "hide", "w": 1.5 }, { "label": "Done", "action": "done", "w": 1.5 }]
        ],
        "numbers": [
            ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"],
            ["-", "/", ":", ";", "(", ")", "$", "&", "@", "\""],
            [{ "label": "#+=", "action": "symbols", "w": 1.5 }, ".", ",", "?", "!", "'",
             { "label": "⌫", "action": "back", "w": 1.5 }],
            [{ "label": "ABC", "action": "letters", "w": 1.5 }, { "label": "space", "type": " ", "w": 4.5 },
             { "label": "Hide", "action": "hide", "w": 1.5 }, { "label": "Done", "action": "done", "w": 1.5 }]
        ],
        "symbols": [
            ["[", "]", "{", "}", "#", "%", "^", "*", "+", "="],
            ["_", "\\", "|", "~", "<", ">", "`", "€", "£", "¥"],
            [{ "label": "123", "action": "numbers", "w": 1.5 }, ".", ",", "?", "!", "'",
             { "label": "⌫", "action": "back", "w": 1.5 }],
            [{ "label": "ABC", "action": "letters", "w": 1.5 }, { "label": "space", "type": " ", "w": 4.5 },
             { "label": "Hide", "action": "hide", "w": 1.5 }, { "label": "Done", "action": "done", "w": 1.5 }]
        ]
    })

    function press(key) {
        const t = keyboard.target
        if (!t) return
        const action = typeof key === "string" ? "" : (key.action || "")
        if (action === "shift") {
            shift = shift === 0 ? 1 : shift === 1 ? 2 : 0
            return
        }
        if (action === "letters" || action === "numbers" || action === "symbols") {
            mode = action
            return
        }
        if (action === "hide") {
            hideAsked()
            return
        }
        if (action === "done") {
            if (t.accepted) t.accepted()
            t.focus = false
            return
        }
        if (action === "back") {
            if (t.selectedText && t.selectedText.length > 0) {
                t.remove(t.selectionStart, t.selectionEnd)
            } else if (t.cursorPosition > 0) {
                t.remove(t.cursorPosition - 1, t.cursorPosition)
            }
            return
        }
        let text = typeof key === "string" ? key : (key.type !== undefined ? key.type : key.label)
        if (mode === "letters" && upper) text = text.toUpperCase()
        if (t.selectedText && t.selectedText.length > 0) t.remove(t.selectionStart, t.selectionEnd)
        t.insert(t.cursorPosition, text)
        if (shift === 1) shift = 0
    }

    // Taps on the keyboard's background don't reach what's behind it.
    MouseArea { anchors.fill: parent }

    Column {
        id: column
        anchors { left: parent.left; right: parent.right; top: parent.top; margins: 8 }
        spacing: keyboard.keyGap

        Repeater {
            model: keyboard.layouts[keyboard.mode]
            Row {
                id: keyRow
                required property var modelData
                spacing: keyboard.keyGap
                // Rows with fewer keys sit in the middle. A key `w` wide also spans the w - 1
                // gaps inside it, so a row is `units` keys and units - 1 gaps across (counting
                // only the gaps between keys put the wide-keyed rows past the right edge).
                readonly property real units: modelData.reduce((sum, k) => sum + (typeof k === "string" ? 1 : (k.w || 1)), 0)
                x: Math.max(0, (column.width - (units * keyboard.keyWidth + (units - 1) * keyboard.keyGap)) / 2)

                Repeater {
                    model: keyRow.modelData
                    Rectangle {
                        id: key
                        required property var modelData
                        readonly property bool special: typeof modelData !== "string" && !!modelData.action
                        readonly property real units: typeof modelData === "string" ? 1 : (modelData.w || 1)
                        readonly property bool isDone: typeof modelData !== "string" && modelData.action === "done"
                        readonly property string label: {
                            if (isDone) return keyboard.target && keyboard.target.doneText ? keyboard.target.doneText : "Done"
                            const l = typeof modelData === "string" ? modelData : modelData.label
                            return keyboard.mode === "letters" && keyboard.upper && l.length === 1 ? l.toUpperCase() : l
                        }
                        readonly property bool lit: typeof modelData !== "string" && modelData.action === "shift" && keyboard.shift > 0
                        width: units * keyboard.keyWidth + (units - 1) * keyboard.keyGap
                        height: keyboard.keyHeight
                        radius: 6
                        color: tap.pressed ? Theme.c("#9aa5ae")
                             : lit ? Theme.keep("#ea580c")
                             : isDone ? Theme.keep("#1d4ed8")
                             : special ? Theme.c("#b8c1c8") : Theme.c("#ffffff")
                        border.color: Theme.c("#33000000")
                        Text {
                            anchors.centerIn: parent
                            text: key.label
                            width: parent.width - 8
                            horizontalAlignment: Text.AlignHCenter
                            elide: Text.ElideRight
                            font.pixelSize: key.label.length > 2 ? 17 : 23
                            font.bold: key.special
                            color: key.lit || key.isDone ? Theme.keep("#ffffff") : Theme.c("#1b1f24")
                        }
                        // A press types (not a release): keys feel quicker, and a finger
                        // sliding to the next key doesn't lose the first.
                        TapHandler {
                            id: tap
                            gesturePolicy: TapHandler.WithinBounds
                            onPressedChanged: if (pressed) keyboard.press(key.modelData)
                        }
                        // Backspace held keeps deleting: after a moment, then quickly.
                        Timer {
                            running: tap.pressed && typeof key.modelData !== "string" && key.modelData.action === "back"
                            interval: 450
                            repeat: true
                            onTriggered: { interval = 80; keyboard.press(key.modelData) }
                            onRunningChanged: if (!running) interval = 450
                        }
                    }
                }
            }
        }
    }
}
