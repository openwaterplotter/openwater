// The navigation rail (docs/09 §9.3): the app's places, always one tap away. A column
// down the left in landscape, a bar along the bottom in portrait (as Material does), so the
// 800×480 screen keeps its height for the chart.
import QtQuick

Rectangle {
    id: rail

    // The page shown now: "dashboard", "chart", "storage" or "settings".
    required property string page
    property bool vertical: true
    signal selected(string page)
    // Full screen (FR-UI-012): a button after the places, where there is a window to fill the screen
    // (not on the Pi's kiosk, which is the whole screen already).
    property bool fullScreenAvailable: false
    property bool fullScreen: false
    signal fullScreenToggled()

    color: Theme.keep("#1e2a33")

    // The dashboards come first, where the app opens (docs/10 §10.12), then the chart. Getting
    // charts isn't a place of its own (it's rare after the first time): it's in Settings →
    // Charts, and a banner asks when needed. There's no Navigate place either: a route is made
    // and followed on the chart. Storage is where saved routes, markers and tracks are loaded
    // back onto the chart (ADR-0009).
    readonly property var places: [
        { "page": "dashboard", "label": "Dashboard", "icon": "dashboard" },
        { "page": "chart", "label": "Chart", "icon": "map" },
        { "page": "storage", "label": "Storage", "icon": "storage" },
        { "page": "settings", "label": "Settings", "icon": "settings" }
    ]
    // A button is an item with no page.
    readonly property var items: fullScreenAvailable
        ? places.concat([{ "page": "", "label": fullScreen ? "Window" : "Full screen", "icon": fullScreen ? "window" : "fullscreen" }])
        : places

    Grid {
        anchors.fill: parent
        columns: rail.vertical ? 1 : rail.items.length

        Repeater {
            model: rail.items
            Item {
                id: item
                required property var modelData
                readonly property bool current: modelData.page !== "" && rail.page === modelData.page
                width: rail.vertical ? rail.width : rail.width / rail.items.length
                height: rail.vertical ? 72 : rail.height

                // The current page: an orange bar on the inner edge and orange words.
                Rectangle {
                    visible: item.current
                    color: Theme.keep("#ea580c")
                    width: rail.vertical ? 4 : parent.width
                    height: rail.vertical ? parent.height : 4
                }
                Rectangle {
                    anchors.fill: parent
                    anchors.margins: 6
                    radius: 10
                    color: item.current ? Theme.keep("#2c3b47") : "transparent"
                }
                // An icon with a small label under it. A change
                // of colour repaints it (requestPaint).
                readonly property color ink: item.current ? Theme.keep("#ffb27a") : Theme.keep("#d6dde3")
                Column {
                    anchors.centerIn: parent
                    spacing: 4
                    Canvas {
                        id: glyph
                        anchors.horizontalCenter: parent.horizontalCenter
                        width: 30; height: 30
                        onPaint: {
                            const c = getContext("2d")
                            c.reset()
                            c.strokeStyle = item.ink
                            c.fillStyle = item.ink
                            c.lineWidth = 2.5
                            c.lineJoin = "round"
                            c.lineCap = "round"
                            const k = item.modelData.icon
                            if (k === "map") {
                                // A map folded in two places: three panels,
                                // the middle one set back, so the top and bottom edges zigzag.
                                c.beginPath()
                                c.moveTo(4, 6); c.lineTo(11.5, 10); c.lineTo(18.5, 6); c.lineTo(26, 10)
                                c.lineTo(26, 26); c.lineTo(18.5, 22); c.lineTo(11.5, 26); c.lineTo(4, 22)
                                c.closePath()
                                c.moveTo(11.5, 10); c.lineTo(11.5, 26)
                                c.moveTo(18.5, 6); c.lineTo(18.5, 22)
                                c.stroke()
                            } else if (k === "dashboard") {
                                // A gauge: a half circle with marks and a
                                // needle.
                                c.beginPath()
                                c.arc(15, 21, 12, Math.PI, 0)
                                c.stroke()
                                c.lineWidth = 2
                                c.beginPath()
                                for (const a of [180, 225, 270, 315, 360]) {
                                    const r = a * Math.PI / 180
                                    c.moveTo(15 + 8.5 * Math.cos(r), 21 + 8.5 * Math.sin(r))
                                    c.lineTo(15 + 11 * Math.cos(r), 21 + 11 * Math.sin(r))
                                }
                                c.stroke()
                                c.lineWidth = 2.5
                                c.beginPath()
                                c.moveTo(15, 21)
                                c.lineTo(15 + 9 * Math.cos(-0.25 * Math.PI), 21 + 9 * Math.sin(-0.25 * Math.PI))
                                c.stroke()
                                c.beginPath()
                                c.arc(15, 21, 2.5, 0, 2 * Math.PI)
                                c.fill()
                            } else if (k === "storage") {
                                // A box with its lid, and a handle on the front.
                                c.beginPath()
                                c.rect(3, 6, 24, 6)
                                c.moveTo(5, 12); c.lineTo(5, 26); c.lineTo(25, 26); c.lineTo(25, 12)
                                c.moveTo(12, 17); c.lineTo(18, 17)
                                c.stroke()
                            } else if (k === "settings") {
                                // Three sliders.
                                c.beginPath()
                                c.moveTo(4, 8); c.lineTo(26, 8)
                                c.moveTo(4, 15); c.lineTo(26, 15)
                                c.moveTo(4, 22); c.lineTo(26, 22)
                                c.stroke()
                                for (const [x, y] of [[10, 8], [20, 15], [12, 22]]) {
                                    c.beginPath(); c.arc(x, y, 3.5, 0, 2 * Math.PI)
                                    c.fillStyle = Theme.keep("#1e2a33"); c.fill(); c.stroke()
                                }
                            } else {
                                // Corners pointing out (full screen) or in (back to a window).
                                const o = k === "fullscreen"
                                c.beginPath()
                                for (const [x, y, dx, dy] of [[4, 4, 1, 1], [26, 4, -1, 1], [4, 26, 1, -1], [26, 26, -1, -1]]) {
                                    // Out: each corner at the edge, arms along it. In: the corner
                                    // pulled toward the middle, arms pointing at the edge.
                                    const cx = o ? x : x + dx * 8, cy = o ? y : y + dy * 8
                                    const arm = o ? 8 : -8
                                    c.moveTo(cx + dx * arm, cy)
                                    c.lineTo(cx, cy)
                                    c.lineTo(cx, cy + dy * arm)
                                }
                                c.stroke()
                            }
                        }
                        Connections {
                            target: item
                            function onInkChanged() { glyph.requestPaint() }
                        }
                    }
                    Text {
                        anchors.horizontalCenter: parent.horizontalCenter
                        text: item.modelData.label
                        font.pixelSize: 11
                        font.bold: item.current
                        color: item.ink
                    }
                }
                TapHandler {
                    onTapped: item.modelData.page === "" ? rail.fullScreenToggled() : rail.selected(item.modelData.page)
                }
            }
        }
    }
}
