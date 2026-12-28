// A number as a needle on a scale: a half circle ("half") or most of a circle ("dial", 270°, open
// at the bottom where the number sits). The scale's ends and its colored bands are the tile's own,
// set up with it, in the user's units; the needle stops at the ends for a value beyond them. The
// lowest and highest since a reset can be marked on the scale (small triangles) and written under
// the number.
//
// Drawn with Shapes and rotated Rectangles rather than a Canvas, so nothing is painted again
// by hand: the needle's `rotation` changes, and the scene graph moves it.
import QtQuick
import QtQuick.Shapes

Rectangle {
    id: tile
    property string name: ""
    property string palette: "day"
    property string layout: "standard"
    property string labelAlign: "center"
    property string shape: "half"
    // In the user's units: the value (NaN: none), the scale's ends, the bands ([{c, lo, hi}], c
    // "green", "yellow" or "red"), the lowest and highest (NaN: not shown).
    property real value: NaN
    property real lo: 0
    property real hi: 100
    property var bands: []
    property real low: NaN
    property real high: NaN
    // The value as written ("12.6", "--") and its unit; the lowest and highest as a line.
    property string valueText: "--"
    property string unit: ""
    // The lowest and highest as a line, longest form first: the first that fits is shown.
    property var rangeTexts: []
    function fitting(forms, fm, room) {
        for (let i = 0; i < forms.length; i++)
            if (fm.advanceWidth(forms[i]) <= room) return forms[i]
        return forms.length ? forms[forms.length - 1] : ""
    }
    // Room kept free at the right of the bottom line, for the mark in the tile's corner.
    property real markRoom: 0
    property bool stale: false
    // The dashboard's size for tiles' names (0: from the tile's height).
    property real labelSize: 0

    readonly property bool far: layout === "far"
    readonly property bool dial: shape === "dial"
    function c(day) { return Theme.at(day, palette, false) }
    function k(day) { return Theme.at(day, palette, true) }
    readonly property real margin: 8 + border.width
    color: c("#ffffff")
    border.color: c("#d5dbe0")

    // The scale's sweep, in degrees clockwise from east (a Shape's and Item's rotation sense).
    // A dial leaves a quarter open at the bottom, so the number has room.
    readonly property real startDeg: dial ? 135 : 180
    readonly property real sweepDeg: dial ? 270 : 180
    readonly property real span: Math.max(1e-9, hi - lo)
    function degOf(v) { return startDeg + sweepDeg * Math.max(0, Math.min(1, (v - lo) / span)) }
    readonly property color ink: stale ? c("#9aa3ab") : c("#1b1f24")
    readonly property var bandColours: ({ "green": k("#16a34a"), "yellow": k("#eab308"), "red": k("#dc2626") })

    // About five labeled steps across the scale: 1, 2 or 5 times a power of ten.
    readonly property real step: {
        const raw = span / 5
        const p = Math.pow(10, Math.floor(Math.log(raw) / Math.LN10))
        const m = raw / p
        return (m < 1.5 ? 1 : m < 3.5 ? 2 : m < 7.5 ? 5 : 10) * p
    }
    readonly property var majors: {
        const out = []
        const first = Math.ceil(lo / step - 1e-9) * step
        for (let v = first; v <= hi + step * 1e-6 && out.length < 12; v += step) out.push(Math.round(v / step) * step)
        return out
    }
    readonly property var minors: {
        const out = []
        const s = step / 2
        const first = Math.ceil(lo / s - 1e-9) * s
        for (let v = first; v <= hi + s * 1e-6 && out.length < 24; v += s)
            if (Math.abs(v / step - Math.round(v / step)) > 0.01) out.push(v)
        return out
    }
    function label(v) {
        const a = Math.abs(v)
        return a >= 10000 ? (v / 1000).toFixed(0) + "k" : String(Math.round(v * 1000) / 1000)
    }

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
                        : tile.far ? Math.max(16, Math.min(40, tile.height * 0.12)) : Math.max(13, Math.min(20, tile.height * 0.08))
        font.bold: true
        color: tile.c("#1b1f24")
    }

    // The dial's room: under the name, above the lowest-and-highest line.
    Item {
        id: room
        x: tile.margin
        y: nameText.y + nameText.height + 2
        width: parent.width - 2 * tile.margin
        height: parent.height - y - tile.margin - (rangeLine.visible ? rangeLine.height + 2 : 0)
        // The circle's radius and centre: a half circle sits on its centre with the number below
        // it; a dial reaches r above its centre and, with the number in its open bottom, 0.9 r
        // below.
        readonly property real numberH: tile.dial ? 0 : Math.max(18, height * 0.24)
        readonly property real r: Math.max(12, tile.dial ? Math.min(width / 2, height / 1.9) - 2
                                                        : Math.min(width / 2, height - numberH) - 2)
        readonly property real cx: width / 2
        readonly property real cy: tile.dial ? (height - 1.9 * r) / 2 + r : (height - r - numberH) / 2 + r
        readonly property real stroke: Math.max(4, r * 0.1)
        readonly property real fontSize: Math.max(9, Math.min(18, r * 0.14))

        Shape {
            anchors.fill: parent
            preferredRendererType: Shape.CurveRenderer
            // The track.
            ShapePath {
                strokeColor: tile.c("#d5dbe0")
                strokeWidth: room.stroke
                fillColor: "transparent"
                capStyle: ShapePath.FlatCap
                PathAngleArc {
                    centerX: room.cx; centerY: room.cy
                    radiusX: room.r - room.stroke / 2; radiusY: room.r - room.stroke / 2
                    startAngle: tile.startDeg; sweepAngle: tile.sweepDeg
                }
            }
        }
        // The bands, over the track.
        Repeater {
            model: tile.bands
            Shape {
                required property var modelData
                readonly property real a: tile.degOf(Math.min(modelData.lo, modelData.hi))
                readonly property real b: tile.degOf(Math.max(modelData.lo, modelData.hi))
                visible: b > a
                anchors.fill: parent
                preferredRendererType: Shape.CurveRenderer
                ShapePath {
                    strokeColor: tile.bandColours[modelData.c] || tile.c("#8c96a0")
                    strokeWidth: room.stroke
                    fillColor: "transparent"
                    capStyle: ShapePath.FlatCap
                    PathAngleArc {
                        centerX: room.cx; centerY: room.cy
                        radiusX: room.r - room.stroke / 2; radiusY: room.r - room.stroke / 2
                        startAngle: a; sweepAngle: b - a
                    }
                }
            }
        }
        // Ticks: long at each labeled step, short between, inside the track.
        Repeater {
            model: tile.majors.concat(tile.minors)
            Item {
                id: tick
                required property var modelData
                required property int index
                readonly property bool major: index < tile.majors.length
                x: room.cx; y: room.cy
                rotation: tile.degOf(modelData)
                Rectangle {
                    width: tick.major ? room.stroke * 1.4 : room.stroke * 0.8
                    height: tick.major ? 2 : 1.5
                    x: room.r - room.stroke - 2 - width
                    y: -height / 2
                    antialiasing: true
                    color: tile.c("#5b6670")
                }
            }
        }
        Repeater {
            model: tile.majors
            Text {
                required property var modelData
                readonly property real rad: tile.degOf(modelData) * Math.PI / 180
                readonly property real at: room.r - room.stroke * 2.6 - 4 - font.pixelSize * 0.6
                x: room.cx + at * Math.cos(rad) - width / 2
                y: room.cy + at * Math.sin(rad) - height / 2
                text: tile.label(modelData)
                font.pixelSize: room.fontSize
                color: tile.c("#5b6670")
            }
        }
        // The lowest and highest: small triangles outside the track, pointing in.
        Repeater {
            model: [tile.low, tile.high]
            Item {
                required property var modelData
                visible: !isNaN(modelData)
                x: room.cx; y: room.cy
                rotation: tile.degOf(modelData)
                Shape {
                    x: room.r - 1
                    preferredRendererType: Shape.CurveRenderer
                    ShapePath {
                        strokeColor: "transparent"
                        fillColor: tile.k("#ea580c")
                        startX: 0; startY: 0
                        PathLine { x: room.stroke * 1.1; y: -room.stroke * 0.7 }
                        PathLine { x: room.stroke * 1.1; y: room.stroke * 0.7 }
                        PathLine { x: 0; y: 0 }
                    }
                }
            }
        }
        // The needle, from just behind the centre to the track, and its hub.
        Item {
            visible: !isNaN(tile.value)
            x: room.cx; y: room.cy
            rotation: tile.degOf(isNaN(tile.value) ? tile.lo : tile.value)
            Behavior on rotation { NumberAnimation { duration: 250; easing.type: Easing.OutCubic } }
            Rectangle {
                x: -room.r * 0.12
                y: -Math.max(1.5, room.r * 0.02)
                width: room.r * 0.12 + room.r - room.stroke * 0.5
                height: Math.max(3, room.r * 0.04)
                radius: height / 2
                antialiasing: true
                color: tile.stale ? tile.c("#9aa3ab") : tile.k("#ea580c")
            }
        }
        Rectangle {
            visible: !isNaN(tile.value)
            width: Math.max(8, room.r * 0.12); height: width; radius: width / 2
            x: room.cx - width / 2; y: room.cy - height / 2
            color: tile.c("#1e2a33")
        }
        // The number: below the centre of a half circle, in the open bottom of a dial.
        Row {
            id: numberRow
            // Under the hub, clear of the end labels (a dial) or below the scale (a half circle);
            // made smaller to fit across.
            readonly property real size: tile.dial ? room.r * 0.3 : room.numberH * 0.72
            readonly property real room_w: tile.dial ? room.r * 1.3 : room.r * 1.7
            anchors.horizontalCenter: parent.horizontalCenter
            y: tile.dial ? room.cy + room.r * 0.74 - number.height / 2 : room.cy + room.stroke * 0.2
            spacing: 4
            scale: Math.min(1, room_w / Math.max(1, implicitWidth))
            transformOrigin: Item.Top
            Text {
                id: number
                text: tile.valueText
                font.pixelSize: Math.max(12, numberRow.size)
                font.bold: true
                color: tile.ink
            }
            Text {
                anchors.baseline: number.baseline
                text: tile.unit
                font.pixelSize: Math.max(10, number.font.pixelSize * 0.4)
                color: tile.c("#5b6670")
            }
        }
    }
    Text {
        id: rangeLine
        visible: tile.rangeTexts.length > 0 || tile.stale
        anchors { horizontalCenter: parent.horizontalCenter; bottom: parent.bottom; bottomMargin: tile.margin }
        width: parent.width - 2 * tile.margin - 2 * tile.markRoom
        horizontalAlignment: Text.AlignHCenter
        elide: Text.ElideRight
        text: tile.stale ? "Not updating" : tile.fitting(tile.rangeTexts, rangeMetrics, width)
        FontMetrics { id: rangeMetrics; font: rangeLine.font }
        font.pixelSize: Math.max(11, Math.min(16, tile.height * 0.07))
        color: tile.stale ? tile.c("#9a3412") : tile.c("#5b6670")
    }
}
