// A number tile (docs/10 §10.5, §10.12): one of the boat's values with its name and unit, in the
// user's units. Larger tiles show it larger. A value not sent (yet) shows "--"; one that has
// stopped updating is grayed and says so, never shown as if it were live.
//
// Its dashboard's style sets its colors (`palette`: dusk's for a dark
// dashboard in the day) and its layout: "standard", or "far" for reading across a cockpit or on
// a mast (a larger name). The name sits at the top and the number fills the room under it, as
// on a racing display, so a big tile shows a big number.
import QtQuick
import QtQuick.Shapes

Rectangle {
    id: tile
    // The value, from the core's boatValues (undefined: the boat doesn't send it).
    property var value
    // The path it's set to, for its name before the value has come.
    property string path: ""
    // {text, unit} for the value, from the page (the user's units).
    property var shown: ({ "text": "--", "unit": "" })
    property string name: ""
    property string palette: "day"
    property string layout: "standard"
    // Where the label and the value each sit across the tile: "left", "center" or "right",
    // each set on its own.
    property string labelAlign: "center"
    property string valueAlign: "center"
    // A percentage's level (0 to 1; -1: a plain number, no bar) and the limit it was set up with:
    // "below" or "above" a level in percent. Beyond it, the bar and number are highlighted and the
    // tile says Low or High: a mark on the tile, never an alarm (docs/10 §10.5).
    property real fraction: -1
    property string limitSide: ""
    property real limitLevel: 0
    // How a percentage looks: "none" (the number alone), "bar" or "ring" (a
    // circle).
    property string shape: "bar"
    // The lowest and highest since a reset as a line ("Min 3.2 · Max 7.8 ft"), longest form
    // first: the first that fits is shown.
    property var rangeTexts: []
    function fitting(forms, fm, room) {
        for (let i = 0; i < forms.length; i++)
            if (fm.advanceWidth(forms[i]) <= room) return forms[i]
        return forms.length ? forms[forms.length - 1] : ""
    }
    // Room kept free at the right of the bottom line, for the mark in the tile's corner.
    property real markRoom: 0
    readonly property bool hasLevel: fraction >= 0
    readonly property bool hasBar: hasLevel && shape === "bar"
    readonly property bool hasRing: hasLevel && shape === "ring"
    readonly property bool beyond: hasLevel && limitSide !== ""
        && (limitSide === "below" ? fraction * 100 < limitLevel : fraction * 100 > limitLevel)

    readonly property bool far: layout === "far"
    readonly property bool stale: !!value && value.stale
    function c(day) { return Theme.at(day, palette, false) }
    // The space kept clear inside the tile's edges, inside its border.
    readonly property real margin: 8 + border.width

    color: c("#ffffff")
    border.color: c("#d5dbe0")

    function lineX(align, w, blockWidth) {
        return align === "left" ? 0 : align === "right" ? blockWidth - w : (blockWidth - w) / 2
    }

    // The name across the top, the same size on every tile of the dashboard (`labelSize`, from
    // its cells), cut short with "…" rather than shrunk: the user can shorten it. The number
    // fills the room under it, up to a limit, centered there; a line at the
    // bottom for the lowest and highest, a level's Low or High, or Not updating.
    property real labelSize: 0
    readonly property real nameSize: labelSize > 0 ? labelSize
                                   : far ? Math.max(16, Math.min(40, height * 0.18)) : Math.max(13, Math.min(24, height * 0.15))
    function alignOf(a) { return a === "left" ? Text.AlignLeft : a === "right" ? Text.AlignRight : Text.AlignHCenter }
    Text {
        id: nameText
        visible: !tile.hasRing
        x: tile.margin
        y: tile.margin
        width: tile.width - 2 * tile.margin
        horizontalAlignment: tile.alignOf(tile.labelAlign)
        elide: Text.ElideRight
        textFormat: Text.PlainText
        text: tile.name
        font.pixelSize: tile.nameSize
        font.bold: true
        color: tile.c("#1b1f24")
    }
    // The bottom line.
    Row {
        id: foot
        visible: !tile.hasRing && (tile.stale || tile.beyond || rangeLine.text !== "")
        x: tile.margin + Math.min(tile.lineX(tile.labelAlign, width, tile.width - 2 * tile.margin),
                                  tile.width - 2 * tile.margin - tile.markRoom - width)
        y: tile.height - tile.margin - height
        spacing: 6
        Text {
            visible: tile.stale
            text: "Not updating"
            font.pixelSize: footMetrics.font.pixelSize
            color: tile.c("#9a3412")
        }
        Text {
            id: beyondText
            visible: tile.beyond && !tile.stale
            // "Below 25 %": the limit passed (the lowest and highest beside it say Low and High).
            text: (tile.limitSide === "below" ? "Below " : "Above ") + Math.round(tile.limitLevel) + " %"
            font.pixelSize: footMetrics.font.pixelSize
            font.bold: true
            color: tile.c("#d92d20")
        }
        Text {
            id: rangeLine
            visible: text !== "" && !tile.stale
            text: tile.fitting(tile.rangeTexts, footMetrics,
                               tile.width - 2 * tile.margin - tile.markRoom - (beyondText.visible ? beyondText.width + foot.spacing : 0))
            font.pixelSize: footMetrics.font.pixelSize
            color: tile.c("#5b6670")
        }
        FontMetrics { id: footMetrics; font.pixelSize: Math.max(12, Math.min(20, tile.nameSize * 0.6)) }
    }
    // The level: a bar, with a mark at the limit, above the bottom line.
    Item {
        id: bar
        visible: tile.hasBar
        x: tile.margin
        width: tile.width - 2 * tile.margin
        height: 26
        y: (foot.visible ? foot.y - 2 : tile.height - tile.margin) - height
        Rectangle { y: 10; width: parent.width; height: 12; radius: 6; color: tile.c("#d5dbe0") }
        Rectangle {
            y: 10
            width: Math.max(0, Math.min(1, tile.fraction)) * parent.width
            height: 12
            radius: 6
            color: tile.beyond ? tile.c("#d92d20") : tile.c("#0b6fa4")
        }
        Rectangle {
            visible: tile.limitSide !== ""
            x: Math.max(0, Math.min(parent.width - 3, tile.limitLevel / 100 * parent.width - 1.5))
            y: 5
            width: 3; height: 22; radius: 1
            color: tile.c("#1b1f24")
        }
    }
    // The room for the number, and its size: as tall as fits, as wide as fits, up to a limit.
    Item {
        id: numberRoom
        visible: !tile.hasRing
        x: tile.margin
        y: nameText.y + nameText.height + 2
        width: tile.width - 2 * tile.margin
        height: Math.max(10, (tile.hasBar ? bar.y : foot.visible ? foot.y : tile.height - tile.margin) - y - 2)
        // Port and starboard (an angle's side): P red, S green, bold, beside the number.
        readonly property string side: tile.shown.side || ""
        readonly property real unitShare: side !== "" ? 0.45 : 0.38
        // Widths at 100 px, from which the size that fits across follows.
        FontMetrics { id: numberMetrics; font.pixelSize: 100; font.bold: true }
        FontMetrics { id: unitMetrics; font.pixelSize: 100; font.bold: numberRoom.side !== "" }
        readonly property real across: (numberMetrics.advanceWidth(tile.shown.text)
                                        + (tile.shown.unit ? numberRoom.unitShare * unitMetrics.advanceWidth(tile.shown.unit) : 0)) / 100
        readonly property real size: Math.max(14, Math.min(height / 1.2, tile.far ? 260 : 180,
                                                         (width - (tile.shown.unit ? 6 : 0)) / Math.max(0.5, across)))
        Row {
            id: valueRow
            x: tile.lineX(tile.valueAlign, width, numberRoom.width)
            y: (numberRoom.height - height) / 2
            spacing: 6
            Text {
                id: number
                text: tile.shown.text
                font.pixelSize: numberRoom.size
                font.bold: true
                color: tile.stale ? tile.c("#9aa3ab") : tile.beyond ? tile.c("#d92d20") : tile.c("#1b1f24")
            }
            Text {
                id: unit
                anchors.baseline: number.baseline
                text: tile.shown.unit
                font.pixelSize: Math.max(11, number.font.pixelSize * numberRoom.unitShare)
                font.bold: numberRoom.side !== ""
                color: tile.stale ? tile.c("#9aa3ab")
                     : numberRoom.side === "port" ? Theme.at("#c81e1e", tile.palette, true)
                     : numberRoom.side === "starboard" ? Theme.at("#15803d", tile.palette, true) : tile.c("#5b6670")
            }
        }
    }

    // A circle (shape "ring"): the label above it, and a ring that fills as the level does with the
    // number in it; the limit is marked on the ring. Beyond the limit the label says Low or High.
    Item {
        id: ringLayout
        visible: tile.hasRing
        anchors.fill: parent
        Text {
            id: ringLabel
            x: tile.margin
            y: tile.margin
            width: parent.width - 2 * tile.margin
            horizontalAlignment: tile.labelAlign === "left" ? Text.AlignLeft
                               : tile.labelAlign === "right" ? Text.AlignRight : Text.AlignHCenter
            elide: Text.ElideRight
            textFormat: Text.PlainText
            text: tile.name + (tile.beyond ? " · " + (tile.limitSide === "below" ? "Low" : "High") : "")
            font.pixelSize: tile.nameSize
            font.bold: tile.far || tile.beyond
            color: tile.beyond ? tile.c("#d92d20") : tile.far ? tile.c("#1b1f24") : tile.c("#5b6670")
        }
        Item {
            id: ring
            readonly property real below: tile.margin + ringLabel.height + 4
            readonly property real room: Math.min(parent.width - 2 * tile.margin, parent.height - below - tile.margin)
            readonly property real d: Math.max(16, room)
            readonly property real stroke: Math.max(4, d * 0.13)
            readonly property color levelColor: tile.stale ? tile.c("#9aa3ab") : tile.beyond ? tile.c("#d92d20") : tile.c("#0b6fa4")
            width: d
            height: d
            x: (parent.width - d) / 2
            y: below + Math.max(0, (parent.height - below - tile.margin - d) / 2)
            Shape {
                anchors.fill: parent
                ShapePath {
                    strokeColor: tile.c("#d5dbe0")
                    strokeWidth: ring.stroke
                    fillColor: "transparent"
                    PathAngleArc {
                        centerX: ring.d / 2; centerY: ring.d / 2
                        radiusX: (ring.d - ring.stroke) / 2; radiusY: (ring.d - ring.stroke) / 2
                        startAngle: -90; sweepAngle: 359.9
                    }
                }
                ShapePath {
                    strokeColor: ring.levelColor
                    strokeWidth: ring.stroke
                    fillColor: "transparent"
                    capStyle: ShapePath.RoundCap
                    PathAngleArc {
                        centerX: ring.d / 2; centerY: ring.d / 2
                        radiusX: (ring.d - ring.stroke) / 2; radiusY: (ring.d - ring.stroke) / 2
                        startAngle: -90; sweepAngle: Math.min(359.9, 360 * Math.max(0, Math.min(1, tile.fraction)))
                    }
                }
            }
            // The limit, a short bar across the ring.
            Item {
                visible: tile.limitSide !== ""
                anchors.fill: parent
                rotation: tile.limitLevel / 100 * 360
                Rectangle { x: ring.d / 2 - 1.5; y: -2; width: 3; height: ring.stroke + 4; color: tile.c("#1b1f24") }
            }
            Text {
                anchors.centerIn: parent
                width: ring.d - 2 * ring.stroke - 6
                height: width
                horizontalAlignment: Text.AlignHCenter
                verticalAlignment: Text.AlignVCenter
                text: tile.shown.text + tile.shown.unit
                font.bold: true
                font.pixelSize: ring.d * 0.3
                fontSizeMode: Text.Fit
                minimumPixelSize: 8
                color: tile.stale ? tile.c("#9aa3ab") : tile.beyond ? tile.c("#d92d20") : tile.c("#1b1f24")
            }
        }
    }
}
