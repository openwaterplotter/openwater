// Moving the anchor: what the captain sees from the deck looking along the
// chain, not a bird's-eye diagram. A round sight: sky, water and the horizon, a compass tape on the
// horizon (the bearing looked along, N where it is), a crosshair where the anchor was thought to
// be, and the anchor on the water as moved so far: to the left or right of the crosshair, larger
// when brought closer, smaller when sent farther. Buttons round it move it a step (`nudge`, with
// the direction from the line of sight: 0 farther, 180 closer, 270 left, 90 right). The dialog
// round it (DashboardPage) holds the moved anchor until Save.
import QtQuick

Item {
    id: sight
    // The line of sight, degrees true: from the boat to the anchor as it was when opened.
    property real bearing: 0
    // The anchor as moved, from the boat: [to the right, ahead along the sight] in metres; and as
    // it was.
    property var at: [0, 0]
    property var from: [0, 0]

    signal nudge(real direction)

    readonly property real buttonSize: 52
    readonly property real lateral: at[0] - from[0]
    readonly property real ahead: Math.max(1, at[1])
    readonly property real aheadFrom: Math.max(1, from[1])

    // The sight itself, between the buttons.
    Item {
        id: scope
        width: Math.min(sight.width - 2 * (sight.buttonSize + 8), sight.height - 2 * (sight.buttonSize + 8))
        height: width
        anchors.centerIn: parent
        Canvas {
            anchors.fill: parent
            readonly property string paintKey: [width, sight.bearing, sight.lateral, sight.ahead, sight.aheadFrom, Theme.palette].join("|")
            onPaintKeyChanged: requestPaint()
            onPaint: {
                const g = getContext("2d")
                g.reset()
                const R = width / 2, cx = R, cy = R
                const horizon = height * 0.36
                g.save()
                g.beginPath()
                g.arc(cx, cy, R - 1, 0, 2 * Math.PI)
                g.clip()
                // Sky and water.
                g.fillStyle = Theme.c("#dce8f3")
                g.fillRect(0, 0, width, horizon)
                const water = g.createLinearGradient(0, horizon, 0, height)
                water.addColorStop(0, Theme.c("#9dbad4"))
                water.addColorStop(1, Theme.c("#5f8db5"))
                g.fillStyle = water
                g.fillRect(0, horizon, width, height - horizon)
                g.strokeStyle = Theme.c("#41607c")
                g.lineWidth = 1.5
                g.beginPath(); g.moveTo(0, horizon); g.lineTo(width, horizon); g.stroke()
                // The compass tape along the horizon: 60 degrees across.
                const half = 30
                const xOf = (b) => cx + b / half * R * 0.92
                g.fillStyle = Theme.c("#1b1f24")
                g.strokeStyle = Theme.c("#1b1f24")
                g.textAlign = "center"
                for (let d = -half; d <= half; d++) {
                    const b = ((Math.round(sight.bearing) + d) % 360 + 360) % 360
                    if (b % 5 !== 0) continue
                    const x = xOf(d + Math.round(sight.bearing) - sight.bearing)
                    const big = b % 10 === 0
                    g.lineWidth = b % 90 === 0 ? 2 : 1
                    g.beginPath(); g.moveTo(x, horizon); g.lineTo(x, horizon - (big ? 9 : 5)); g.stroke()
                    const letter = { 0: "N", 90: "E", 180: "S", 270: "W" }[b]
                    // Not a label the rim would cut.
                    if ((letter || b % 30 === 0) && Math.abs(x - cx) < R * 0.78) {
                        g.font = (letter ? "bold 15px" : "12px") + " sans-serif"
                        g.fillText(letter || String(b), x, horizon - 13)
                    }
                }
                // The line of sight: a crosshair where the anchor was.
                const baseY = height * 0.66
                g.strokeStyle = Theme.c("#ffffff")
                g.globalAlpha = 0.75
                g.lineWidth = 1
                g.setLineDash([4, 4])
                g.beginPath(); g.moveTo(cx, horizon + 4); g.lineTo(cx, height); g.stroke()
                g.beginPath(); g.moveTo(cx - 22, baseY); g.lineTo(cx + 22, baseY); g.stroke()
                g.setLineDash([])
                g.globalAlpha = 1
                // The anchor as moved: across by how far left or right (the view as wide as twice
                // that, at least 8 m either side), up towards the horizon as it goes farther, and
                // sized by how near it is (as things are seen).
                const span = Math.max(8, Math.abs(sight.lateral) * 1.3)
                const near = Math.max(0.5, Math.min(2, sight.aheadFrom / sight.ahead))
                const x = cx + sight.lateral / span * R * 0.8
                const y = horizon + (baseY - horizon) * Math.pow(near, 0.8)
                // A ring of ripples where the chain goes in, flattened as water is seen from a deck.
                g.strokeStyle = Theme.c("#ffffff")
                g.lineWidth = 1.5
                g.beginPath()
                g.ellipse(x - 20 * near, y + 8 * near, 40 * near, 10 * near)
                g.stroke()
                g.save()
                g.translate(x, y)
                g.scale(1.4 * near, 1.4 * near)
                g.strokeStyle = Theme.c("#1b1f24")
                g.lineWidth = 2.2
                g.lineCap = "round"
                g.beginPath(); g.arc(0, -8, 2.6, 0, 2 * Math.PI); g.stroke()
                g.beginPath(); g.moveTo(0, -5.4); g.lineTo(0, 11); g.stroke()
                g.beginPath(); g.moveTo(-5, -2); g.lineTo(5, -2); g.stroke()
                g.beginPath(); g.arc(0, 2, 9, 0.2 * Math.PI, 0.8 * Math.PI); g.stroke()
                g.beginPath(); g.moveTo(-9, 3); g.lineTo(-7.3, 6.8); g.stroke()
                g.beginPath(); g.moveTo(9, 3); g.lineTo(7.3, 6.8); g.stroke()
                g.restore()
                g.restore()
                // The sight's rim.
                g.strokeStyle = Theme.c("#1e2a33")
                g.lineWidth = 3
                g.beginPath(); g.arc(cx, cy, R - 1.5, 0, 2 * Math.PI); g.stroke()
            }
        }
    }

    // Farther above, closer below, left and right at the sides: each a chevron with its word.
    Repeater {
        model: [{ "dir": 0, "text": "Farther" }, { "dir": 90, "text": "Right" }, { "dir": 180, "text": "Closer" }, { "dir": 270, "text": "Left" }]
        Item {
            id: arrowSpot
            required property var modelData
            readonly property bool side: modelData.dir === 90 || modelData.dir === 270
            width: sight.buttonSize
            height: sight.buttonSize + 18
            x: modelData.dir === 90 ? scope.x + scope.width + 8 : modelData.dir === 270 ? scope.x - width - 8 : (sight.width - width) / 2
            y: modelData.dir === 0 ? scope.y - height - 2 : modelData.dir === 180 ? scope.y + scope.height + 2 : (sight.height - height) / 2
            Rectangle {
                id: arrowButton
                y: arrowSpot.modelData.dir === 180 ? 0 : parent.height - height
                width: sight.buttonSize; height: sight.buttonSize
                radius: width / 2
                color: Theme.c("#f1f4f6")
                border.color: Theme.c("#8c96a0")
                Canvas {
                    anchors.fill: parent
                    rotation: arrowSpot.modelData.dir
                    onPaint: {
                        const g = getContext("2d")
                        g.reset()
                        g.strokeStyle = Theme.c("#1b1f24")
                        g.lineWidth = 3
                        g.lineCap = "round"
                        g.lineJoin = "round"
                        g.beginPath()
                        g.moveTo(width / 2 - 9, height / 2 + 5); g.lineTo(width / 2, height / 2 - 5); g.lineTo(width / 2 + 9, height / 2 + 5)
                        g.stroke()
                    }
                }
            }
            Text {
                anchors.horizontalCenter: parent.horizontalCenter
                y: parent.modelData.dir === 180 ? arrowButton.height + 1 : 0
                text: parent.modelData.text
                font.pixelSize: 13
                color: Theme.c("#5b6670")
            }
            TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: sight.nudge(parent.modelData.dir) }
        }
    }
}
