// A life ring, red with white bands: the crew overboard button's icon (FR-NAV-010), its tile's, and
// the mark on the chart where somebody went overboard. The red is the icon's alone, never the
// button's, which looks like the others.
import QtQuick
import QtQuick.Shapes

Item {
    id: ring
    // Even in an even box (odd in an odd one), or it can't be in the middle: anchors keep to whole
    // pixels.
    property real size: 30
    // On the chart it keeps the chart's colors (Theme.mkeep).
    property bool onChart: false
    readonly property color red: onChart ? Theme.mkeep("#d3261b") : Theme.keep("#d3261b")
    readonly property color white: onChart ? Theme.mkeep("#ffffff") : Theme.keep("#ffffff")
    width: size; height: size
    Shape {
        anchors.fill: parent
        preferredRendererType: Shape.CurveRenderer
        // Drawn in a 24-unit box, as Android's icons, scaled to the size.
        transform: Scale { xScale: ring.size / 24; yScale: ring.size / 24 }
        ShapePath {
            strokeColor: ring.red
            strokeWidth: 7
            fillColor: "transparent"
            PathAngleArc { centerX: 12; centerY: 12; radiusX: 7.3; radiusY: 7.3; startAngle: 0; sweepAngle: 360 }
        }
        // The four bands, on the diagonals, inside the red's edges.
        ShapePath {
            strokeColor: ring.white
            strokeWidth: 5.2
            fillColor: "transparent"
            capStyle: ShapePath.FlatCap
            PathAngleArc { centerX: 12; centerY: 12; radiusX: 7.3; radiusY: 7.3; startAngle: 27.7; sweepAngle: 34.6 }
            PathAngleArc { centerX: 12; centerY: 12; radiusX: 7.3; radiusY: 7.3; startAngle: 117.7; sweepAngle: 34.6 }
            PathAngleArc { centerX: 12; centerY: 12; radiusX: 7.3; radiusY: 7.3; startAngle: 207.7; sweepAngle: 34.6 }
            PathAngleArc { centerX: 12; centerY: 12; radiusX: 7.3; radiusY: 7.3; startAngle: 297.7; sweepAngle: 34.6 }
        }
    }
}
