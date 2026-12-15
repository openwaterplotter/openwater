// A style's number (Style -> Tiles): a slider, and the number beside it, which can be typed
// (Enter sets it; leaving the field without Enter puts the old one back). The dashboard follows
// a drag as it goes; the style is saved when it's let go (one write, not one a pixel).
import QtQuick

Column {
    id: styleSlider
    required property var page
    // A Style number (`key`), or, with no key, a tile's setup: `moved` says the value.
    property string key: ""
    signal moved(real value)
    function apply(v) { if (key !== "") page.setStyle(key, v); else moved(v) }
    property string title: ""
    property real low: 0
    property real high: 10
    property real value: 0
    // Beside the number: pixels for the tiles' numbers, "%" for the picture's zoom.
    property string unit: "px"
    // As Android's: the name, with the number (to type) on the right; the slider under them,
    // in orange.
    spacing: 2
    Item {
        width: parent.width
        height: 40
        Text {
            anchors { left: parent.left; verticalCenter: parent.verticalCenter }
            text: styleSlider.title
            font.pixelSize: 16
            color: Theme.c("#141a21")
        }
        // The number, to type.
        Rectangle {
            id: numberBox
            anchors { right: unitText.left; rightMargin: 6; verticalCenter: parent.verticalCenter }
            width: 64; height: 40
            radius: 8
            color: Theme.c("#ffffff")
            border.color: numberInput.activeFocus ? Theme.keep("#ea580c") : Theme.c("#8c96a0")
            border.width: numberInput.activeFocus ? 2 : 1
            TextInput {
                id: numberInput
                anchors { fill: parent; leftMargin: 8; rightMargin: 8 }
                verticalAlignment: TextInput.AlignVCenter
                horizontalAlignment: TextInput.AlignRight
                font.pixelSize: 17
                font.bold: true
                color: Theme.c("#141a21")
                selectByMouse: true
                inputMethodHints: Qt.ImhDigitsOnly
                validator: IntValidator { bottom: styleSlider.low; top: styleSlider.high }
                property string doneText: "Set"
                // Shows the value, unless being typed in.
                text: String(Math.round(styleSlider.value))
                onAccepted: {
                    styleSlider.apply(Math.max(styleSlider.low, Math.min(styleSlider.high, Number(text))))
                    focus = false
                }
                onActiveFocusChanged: {
                    if (activeFocus) selectAll()
                    else text = Qt.binding(() => String(Math.round(styleSlider.value)))
                }
            }
        }
        Text {
            id: unitText
            anchors { right: parent.right; verticalCenter: parent.verticalCenter }
            text: styleSlider.unit
            font.pixelSize: 15
            color: Theme.c("#5b6670")
        }
    }
    Item {
        id: track
        width: parent.width
        height: 40
        readonly property real knobX: (styleSlider.value - styleSlider.low) / (styleSlider.high - styleSlider.low) * (width - 20)
        function valueAt(px) {
            const f = Math.max(0, Math.min(1, (px - 10) / (width - 20)))
            return Math.round(styleSlider.low + f * (styleSlider.high - styleSlider.low))
        }
        Rectangle {
            anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter; leftMargin: 10; rightMargin: 10 }
            height: 6
            radius: 3
            color: Theme.c("#dfe4e8")
            Rectangle { width: track.knobX; height: parent.height; radius: 3; color: Theme.keep("#ea580c") }
        }
        Rectangle {
            x: track.knobX
            anchors.verticalCenter: parent.verticalCenter
            width: 20; height: 20; radius: 10
            color: Theme.keep("#ea580c")
        }
        DragHandler {
            target: null
            xAxis.enabled: true
            yAxis.enabled: false
            onActiveChanged: {
                if (active) return
                const d = page.styleDragged
                page.styleDragged = null
                if (d && d.key === styleSlider.key) page.setStyle(d.key, d.value)
            }
            onCentroidChanged: {
                if (!active) return
                if (styleSlider.key === "") styleSlider.moved(track.valueAt(centroid.position.x))
                else page.styleDragged = { "key": styleSlider.key, "value": track.valueAt(centroid.position.x) }
            }
        }
        TapHandler {
            gesturePolicy: TapHandler.ReleaseWithinBounds
            onTapped: (eventPoint) => styleSlider.apply(track.valueAt(eventPoint.position.x))
        }
    }
}
