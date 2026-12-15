// A level to set (a percentage's warning, a bar's limit): its title, a slider, and the number in
// a box beside it that can be typed; `edited(v)` with each change, in `unit`s, kept to `step`s.
import QtQuick

Column {
    id: levelField
    property string title: ""
    property string unit: "%"
    property real step: 1
    property real low: 0
    property real high: 100
    property real value: 0
    signal edited(real v)
    spacing: 4
    Text { text: levelField.title; font.pixelSize: 15; color: Theme.c("#5b6670") }
    Item {
        width: parent.width
        height: 44
        Item {
            id: levelTrack
            anchors { left: parent.left; right: levelBox.left; rightMargin: 12; top: parent.top; bottom: parent.bottom }
            readonly property real knobX: (levelField.value - levelField.low) / (levelField.high - levelField.low) * (width - 32)
            function valueAt(px) {
                const f = Math.max(0, Math.min(1, (px - 16) / (width - 32)))
                return Math.round((levelField.low + f * (levelField.high - levelField.low)) / levelField.step) * levelField.step
            }
            Rectangle {
                anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter; leftMargin: 16; rightMargin: 16 }
                height: 6
                radius: 3
                color: Theme.c("#d5dbe0")
                Rectangle { width: levelTrack.knobX; height: parent.height; radius: 3; color: Theme.c("#1e2a33") }
            }
            Rectangle {
                x: levelTrack.knobX
                anchors.verticalCenter: parent.verticalCenter
                width: 32; height: 32; radius: 16
                color: Theme.c("#ffffff")
                border.color: Theme.c("#1e2a33")
                border.width: 2
            }
            DragHandler {
                target: null
                xAxis.enabled: true
                yAxis.enabled: false
                onCentroidChanged: if (active) levelField.edited(levelTrack.valueAt(centroid.position.x))
            }
            TapHandler {
                gesturePolicy: TapHandler.ReleaseWithinBounds
                onTapped: (eventPoint) => levelField.edited(levelTrack.valueAt(eventPoint.position.x))
            }
        }
        Rectangle {
            id: levelBox
            anchors { right: levelUnit.left; rightMargin: 6; verticalCenter: parent.verticalCenter }
            width: levelField.high >= 1000 ? 80 : 64; height: 40
            radius: 8
            color: Theme.c("#ffffff")
            border.color: levelInput.activeFocus ? Theme.keep("#ea580c") : Theme.c("#8c96a0")
            border.width: levelInput.activeFocus ? 2 : 1
            TextInput {
                id: levelInput
                anchors { fill: parent; leftMargin: 8; rightMargin: 8 }
                verticalAlignment: TextInput.AlignVCenter
                horizontalAlignment: TextInput.AlignRight
                font.pixelSize: 17
                color: Theme.c("#1b1f24")
                selectByMouse: true
                inputMethodHints: Qt.ImhDigitsOnly
                validator: IntValidator { bottom: levelField.low; top: levelField.high }
                property string doneText: "Set"
                text: String(Math.round(levelField.value))
                onAccepted: { levelField.edited(Number(text)); focus = false }
                onActiveFocusChanged: {
                    if (activeFocus) selectAll()
                    else text = Qt.binding(() => String(Math.round(levelField.value)))
                }
            }
        }
        Text {
            id: levelUnit
            anchors { right: parent.right; verticalCenter: parent.verticalCenter }
            text: levelField.unit
            font.pixelSize: 15
            color: Theme.c("#5b6670")
        }
    }
}
