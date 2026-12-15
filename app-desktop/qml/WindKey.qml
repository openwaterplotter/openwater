// The wind's key and style (FR-ENV-003), bottom left of the chart while the wind is on: what the
// colors mean, in the speed unit, and a tap for how the wind is drawn and which forecast. The
// styles open in the box itself, which grows upwards, scrolling when the room above is short.
// Main.qml places it (above the tide chip, under the tap card) and gives it the room it has.
import QtQuick
import QtQuick.Shapes

Rectangle {
    id: windKey
    required property var core
    // Main.qml: the chart shown (its wind style), the wind's state and units, setLayer,
    // downloadWind, and windStyleOpen (shared with ChartView, which closes it on a tap).
    required property var app
    // From the bottom of the box to the top of the chart, in pixels.
    property real roomAbove: 0
    property real maxWidth: 400
    readonly property var styleNames: ({
        "colors": "Colors and arrows",
        "colors_barbs": "Colors and barbs",
        "barbs": "Barbs"
    })
    // What the list of styles may take: the room above, less the rest of the box.
    readonly property real optionsRoom: roomAbove - 12 - 20 - windKeyRow.height - 70
    width: Math.min(maxWidth, Math.max(windKeyRow.implicitWidth, 360) + 24)
    height: windKeyColumn.implicitHeight + 20
    radius: 12
    color: Theme.c("#ffffff")
    border.color: windKey.app.windStale ? Theme.keep("#b7791f") : Theme.c("#33000000")
    TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds }
    MouseArea { anchors.fill: parent; acceptedButtons: Qt.NoButton; onWheel: wheel => wheel.accepted = true }
    Column {
        id: windKeyColumn
        x: 12; y: 10
        width: parent.width - 24
        spacing: 6
        // The styles and models, in the box itself, which grows upwards: a card of its own above
        // it wouldn't look like part of what closes.
        Flickable {
            id: windOptions
            visible: windKey.app.windStyleOpen
            width: parent.width
            // Scrolls when the room above the box is short (the small screens).
            height: visible ? Math.max(0, Math.min(windStyleColumn.implicitHeight, windKey.optionsRoom)) : 0
            contentHeight: windStyleColumn.implicitHeight
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            Column {
                id: windStyleColumn
                width: parent.width
                spacing: 2
                Repeater {
                    model: ["colors", "colors_barbs", "barbs"]
                    Rectangle {
                        id: styleRow
                        required property string modelData
                        readonly property bool chosen: windKey.app.shownChart.windStyle === modelData
                        width: windStyleColumn.width
                        height: 52
                        radius: 8
                        color: styleTap.pressed ? Theme.c("#e9edf1") : "transparent"
                        // A round mark, filled for the one chosen.
                        Rectangle {
                            id: styleMark
                            x: 10
                            anchors.verticalCenter: parent.verticalCenter
                            width: 22; height: 22; radius: 11
                            color: "transparent"
                            border.width: 2
                            border.color: parent.chosen ? Theme.keep("#ea580c") : Theme.c("#5b6670")
                            Rectangle {
                                visible: styleRow.chosen
                                anchors.centerIn: parent
                                width: 12; height: 12; radius: 6
                                color: Theme.keep("#ea580c")
                            }
                        }
                        Text {
                            anchors { left: styleMark.right; leftMargin: 12; verticalCenter: parent.verticalCenter }
                            font.pixelSize: 17
                            color: Theme.c("#1b1f24")
                            text: windKey.styleNames[modelData]
                        }
                        TapHandler {
                            id: styleTap
                            gesturePolicy: TapHandler.ReleaseWithinBounds
                            onTapped: {
                                windKey.app.setLayer("wind_style", modelData)
                                // Choosing a style shows the wind.
                                if (!windKey.app.shownChart.windDrawn) windKey.app.setLayer("wind_drawn", true)
                                windKey.app.windStyleOpen = false
                            }
                        }
                    }
                }
                Rectangle { width: parent.width; height: 1; color: Theme.c("#e3e7eb") }
                // Which forecast: the models by their own names, as sailors
                // know them from other apps.
                Text {
                    x: 10
                    topPadding: 8
                    bottomPadding: 2
                    font.pixelSize: 14
                    color: Theme.c("#5b6670")
                    text: "Forecast model"
                }
                Repeater {
                    model: ["hrrr", "gfs"]
                    Rectangle {
                        id: modelRow
                        required property string modelData
                        readonly property bool chosen: windKey.app.windModel === modelData
                        width: windStyleColumn.width
                        height: 52
                        radius: 8
                        color: modelTap.pressed ? Theme.c("#e9edf1") : "transparent"
                        Rectangle {
                            id: modelMark
                            x: 10
                            anchors.verticalCenter: parent.verticalCenter
                            width: 22; height: 22; radius: 11
                            color: "transparent"
                            border.width: 2
                            border.color: parent.chosen ? Theme.keep("#ea580c") : Theme.c("#5b6670")
                            Rectangle {
                                visible: modelRow.chosen
                                anchors.centerIn: parent
                                width: 12; height: 12; radius: 6
                                color: Theme.keep("#ea580c")
                            }
                        }
                        Column {
                            anchors { left: modelMark.right; leftMargin: 12; right: parent.right; verticalCenter: parent.verticalCenter }
                            Text {
                                font.pixelSize: 17
                                color: Theme.c("#1b1f24")
                                text: windKey.app.windModelNames[modelData]
                            }
                            Text {
                                width: parent.width
                                elide: Text.ElideRight
                                font.pixelSize: 13
                                color: Theme.c("#5b6670")
                                text: modelData === "hrrr" ? "NOAA, 3 km, hourly, 2 days, US; GFS after and elsewhere"
                                    : "NOAA, 25 km, worldwide, 5 days"
                            }
                        }
                        TapHandler {
                            id: modelTap
                            gesturePolicy: TapHandler.ReleaseWithinBounds
                            onTapped: {
                                windKey.core.setSetting("map.wind_model", modelData)
                                windKey.app.windStyleOpen = false
                            }
                        }
                    }
                }
                Rectangle { width: parent.width; height: 1; color: Theme.c("#e3e7eb") }
                // Getting the newest forecast now. It downloads by itself; this asks NOAA at once
                // and says what went wrong.
                Item { width: 1; height: 6 }
                Text {
                    x: 10
                    width: parent.width - 20
                    wrapMode: Text.WordWrap
                    font.pixelSize: 14
                    color: Theme.c("#5b6670")
                    text: "The forecast downloads by itself for the area on the screen when there's internet."
                }
                Item { width: 1; height: 4 }
                Rectangle {
                    x: 10
                    width: windDownloadText.implicitWidth + 32
                    height: 44
                    radius: 8
                    color: windDownloadTap.pressed ? Theme.c("#1a000000") : "transparent"
                    border.width: 1.5
                    border.color: Theme.c("#1b1f24")
                    Text {
                        id: windDownloadText
                        anchors.centerIn: parent
                        font.pixelSize: 16
                        color: Theme.c("#1b1f24")
                        text: windKey.app.windDownloading ? "Stop downloading" : "Check for a newer forecast now"
                    }
                    TapHandler {
                        id: windDownloadTap
                        gesturePolicy: TapHandler.ReleaseWithinBounds
                        onTapped: windKey.app.windDownloading ? windKey.core.weatherCancel() : windKey.app.downloadWind()
                    }
                }
                Text {
                    visible: !!windKey.core.weather.error && !windKey.app.windDownloading
                    x: 10
                    width: parent.width - 20
                    topPadding: 6
                    wrapMode: Text.WordWrap
                    font.pixelSize: 14
                    color: Theme.c("#b42318")
                    text: windKey.core.weather.error || ""
                }
                Item { width: 1; height: 6 }
            }
        }
        Rectangle { visible: windKey.app.windStyleOpen; width: parent.width; height: 1; color: Theme.c("#e3e7eb") }
        Row {
            id: windKeyRow
            spacing: 12
            // Hides the wind (as Android: the wind is a button, and this
            // box is that button open), back to the round button. Not on a chart tile without
            // the button: its wind stays.
            Rectangle {
                visible: windKey.app.shownChart.windButtonShown
                anchors.verticalCenter: parent.verticalCenter
                width: 44; height: 44; radius: 22
                color: windHideTap.pressed ? Theme.c("#e9edf1") : "transparent"
                border.color: Theme.c("#33000000")
                Shape {
                    anchors.centerIn: parent
                    width: 12; height: 18
                    preferredRendererType: Shape.CurveRenderer
                    ShapePath {
                        strokeColor: Theme.c("#5b6670")
                        strokeWidth: 2.5
                        fillColor: "transparent"
                        capStyle: ShapePath.RoundCap
                        joinStyle: ShapePath.RoundJoin
                        PathPolyline { path: [Qt.point(10, 2), Qt.point(3, 9), Qt.point(10, 16)] }
                    }
                }
                TapHandler {
                    id: windHideTap
                    gesturePolicy: TapHandler.ReleaseWithinBounds
                    onTapped: { windKey.app.windStyleOpen = false; windKey.app.setLayer("wind", false) }
                }
            }
            // The scale (or the style's name), and a tap for the styles.
            Rectangle {
                width: windKeyOpenRow.implicitWidth + 12
                height: 40
                radius: 8
                anchors.verticalCenter: parent.verticalCenter
                color: windKeyTap.pressed ? Theme.c("#e9edf1") : "transparent"
                TapHandler {
                    id: windKeyTap
                    gesturePolicy: TapHandler.ReleaseWithinBounds
                    onTapped: windKey.app.windStyleOpen = !windKey.app.windStyleOpen
                }
                Row {
                    id: windKeyOpenRow
                    x: 6
                    anchors.verticalCenter: parent.verticalCenter
                    spacing: 10
                    readonly property bool colors: windKey.app.windStyle !== "barbs"
                    // A box for each band, as the barbs round (calm under 3 kn, then to the
                    // nearest 5), labelled under every other box with the speed it stands
                    // for (0, 10, 20... knots); the last, unlabeled, is 45 and up.
                    Item {
                        id: windScale
                        visible: parent.colors
                        readonly property real box: 22
                        width: box * windKey.app.windScaleColors.length
                        height: 36
                        anchors.verticalCenter: parent.verticalCenter
                        Row {
                            y: 2
                            Repeater {
                                model: windKey.app.windScaleColors
                                Rectangle {
                                    required property string modelData
                                    width: windScale.box
                                    height: 14
                                    color: modelData
                                }
                            }
                        }
                        Repeater {
                            model: Math.ceil(windKey.app.windScaleColors.length / 2)
                            Text {
                                required property int index
                                readonly property real at: (index * 2 + 0.5) * windScale.box
                                x: Math.max(0, at - width / 2)
                                y: 18
                                font.pixelSize: 13
                                color: Theme.c("#1b1f24")
                                text: index * 2 * windKey.app.windBandStep
                            }
                        }
                    }
                    Text {
                        anchors.verticalCenter: parent.verticalCenter
                        font.pixelSize: parent.colors ? 13 : 16
                        color: Theme.c(parent.colors ? "#5b6670" : "#1b1f24")
                        text: parent.colors ? windKey.app.speedU.symbol : "Wind barbs"
                    }
                    // Opens upwards: the styles.
                    Shape {
                        width: 16; height: 10
                        anchors.verticalCenter: parent.verticalCenter
                        ShapePath {
                            strokeColor: Theme.c("#1b1f24")
                            strokeWidth: 2.5
                            fillColor: "transparent"
                            capStyle: ShapePath.RoundCap
                            joinStyle: ShapePath.RoundJoin
                            PathPolyline {
                                path: windKey.app.windStyleOpen ? [Qt.point(2, 2), Qt.point(8, 8), Qt.point(14, 2)]
                                                           : [Qt.point(2, 8), Qt.point(8, 2), Qt.point(14, 8)]
                            }
                        }
                    }
                }
            }
        }
        // What's going on with the forecast; amber when a newer one is out. Two lines tall
        // at least, so the box keeps its size as the words change.
        Text {
            width: parent.width
            height: Math.max(implicitHeight, 2 * fontInfo.pixelSize * 1.35)
            wrapMode: Text.WordWrap
            font.pixelSize: 13
            color: windKey.app.windStale ? Theme.c("#8a5a12") : Theme.c("#5b6670")
            text: windKey.app.windStatusText()
        }
        // The whole update's progress, while downloading.
        Rectangle {
            visible: windKey.app.windDownloading
            width: parent.width
            height: 6
            radius: 3
            color: Theme.c("#e3e8ec")
            Rectangle {
                width: parent.width * windKey.app.windProgress
                height: parent.height
                radius: 3
                color: Theme.keep("#2563eb")
                Behavior on width { NumberAnimation { duration: 300 } }
            }
        }
    }
}
