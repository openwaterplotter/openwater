// A hazard to verify along a suggested route (FR-NAV-015): one yellow warning
// triangle for every kind, on the route, in the suggested route's list and on the tap card.
import QtQuick
import QtQuick.Shapes

Item {
    id: mark
    property real size: 22
    // On the chart: a white edge under the dark one, so it shows on land and water alike.
    property bool halo: false
    width: size; height: size
    Shape {
        anchors.fill: parent
        preferredRendererType: Shape.CurveRenderer
        // Drawn in a 22-unit box, scaled to the size.
        transform: Scale { xScale: mark.size / 22; yScale: mark.size / 22 }
        ShapePath {
            strokeColor: mark.halo ? Theme.keep("#ffffff") : "transparent"
            strokeWidth: mark.halo ? 4 : 0
            fillColor: "transparent"
            joinStyle: ShapePath.RoundJoin
            startX: 11; startY: 2
            PathLine { x: 21; y: 20 } PathLine { x: 1; y: 20 } PathLine { x: 11; y: 2 }
        }
        ShapePath {
            strokeColor: Theme.keep("#7a4a00"); strokeWidth: 1.2; fillColor: Theme.keep("#f5c518")
            joinStyle: ShapePath.RoundJoin
            startX: 11; startY: 2
            PathLine { x: 21; y: 20 } PathLine { x: 1; y: 20 } PathLine { x: 11; y: 2 }
        }
        ShapePath {
            strokeColor: Theme.keep("#141a21"); strokeWidth: 2; fillColor: "transparent"
            capStyle: ShapePath.RoundCap
            startX: 11; startY: 8
            PathLine { x: 11; y: 14 }
            PathMove { x: 11; y: 16.5 } PathLine { x: 11; y: 17.5 }
        }
    }
}
