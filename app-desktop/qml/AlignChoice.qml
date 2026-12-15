// Left, center or right (Android's AlignChoice): the name, then three joined buttons with the
// usual icons, the chosen one blue.
import QtQuick

Row {
    id: alignChoice
    property string title: ""
    property string chosen: "center"
    signal picked(string id)
    width: parent ? parent.width : 300
    spacing: 12
    Text {
        id: alignName
        anchors.verticalCenter: parent.verticalCenter
        width: Math.max(84, implicitWidth)
        text: alignChoice.title
        font.pixelSize: 16
        color: Theme.c("#141a21")
    }
    Row {
        anchors.verticalCenter: parent.verticalCenter
        spacing: -1
        Repeater {
            model: ["left", "center", "right"]
            Rectangle {
                id: alignButton
                required property string modelData
                required property int index
                readonly property bool on: alignChoice.chosen === modelData
                width: (alignChoice.width - alignName.width - 12 + 2) / 3
                height: 48
                // The ends rounded: a rounded box, squared on its inner side.
                radius: index === 1 ? 0 : 24
                color: on ? Theme.c("#e6edfd") : Theme.c("#ffffff")
                border.color: Theme.c("#7b8791")
                Rectangle {
                    visible: alignButton.index !== 1
                    anchors { top: parent.top; bottom: parent.bottom; topMargin: 1; bottomMargin: 1 }
                    x: alignButton.index === 0 ? parent.width / 2 : 0
                    width: parent.width / 2 - (alignButton.index === 0 ? 1 : 0)
                    color: parent.color
                    Rectangle { anchors.top: parent.top; anchors.topMargin: -1; width: parent.width; height: 1; color: Theme.c("#7b8791") }
                    Rectangle { anchors.bottom: parent.bottom; anchors.bottomMargin: -1; width: parent.width; height: 1; color: Theme.c("#7b8791") }
                    Rectangle {
                        visible: alignButton.index === 0
                        anchors { right: parent.right; rightMargin: -1; top: parent.top; bottom: parent.bottom; topMargin: -1; bottomMargin: -1 }
                        width: 1
                        color: Theme.c("#7b8791")
                    }
                }
                Canvas {
                    anchors.centerIn: parent
                    width: 24; height: 20
                    readonly property color ink: alignButton.on ? Theme.keep("#1a43b8") : Theme.c("#141a21")
                    onInkChanged: requestPaint()
                    onPaint: {
                        const c = getContext("2d")
                        c.reset()
                        c.strokeStyle = ink
                        c.lineWidth = 2.5
                        c.lineCap = "round"
                        c.beginPath()
                        // Lines long, short, long, short, set to the side (or the middle).
                        const lines = [22, 14, 22, 14]
                        lines.forEach((w, i) => {
                            const x0 = alignButton.modelData === "left" ? 1
                                     : alignButton.modelData === "right" ? 23 - w : (24 - w) / 2
                            const y = 2 + i * 5.3
                            c.moveTo(x0, y)
                            c.lineTo(x0 + w, y)
                        })
                        c.stroke()
                    }
                }
                TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: alignChoice.picked(alignButton.modelData) }
            }
        }
    }
}
