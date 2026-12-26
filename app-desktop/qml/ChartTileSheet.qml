// Setting up a chart tile (`page.configTile`): the parts it shows, each a picture to tap on or off,
// and its layers, the Chart page's or its own.
import QtQuick
import QtQuick.Shapes
import QtQuick.Effects

SheetDialog {
    required property var page
    visible: !!page.configTile && !page.choosingValue
    closeX: true
    title: "Chart"
    onDismissed: page.configuring = ""
    Column {
        width: parent.width
        spacing: 12
        // The chart: its layers, the Home chart's or its own.
        Column {
            id: chartLayers
            visible: !!page.configTile && page.configTile.type === "chart"
            width: parent.width
            spacing: 8
            readonly property var own: page.configTile && page.configTile.layers ? page.configTile.layers : null
            readonly property var homeLayers: ({ "ais": page.window.shipsLayerOn, "tides": page.window.tidesLayerOn,
                                                 "currents": page.window.currentsLayerOn })
            function set(key, on) {
                const l = Object.assign({}, own || homeLayers)
                l[key] = on
                page.changeTile(page.configTile.id, { "layers": l })
            }
            // A picture of each part, on or off, as Android's (before, one
            // picture of a chart with a hide badge on each part). The wind is the tile's own:
            // whether it has the button, and whether it opens with the wind. What's set here is
            // how the chart is each time its dashboard opens.
            readonly property var parts: {
                const l = [{ "key": "route", "text": "Route" }, { "key": "route_bar", "text": "Route progress" },
                           { "key": "info_card", "text": "Info card" }, { "key": "speed", "text": "Speed" },
                           { "key": "wind_button", "text": "Wind button" }, { "key": "wind", "text": "Show wind" }]
                if (own) l.push({ "key": "layers_button", "text": "Layers" })
                l.push({ "key": "timeline_button", "text": "Timeline" }, { "key": "zoom_buttons", "text": "Zoom" },
                       { "key": "follow_buttons", "text": "Back to boat" }, { "key": "mob_button", "text": "MOB button" })
                return l
            }
            function partOn(key) {
                const t = page.configTile
                return !!t && (key === "wind" ? t.wind === true : t[key] !== false)
            }
            // This tile's chart, of the two there may be: no room for the timeline below its
            // overlays (ChartView.timelineRoom).
            readonly property var cv: page.configTile ? (page.chartBoxOf(page.configTile.id) || {}).chart : null
            readonly property string timelineBlocked: !cv || cv.timelineRoom ? ""
                : cv.roomHeight < 240 + cv.timelineHeight ? "Chart is too short" : "Chart is too narrow"
            Grid {
                id: partGrid
                width: parent.width
                columns: 3
                columnSpacing: 10
                rowSpacing: 10
                readonly property real cellWidth: (width - 2 * columnSpacing) / 3
                Repeater {
                    model: chartLayers.parts
                    Item {
                        id: partChoice
                        required property var modelData
                        readonly property bool on: chartLayers.partOn(modelData.key)
                        readonly property string blocked: modelData.key === "timeline_button" ? chartLayers.timelineBlocked : ""
                        width: partGrid.cellWidth
                        height: partPicture.height + partName.implicitHeight + 8
                        opacity: blocked !== "" ? 0.5 : 1
                        ChartPartPicture {
                            id: partPicture
                            width: parent.width
                            height: width * 72 / 112
                            part: partChoice.modelData.key
                            windColors: page.window.windScaleColors
                            routeInk: page.window.routeColour
                            layer.enabled: true
                            layer.effect: MultiEffect {
                                maskEnabled: true
                                maskSource: partMask
                                maskThresholdMin: 0.5
                                maskSpreadAtMin: 1.0
                            }
                        }
                        Rectangle {
                            id: partMask
                            anchors.fill: partPicture
                            radius: 12
                            visible: false
                            layer.enabled: true
                            color: Theme.keep("#000000")
                        }
                        Rectangle {
                            anchors.fill: partPicture
                            radius: 12
                            color: "transparent"
                            border.width: partChoice.on ? 3 : 1
                            border.color: partChoice.on ? Theme.keep("#ea580c") : Theme.c("#8b96a0")
                        }
                        // A check in the corner while it's on.
                        Rectangle {
                            visible: partChoice.on
                            anchors { right: partPicture.right; top: partPicture.top; margins: 6 }
                            width: 22; height: 22; radius: 11
                            color: Theme.keep("#ea580c")
                            Shape {
                                anchors.centerIn: parent
                                width: 14; height: 14
                                preferredRendererType: Shape.CurveRenderer
                                ShapePath {
                                    strokeColor: Theme.keep("#ffffff")
                                    strokeWidth: 2.2
                                    fillColor: "transparent"
                                    capStyle: ShapePath.RoundCap
                                    joinStyle: ShapePath.RoundJoin
                                    PathPolyline { path: [Qt.point(2.5, 7.5), Qt.point(5.8, 10.8), Qt.point(11.5, 3.5)] }
                                }
                            }
                        }
                        Text {
                            id: partName
                            anchors { top: partPicture.bottom; topMargin: 6; left: parent.left; right: parent.right }
                            horizontalAlignment: Text.AlignHCenter
                            wrapMode: Text.WordWrap
                            text: partChoice.blocked !== "" ? partChoice.blocked : partChoice.modelData.text
                            font.pixelSize: 14
                            font.weight: partChoice.on ? Font.Medium : Font.Normal
                            color: partChoice.blocked !== "" ? Theme.keep("#b42318") : Theme.c("#1b1f24")
                        }
                        TapHandler {
                            enabled: partChoice.blocked === ""
                            gesturePolicy: TapHandler.ReleaseWithinBounds
                            onTapped: {
                                const change = {}
                                change[partChoice.modelData.key] = !partChoice.on
                                page.changeTile(page.configTile.id, change)
                            }
                        }
                    }
                }
            }
            // The layers, as a group: the switch, and under it, indented
            // beside a line, what this chart's own layers are and whether it has a Layers
            // button (with the Chart page's, it always does).
            Column {
                width: parent.width
                spacing: 8
                SwitchRow {
                    width: parent.width
                    text: "Same layers as the Chart page"
                    detail: "Off: this chart has its own ships, tides and currents."
                    on: !chartLayers.own
                    onToggled: page.changeTile(page.configTile.id, { "layers": chartLayers.own ? null : chartLayers.homeLayers })
                }
                Item {
                    visible: !!chartLayers.own
                    width: parent.width
                    height: ownLayers.height
                    Rectangle {
                        x: 12
                        width: 3; height: parent.height
                        radius: 1.5
                        color: Theme.c("#c3cbd2")
                    }
                    Column {
                        id: ownLayers
                        x: 28
                        width: parent.width - x
                        spacing: 8
                        Repeater {
                            model: [{ "key": "ais", "text": "Ships" }, { "key": "tides", "text": "Tides" },
                                    { "key": "currents", "text": "Currents" }]
                            SwitchRow {
                                required property var modelData
                                width: parent.width
                                text: modelData.text
                                on: !!chartLayers.own && chartLayers.own[modelData.key] === true
                                onToggled: chartLayers.set(modelData.key, !on)
                            }
                        }
                    }
                }
            }
        }
    }
}
