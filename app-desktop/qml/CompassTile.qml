// The wind on a compass (look A of the mock-ups): a compass card turned so the
// bow is up, the heading in a box over it, the apparent (orange, A) and true (blue, T) winds on
// the ring where they come from, red and green arcs for the angles too close to the wind to
// sail, the route point headed for and the course over ground; both wind speeds below. A look of
// the wind tile ("compass"). With no heading, the course over ground turns the card (and says
// so); with neither, north is up.
//
// Drawn from items turned about the dial's centre, as GaugeTile: a new heading changes one
// binding and the scene graph turns the card.
import QtQuick
import QtQuick.Shapes

Rectangle {
    id: tile
    property string name: ""
    property string palette: "day"
    property string layout: "standard"
    property string labelAlign: "center"
    // Degrees true (NaN: none): the heading, or the course over ground standing in for it.
    property real heading: NaN
    property bool headingIsCourse: false
    // Off the bow, degrees, starboard positive (NaN: none), and the speeds as written.
    property real apparentAngle: NaN
    property string apparentSpeed: "--"
    property real trueAngle: NaN
    property string trueSpeed: "--"
    // Degrees true (NaN: none): the course over ground, and the route point headed for (its
    // number on the chart, 1-based; 0: none).
    property real course: NaN
    property real routeBearing: NaN
    property int routeNumber: 0
    // Room kept free at the right of the bottom line, for the mark in the tile's corner.
    property real markRoom: 0
    // The true wind is over the ground.
    property bool overGround: false
    property bool stale: false
    // The dashboard's size for tiles' names (0: from the tile's height).
    property real labelSize: 0

    readonly property bool far: layout === "far"
    function c(day) { return Theme.at(day, palette, false) }
    function k(day) { return Theme.at(day, palette, true) }
    readonly property real margin: 8 + border.width
    color: c("#ffffff")
    border.color: c("#d5dbe0")

    readonly property bool hasHeading: !isNaN(heading)
    // Turned by the heading: anything in degrees true, drawn relative to the bow.
    function rel(deg) { return hasHeading ? deg - heading : deg }
    readonly property color ink: stale ? c("#9aa3ab") : c("#1b1f24")
    readonly property color orange: stale ? c("#9aa3ab") : k("#ea580c")
    readonly property color blue: stale ? c("#9aa3ab") : k("#1d4ed8")

    Text {
        id: nameText
        x: tile.margin
        y: tile.margin
        width: parent.width - 2 * tile.margin
        horizontalAlignment: tile.labelAlign === "left" ? Text.AlignLeft
                           : tile.labelAlign === "right" ? Text.AlignRight : Text.AlignHCenter
        elide: Text.ElideRight
        textFormat: Text.PlainText
        text: tile.name
        font.pixelSize: tile.labelSize > 0 ? tile.labelSize
                        : tile.far ? Math.max(16, Math.min(40, tile.height * 0.08)) : Math.max(13, Math.min(20, tile.height * 0.06))
        font.bold: true
        color: tile.c("#1b1f24")
    }

    // The heading, in a dark box over the lubber line.
    Rectangle {
        id: headingBox
        anchors.horizontalCenter: parent.horizontalCenter
        y: nameText.y + nameText.height + 4
        height: Math.max(24, Math.min(56, tile.height * 0.1))
        width: headingRow.implicitWidth + height * 0.6
        radius: 6
        color: tile.stale ? tile.c("#9aa3ab") : tile.c("#1b1f24")
        Row {
            id: headingRow
            anchors.centerIn: parent
            spacing: 6
            Text {
                visible: tile.headingIsCourse && tile.hasHeading
                anchors.baseline: headingText.baseline
                text: "COG"
                font.pixelSize: headingText.font.pixelSize * 0.45
                color: tile.c("#ffffff")
            }
            Text {
                id: headingText
                text: tile.hasHeading ? String(Math.round(((tile.heading % 360) + 360) % 360)).padStart(3, "0") + "°" : "--"
                font.pixelSize: headingBox.height * 0.62
                font.bold: true
                color: tile.c("#ffffff")
            }
        }
    }

    // Both wind speeds under the dial: apparent left, true right.
    Item {
        id: speeds
        x: tile.margin
        width: parent.width - 2 * tile.margin
        height: Math.max(22, Math.min(48, tile.height * 0.09))
        y: parent.height - tile.margin - height
        Text {
            anchors { left: parent.left; baseline: parent.bottom; baselineOffset: -parent.height * 0.22 }
            textFormat: Text.StyledText
            text: "<b>" + tile.apparentSpeed + "</b> " + (tile.width > 260 ? "apparent" : "A")
            font.pixelSize: speeds.height * 0.62
            color: tile.orange
        }
        Text {
            id: trueText
            anchors { right: parent.right; rightMargin: tile.markRoom; baseline: parent.bottom; baselineOffset: -parent.height * 0.22 }
            textFormat: Text.StyledText
            text: "<b>" + tile.trueSpeed + "</b> " + (tile.width > 260 ? (tile.overGround ? "over ground" : "true")
                                                                        : tile.overGround ? "T ground" : "T")
            font.pixelSize: speeds.height * 0.62
            color: tile.blue
        }
    }

    Item {
        id: room
        x: tile.margin
        y: headingBox.y + headingBox.height
        width: parent.width - 2 * tile.margin
        height: speeds.y - y - 2
        // The ring's radius: the wind marks reach a little outside it.
        readonly property real r: Math.max(20, Math.min(width, height) / 2 / 1.08)
        readonly property real cx: width / 2
        readonly property real cy: height / 2

        Rectangle {
            x: room.cx - room.r; y: room.cy - room.r
            width: 2 * room.r; height: width; radius: room.r
            color: tile.c("#f6f8fa")
            border.color: tile.c("#d5dbe0")
        }
        // The angles too close to the wind to sail: red to port, green to starboard. They stay
        // with the bow.
        Repeater {
            model: [{ "from": -60, "c": "#dc2626" }, { "from": 25, "c": "#16a34a" }]
            Shape {
                required property var modelData
                anchors.fill: parent
                preferredRendererType: Shape.CurveRenderer
                ShapePath {
                    strokeColor: tile.k(modelData.c)
                    strokeWidth: room.r * 0.07
                    fillColor: "transparent"
                    capStyle: ShapePath.FlatCap
                    PathAngleArc {
                        centerX: room.cx; centerY: room.cy
                        radiusX: room.r * 0.84; radiusY: room.r * 0.84
                        startAngle: modelData.from - 90; sweepAngle: 35
                    }
                }
            }
        }
        // The card: ticks every 5° (long every 30°), N E S W and the degrees between, written in
        // full (a ship's compass's "3" for 030° reads as a missing 0), turned so
        // the heading is at the top.
        Item {
            x: room.cx; y: room.cy
            rotation: tile.hasHeading ? -tile.heading : 0
            Behavior on rotation { RotationAnimation { duration: 300; direction: RotationAnimation.Shortest } }
            Repeater {
                model: 72
                Item {
                    required property int index
                    readonly property bool major: index % 6 === 0
                    rotation: index * 5
                    Rectangle {
                        width: parent.major ? Math.max(2, room.r * 0.018) : Math.max(1, room.r * 0.009)
                        height: parent.major ? room.r * 0.11 : room.r * 0.06
                        x: -width / 2
                        y: -room.r * 0.97
                        antialiasing: true
                        color: parent.major ? tile.ink : tile.c("#5b6670")
                    }
                }
            }
            Repeater {
                model: ["N", "30", "60", "E", "120", "150", "S", "210", "240", "W", "300", "330"]
                Item {
                    required property string modelData
                    required property int index
                    rotation: index * 30
                    Text {
                        x: -width / 2
                        y: -room.r * 0.76 - height / 2
                        text: modelData
                        font.pixelSize: Math.max(8, room.r * (index % 3 === 0 ? 0.12 : 0.085))
                        font.bold: index % 3 === 0
                        color: index === 0 ? tile.k("#b42318") : tile.ink
                    }
                }
            }
        }
        // The lubber line: where the bow points.
        Shape {
            preferredRendererType: Shape.CurveRenderer
            ShapePath {
                strokeColor: "transparent"
                fillColor: tile.ink
                startX: room.cx - room.r * 0.06; startY: room.cy - room.r * 0.99
                PathLine { x: room.cx + room.r * 0.06; y: room.cy - room.r * 0.99 }
                PathLine { x: room.cx; y: room.cy - room.r * 0.87 }
                PathLine { x: room.cx - room.r * 0.06; y: room.cy - room.r * 0.99 }
            }
        }
        // The course over ground: dashed, from the boat (not when it stands in for the heading).
        Item {
            visible: !isNaN(tile.course) && !tile.headingIsCourse
            x: room.cx; y: room.cy
            rotation: tile.rel(tile.course)
            Repeater {
                model: 6
                Rectangle {
                    required property int index
                    width: 2; height: room.r * 0.06
                    x: -1; y: -room.r * (0.12 + index * 0.1) - height
                    color: tile.ink
                }
            }
        }
        // The route point headed for: a line to its numbered circle, as on the chart.
        Item {
            visible: !isNaN(tile.routeBearing) && tile.routeNumber > 0
            x: room.cx; y: room.cy
            rotation: tile.rel(tile.routeBearing)
            Rectangle {
                width: Math.max(2, room.r * 0.02); height: room.r * 0.55
                x: -width / 2; y: -room.r * 0.55
                color: tile.blue
            }
            Rectangle {
                id: routeDot
                width: room.r * 0.16; height: width; radius: width / 2
                x: -width / 2; y: -room.r * 0.6 - height / 2
                color: tile.blue
                Text {
                    anchors.centerIn: parent
                    // Upright whatever way the line points.
                    rotation: -parent.parent.rotation
                    text: String(tile.routeNumber)
                    font.pixelSize: routeDot.height * 0.6
                    font.bold: true
                    color: tile.c("#ffffff")
                }
            }
        }
        // The boat, bow up.
        Shape {
            preferredRendererType: Shape.CurveRenderer
            readonly property real u: room.r
            ShapePath {
                strokeColor: tile.ink
                strokeWidth: Math.max(1.5, room.r * 0.015)
                fillColor: tile.c("#ffffff")
                startX: room.cx; startY: room.cy - room.r * 0.33
                PathCubic {
                    x: room.cx + room.r * 0.09; y: room.cy + room.r * 0.31
                    control1X: room.cx + room.r * 0.11; control1Y: room.cy - room.r * 0.21
                    control2X: room.cx + room.r * 0.13; control2Y: room.cy + room.r * 0.05
                }
                PathLine { x: room.cx - room.r * 0.09; y: room.cy + room.r * 0.31 }
                PathCubic {
                    x: room.cx; y: room.cy - room.r * 0.33
                    control1X: room.cx - room.r * 0.13; control1Y: room.cy + room.r * 0.05
                    control2X: room.cx - room.r * 0.11; control2Y: room.cy - room.r * 0.21
                }
            }
        }
        // The winds, on the ring where they come from: true under apparent.
        Repeater {
            model: [{ "a": tile.trueAngle, "c": tile.blue, "t": "T" }, { "a": tile.apparentAngle, "c": tile.orange, "t": "A" }]
            Item {
                required property var modelData
                visible: !isNaN(modelData.a)
                x: room.cx; y: room.cy
                rotation: isNaN(modelData.a) ? 0 : modelData.a
                Behavior on rotation { RotationAnimation { duration: 300; direction: RotationAnimation.Shortest } }
                Shape {
                    preferredRendererType: Shape.CurveRenderer
                    ShapePath {
                        strokeColor: tile.c("#ffffff")
                        strokeWidth: 1
                        fillColor: modelData.c
                        startX: 0; startY: -room.r * 0.88
                        PathLine { x: -room.r * 0.09; y: -room.r * 1.07 }
                        PathLine { x: room.r * 0.09; y: -room.r * 1.07 }
                        PathLine { x: 0; y: -room.r * 0.88 }
                    }
                }
                Text {
                    x: -width / 2; y: -room.r * 1.02 - height / 2
                    text: modelData.t
                    font.pixelSize: Math.max(8, room.r * 0.08)
                    font.bold: true
                    color: tile.c("#ffffff")
                }
            }
        }
    }
}
