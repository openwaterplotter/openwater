// The chart's tap card (FR-CHT-009): what's at the tapped spot. Each object: its chart symbol,
// what it is, its name, and what it means for the boat; dangers to this boat in red. With it the
// tide and current there, ships near the spot, a route point's distances and actions, and the
// buttons to start a route or drop a marker. Main.qml places it: on the left in landscape (the
// map tools stay free on the right), along the bottom in portrait.
import QtQuick
import QtQuick.Shapes

Rectangle {
    id: explainPanel
    // Main.qml: the tapped spot and its answers, the route, ships, units and their commands.
    required property var app
    // Beside the spot (landscape) rather than along the bottom.
    property bool side: true
    // What its words and buttons need. On a chart tile narrower than that (5 cm and up), it
    // reaches past the tile over the dashboard, kept on the page.
    readonly property real minWidth: 320
    // As tall as what it lists; Main.qml caps it to the room it has.
    readonly property real fullHeight: header.height + actions.height + list.contentHeight + 12
    radius: 12
    color: Theme.c("#ffffff")
    border.color: Theme.c("#33000000")
    // Taps on the panel stay on it, not on the map below.
    TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds }
    MouseArea { anchors.fill: parent; acceptedButtons: Qt.NoButton; onWheel: wheel => wheel.accepted = true }

    Item {
        id: header
        anchors { left: parent.left; right: parent.right; top: parent.top }
        height: Math.max(64, headerColumn.implicitHeight + 16)
        Column {
            id: headerColumn
            anchors { left: parent.left; leftMargin: 16; right: closeButton.left; verticalCenter: parent.verticalCenter }
            spacing: 2
            Text {
                width: parent.width
                text: explainPanel.app.explained ? explainPanel.app.explained.position : ""
                elide: Text.ElideRight
                font.pixelSize: 15
                color: Theme.c("#5b6670")
            }
            // How far and which way from the boat, for any tap.
            Text {
                visible: !!explainPanel.app.core.tapFromBoat.distance_m || explainPanel.app.core.tapFromBoat.distance_m === 0
                text: explainPanel.app.core.tapFromBoat.distance_m !== undefined
                      ? explainPanel.app.nmText(explainPanel.app.core.tapFromBoat.distance_m) + " · "
                        + explainPanel.app.bearingText(explainPanel.app.core.tapFromBoat.bearing_deg) + " from the boat" : ""
                font.pixelSize: 15
                color: Theme.c("#1b1f24")
            }
        }
        Rectangle {
            id: closeButton
            anchors { right: parent.right; rightMargin: 6; verticalCenter: parent.verticalCenter }
            width: 48; height: 48; radius: 24
            color: closeTap.pressed ? Theme.c("#1a000000") : "transparent"
            Text { anchors.centerIn: parent; text: "✕"; font.pixelSize: 22; color: Theme.c("#1b1f24") }
            TapHandler { id: closeTap; gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: explainPanel.app.tapAt = null }
        }
    }

    // A waypoint: its number, and from the boat how far, which way and how long, laid out;
    // Delete while editing (the whole route: its Settings dialog). Anywhere else: Add waypoint.
    Column {
        id: actions
        anchors { left: parent.left; right: parent.right; top: header.bottom; leftMargin: 12; rightMargin: 12 }
        spacing: 10
        bottomPadding: 12
        readonly property bool onWp: explainPanel.app.selectedWp >= 0 && !!explainPanel.app.tapAt
            && !!explainPanel.app.wps[explainPanel.app.selectedWp]
            && Math.abs(explainPanel.app.wps[explainPanel.app.selectedWp][0] - explainPanel.app.tapAt[0]) < 1e-9
            && Math.abs(explainPanel.app.wps[explainPanel.app.selectedWp][1] - explainPanel.app.tapAt[1]) < 1e-9
        // A hazard's triangle tapped: what it is, why to check it, and Ack.
        readonly property var hazard: {
            const h = explainPanel.app.hazardById(explainPanel.app.selectedHazard)
            return h && explainPanel.app.tapAt && Math.abs(explainPanel.app.tapAt[0] - h.lat) < 1e-9
                   && Math.abs(explainPanel.app.tapAt[1] - h.lon) < 1e-9 ? h : null
        }
        readonly property var fromBoat: explainPanel.app.core.tapFromBoat
        // With the timeline open: the trip's figures, so the card agrees with the timeline.
        readonly property var tripArrival: explainPanel.app.timeBarOpen && actions.onWp
            ? (explainPanel.app.core.routePlan.arrivals || [])[explainPanel.app.selectedWp] : null
        readonly property bool onTrip: tripArrival !== null && tripArrival !== undefined
        readonly property real speed: explainPanel.app.core.sogKnots * 1852 / 3600
        // In a box of its own, as the tide's and wind's, Ack on the right:
        // checked, its mark goes.
        Rectangle {
            visible: !!actions.hazard
            width: actions.width
            height: hazardCardColumn.implicitHeight + 20
            radius: 8
            color: Theme.c("#eef3f8")
            Column {
                id: hazardCardColumn
                anchors { left: parent.left; right: parent.right; top: parent.top; margins: 10 }
                spacing: 6
                Item {
                    width: parent.width
                    height: Math.max(44, hazardTitle.implicitHeight)
                    HazardMark { id: cardMark; size: 28; anchors { left: parent.left; verticalCenter: parent.verticalCenter } }
                    Text {
                        id: hazardTitle
                        anchors { left: cardMark.right; leftMargin: 10; right: ackButton.left; rightMargin: 10
                                  verticalCenter: parent.verticalCenter }
                        text: actions.hazard ? actions.hazard.title : ""
                        wrapMode: Text.WordWrap
                        font.pixelSize: 18
                        font.bold: true
                        color: Theme.c("#1b1f24")
                    }
                    Rectangle {
                        id: ackButton
                        anchors { right: parent.right; verticalCenter: parent.verticalCenter }
                        width: ackLabel.implicitWidth + 32
                        height: 44
                        radius: 8
                        color: ackTap.pressed ? Qt.darker(explainPanel.app.routeColour, 1.2) : explainPanel.app.routeColour
                        Text { id: ackLabel; anchors.centerIn: parent; text: "Ack"; font.pixelSize: 15; font.bold: true; color: Theme.keep("#ffffff") }
                        TapHandler {
                            id: ackTap
                            gesturePolicy: TapHandler.ReleaseWithinBounds
                            onTapped: {
                                explainPanel.app.core.routeHazardAck(actions.hazard.id)
                                explainPanel.app.selectedHazard = -1
                                explainPanel.app.tapAt = null
                            }
                        }
                    }
                }
                Text {
                    width: parent.width
                    text: actions.hazard ? actions.hazard.reason : ""
                    wrapMode: Text.WordWrap
                    font.pixelSize: 15
                    color: Theme.c("#1b1f24")
                }
            }
        }
        Text {
            visible: actions.onWp
            text: "Route point " + (explainPanel.app.selectedWp + 1) + " of " + explainPanel.app.wps.length
            font.pixelSize: 18
            font.bold: true
            color: Theme.c("#1b1f24")
        }
        Row {
            visible: actions.onWp
            spacing: 8
            Repeater {
                model: actions.onTrip ? [
                    { "big": explainPanel.app.dayAndTime(actions.tripArrival), "small": "arrive" },
                    { "big": explainPanel.app.nmText(explainPanel.app.core.routePlan.along_m[explainPanel.app.selectedWp]), "small": "along the trip" },
                    { "big": explainPanel.app.durationText(actions.tripArrival - explainPanel.app.core.routePlan.leave_unix), "small": "after leaving" }
                ] : [
                    { "big": actions.fromBoat.distance_m !== undefined ? explainPanel.app.nmText(actions.fromBoat.distance_m) : "—", "small": "distance" },
                    { "big": actions.fromBoat.bearing_deg !== undefined ? explainPanel.app.bearingText(actions.fromBoat.bearing_deg) : "—", "small": "bearing" },
                    { "big": actions.fromBoat.distance_m !== undefined && actions.speed > 0.15
                             ? explainPanel.app.durationText(actions.fromBoat.distance_m / actions.speed) : "—",
                      "small": actions.fromBoat.distance_m !== undefined && actions.speed > 0.15
                             ? "ETA " + explainPanel.app.clockText(actions.fromBoat.distance_m / actions.speed) : "time" }
                ]
                Rectangle {
                    required property var modelData
                    width: (actions.width - 16) / 3
                    height: 58
                    radius: 8
                    color: Theme.c("#eef1f3")
                    Column {
                        anchors.centerIn: parent
                        Text { anchors.horizontalCenter: parent.horizontalCenter; text: modelData.big; font.pixelSize: 19; font.bold: true; color: Theme.c("#1b1f24") }
                        Text { anchors.horizontalCenter: parent.horizontalCenter; text: modelData.small; font.pixelSize: 12; color: Theme.c("#5b6670") }
                    }
                }
            }
        }
        // The actions, wrapping onto a second line when they don't fit.
        Flow {
            // A hazard's card has its Ack in its box, and nothing here.
            visible: !actions.hazard
            width: actions.width
            spacing: 8
            component ActionButton: AppButton {
                property string words: ""
                property bool primary: false
                property bool mark: false
                // A pin before the words (Marker, as on Android).
                property bool pin: false
                width: label.implicitWidth + 28 + (mark || pin ? 34 : 0)
                height: 44
                accessibleName: words
                fill: primary ? explainPanel.app.routeColour : "transparent"
                ink: primary ? "transparent" : Theme.c("#8c96a0")
                AddMark {
                    visible: parent.mark
                    anchors { left: parent.left; leftMargin: 12; verticalCenter: parent.verticalCenter }
                    size: 26
                    ink: explainPanel.app.routeColour
                }
                Shape {
                    visible: parent.pin
                    anchors { left: parent.left; leftMargin: 12; verticalCenter: parent.verticalCenter }
                    width: 24; height: 24
                    preferredRendererType: Shape.CurveRenderer
                    ShapePath {
                        strokeColor: Theme.c("#1b1f24")
                        strokeWidth: 2
                        fillColor: "transparent"
                        joinStyle: ShapePath.RoundJoin
                        PathSvg { path: "M12 21c5-6 7-9 7-12a7 7 0 1 0-14 0c0 3 2 6 7 12z M14.5 9a2.5 2.5 0 1 0-5 0a2.5 2.5 0 1 0 5 0" }
                    }
                }
                Text { id: label; text: parent.words; anchors { right: parent.right; rightMargin: 14; verticalCenter: parent.verticalCenter }
                       font.pixelSize: 15; font.bold: true
                       color: parent.primary ? Theme.keep("#ffffff") : Theme.c("#1b1f24") }
            }
            ActionButton {
                // Not on a chart tile that doesn't show the route.
                visible: !actions.onWp && !actions.hazard && !explainPanel.app.routeFollowing && explainPanel.app.shownChart.showRoute
                primary: true
                mark: true
                // Short, so both fit on one line: the same words to start a
                // route or add to one.
                words: "Route point"
                onClicked: {
                    const at = explainPanel.app.tapAt
                    explainPanel.app.core.routeAdd(at[0], at[1])
                    explainPanel.app.selectedWp = explainPanel.app.wps.length
                    explainPanel.app.tapAt = null
                }
            }
            ActionButton {
                visible: actions.onWp && !explainPanel.app.routeFollowing
                words: "Delete"
                onClicked: {
                    explainPanel.app.core.routeDelete(explainPanel.app.selectedWp)
                    explainPanel.app.selectedWp = -1
                    explainPanel.app.tapAt = null
                }
            }
            // A marker here: pick what it marks first.
            ActionButton {
                // The boat tapped: its own card has Marker, where the boat is (as Android).
                visible: !actions.onWp && !actions.hazard && !explainPanel.app.boatTapped
                pin: true
                words: "Marker"
                onClicked: explainPanel.app.openMarkerPick(explainPanel.app.tapAt)
            }
        }
    }

    Flickable {
        id: list
        anchors { left: parent.left; right: parent.right; top: actions.bottom; bottom: parent.bottom; margins: 12; topMargin: 0 }
        contentHeight: entries.implicitHeight
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        Column {
            id: entries
            width: list.width
            spacing: 14
            // The boat tapped: where it is by its GPS (not the tap), how
            // it's moving, the GPS signal and where the position comes from (FR-GPS-010),
            // and a marker dropped there.
            Rectangle {
                visible: explainPanel.app.boatTapped && explainPanel.app.core.hasPosition
                width: parent.width
                height: boatColumn.implicitHeight + 20
                radius: 8
                color: Theme.c("#eef3f8")
                Column {
                    id: boatColumn
                    anchors { left: parent.left; right: parent.right; top: parent.top; margins: 10 }
                    spacing: 6
                    Text {
                        text: "Your boat"
                        font.pixelSize: 19
                        font.bold: true
                        color: Theme.c("#1b1f24")
                    }
                    Text {
                        width: parent.width
                        wrapMode: Text.WordWrap
                        text: explainPanel.app.positionText(explainPanel.app.core.latitude, explainPanel.app.core.longitude)
                        font.pixelSize: 15
                        color: Theme.c("#1b1f24")
                    }
                    Text {
                        width: parent.width
                        wrapMode: Text.WordWrap
                        visible: !explainPanel.app.core.positionStale
                        text: explainPanel.app.boatMotionText()
                        font.pixelSize: 15
                        color: Theme.c("#1b1f24")
                    }
                    Text {
                        width: parent.width
                        wrapMode: Text.WordWrap
                        text: explainPanel.app.core.positionStale
                              ? "Position lost: this is the last one known."
                              : "Position from " + explainPanel.app.core.positionSource
                                + (explainPanel.app.core.weakFix ? " (weak GPS signal)" : "")
                        font.pixelSize: 15
                        color: explainPanel.app.core.positionStale ? Theme.keep("#b42318") : Theme.c("#5b6670")
                    }
                    SignalBars {
                        visible: explainPanel.app.core.positionSignal.level !== undefined
                        level: explainPanel.app.core.positionSignal.level || "none"
                        satellites: explainPanel.app.core.positionSignal.satellites
                    }
                    Flow {
                        visible: !explainPanel.app.core.positionStale
                        width: parent.width
                        spacing: 8
                        ActionButton {
                            pin: true
                            words: "Marker"
                            onClicked: explainPanel.app.openMarkerPick([explainPanel.app.core.latitude, explainPanel.app.core.longitude])
                        }
                        // A track from here on (FR-NAV-005), until Stop on its chip.
                        ActionButton {
                            visible: !explainPanel.app.recording
                            words: "Record track"
                            onClicked: {
                                explainPanel.app.core.trackStart()
                                explainPanel.app.tapAt = null
                            }
                        }
                    }
                }
            }
            // A marker tapped (FR-NAV-014): when it was dropped, where, and Delete.
            Rectangle {
                id: markerCard
                readonly property var marker: explainPanel.app.tappedMarker >= 0 ? explainPanel.app.core.markers[explainPanel.app.tappedMarker] : null
                visible: !!marker
                width: parent.width
                height: markerColumn.implicitHeight + 20
                radius: 8
                color: Theme.c("#eef3f8")
                Column {
                    id: markerColumn
                    anchors { left: parent.left; right: parent.right; top: parent.top; margins: 10 }
                    spacing: 6
                    Text {
                        width: parent.width
                        wrapMode: Text.WordWrap
                        text: markerCard.marker ? explainPanel.app.markerName(markerCard.marker) : ""
                        font.pixelSize: 19
                        font.bold: true
                        color: Theme.c("#1b1f24")
                    }
                    Text {
                        width: parent.width
                        wrapMode: Text.WordWrap
                        // What it marks, when its name doesn't say.
                        text: markerCard.marker
                              ? (explainPanel.app.markerName(markerCard.marker) !== explainPanel.app.markerLabel(markerCard.marker.icon)
                                 ? explainPanel.app.markerLabel(markerCard.marker.icon) + ". " : "")
                                + "Dropped " + explainPanel.app.pastTime(markerCard.marker.at_unix) + " at "
                                + explainPanel.app.positionText(markerCard.marker.lat, markerCard.marker.lon)
                              : ""
                        font.pixelSize: 15
                        color: Theme.c("#1b1f24")
                    }
                    Flow {
                        width: parent.width
                        spacing: 8
                        // Off the chart, kept in Storage, as a track.
                        ActionButton {
                            words: "Clear from the chart"
                            onClicked: {
                                explainPanel.app.core.markerShow(explainPanel.app.tappedMarker, markerCard.marker.at_unix, false)
                                explainPanel.app.tapAt = null
                            }
                        }
                        ActionButton {
                            words: "Delete"
                            onClicked: {
                                explainPanel.app.core.markerDelete(explainPanel.app.tappedMarker, markerCard.marker.at_unix)
                                explainPanel.app.tapAt = null
                            }
                        }
                    }
                }
            }
            // A track tapped (FR-NAV-005): what it is, and Clear from the
            // chart (it stays in Storage).
            Rectangle {
                id: trackCard
                readonly property var track: explainPanel.app.core.tracks.find(t => t.id === explainPanel.app.tappedTrack) || null
                visible: !!track
                width: parent.width
                height: trackColumn.implicitHeight + 20
                radius: 8
                color: Theme.c("#eef3f8")
                Column {
                    id: trackColumn
                    anchors { left: parent.left; right: parent.right; top: parent.top; margins: 10 }
                    spacing: 6
                    // A piece of track beside the name, drawn as on the chart, so the card is
                    // plainly about the yellow line.
                    Row {
                        width: parent.width
                        spacing: 10
                        Canvas {
                            id: trackSwatch
                            width: 44
                            height: 26
                            anchors.verticalCenter: parent.verticalCenter
                            readonly property color edge: Theme.keep("#713f12")
                            readonly property color ink: Theme.keep("#facc15")
                            onEdgeChanged: requestPaint()
                            onPaint: {
                                const g = getContext("2d")
                                g.reset()
                                g.lineCap = "round"
                                g.lineJoin = "round"
                                g.beginPath()
                                g.moveTo(4, 19)
                                g.bezierCurveTo(14, 4, 22, 24, 30, 12)
                                g.lineTo(40, 6)
                                g.globalAlpha = 0.7
                                g.strokeStyle = edge
                                g.lineWidth = 5
                                g.stroke()
                                g.globalAlpha = 1
                                g.strokeStyle = ink
                                g.lineWidth = 3
                                g.stroke()
                            }
                        }
                        Text {
                            width: parent.width - trackSwatch.width - parent.spacing
                            anchors.verticalCenter: parent.verticalCenter
                            wrapMode: Text.WordWrap
                            textFormat: Text.PlainText
                            text: trackCard.track ? trackCard.track.name : ""
                            font.pixelSize: 19
                            font.bold: true
                            color: Theme.c("#1b1f24")
                        }
                    }
                    Text {
                        readonly property var t: trackCard.track
                        width: parent.width
                        wrapMode: Text.WordWrap
                        text: t ? ["Track", explainPanel.app.nmText(t.length_m),
                                   t.start_unix && t.end_unix ? explainPanel.app.durationText(t.end_unix - t.start_unix) : "",
                                   t.start_unix ? explainPanel.app.pastTime(t.start_unix) : ""].filter(x => x).join(" · ")
                                : ""
                        font.pixelSize: 15
                        color: Theme.c("#1b1f24")
                    }
                    Text {
                        width: parent.width
                        wrapMode: Text.WordWrap
                        text: "Clearing it takes it off the chart. It stays in Storage."
                        font.pixelSize: 15
                        color: Theme.c("#5b6670")
                    }
                    ActionButton {
                        words: "Clear from the chart"
                        onClicked: {
                            explainPanel.app.core.trackShow(explainPanel.app.tappedTrack, false)
                            explainPanel.app.tapAt = null
                        }
                    }
                }
            }
            // Ships and aids tapped (FR-DAT-010), nearest first; the chart under them below.
            // By MMSI, so a section isn't rebuilt (and the list doesn't jump) at each report.
            Repeater {
                model: explainPanel.app.tappedShips
                delegate: ShipSection {
                    app: explainPanel.app
                    required property var modelData
                    ship: explainPanel.app.tappedShipViews.find(s => s.mmsi === modelData) || ({})
                    visible: ship.mmsi !== undefined
                    width: entries.width
                }
            }
            // The tidal current at a station tapped (FR-ENV-002).
            Rectangle {
                id: currentCard
                visible: !!explainPanel.app.current
                width: parent.width
                height: currentColumn.implicitHeight + 20
                radius: 8
                color: Theme.c("#eef3f8")
                Column {
                    id: currentColumn
                    anchors { left: parent.left; right: parent.right; top: parent.top; margins: 10 }
                    spacing: 8
                    // Tapped, the graph opens or closes, as the tide's.
                    Item {
                        width: parent.width
                        height: currentSummary.implicitHeight
                        Column {
                            id: currentSummary
                            anchors { left: parent.left; right: currentChevron.left; rightMargin: 8 }
                            spacing: 2
                            // "Current 0.4 kn, ↗ toward 204° T": the arrow where the water goes
                            // (up is north), as the wind's.
                            Flow {
                                width: parent.width
                                spacing: 6
                                Text {
                                    height: 28
                                    verticalAlignment: Text.AlignVCenter
                                    font.pixelSize: 19
                                    font.bold: true
                                    color: Theme.c("#1b1f24")
                                    text: explainPanel.app.currentWords(explainPanel.app.current)
                                }
                                Item {
                                    visible: explainPanel.app.currentMoving(explainPanel.app.current)
                                    width: 22; height: 28
                                    Shape {
                                        width: 22; height: 22
                                        anchors.centerIn: parent
                                        rotation: explainPanel.app.currentToward(explainPanel.app.current)
                                        preferredRendererType: Shape.CurveRenderer
                                        ShapePath {
                                            strokeColor: Theme.c("#1b1f24")
                                            strokeWidth: 2.5
                                            fillColor: "transparent"
                                            capStyle: ShapePath.RoundCap
                                            PathPolyline { path: [Qt.point(11, 21), Qt.point(11, 8)] }
                                        }
                                        ShapePath {
                                            strokeColor: Theme.c("#1b1f24")
                                            strokeWidth: 1
                                            fillColor: Theme.c("#1b1f24")
                                            joinStyle: ShapePath.RoundJoin
                                            PathPolyline { path: [Qt.point(11, 1), Qt.point(16.5, 10), Qt.point(5.5, 10), Qt.point(11, 1)] }
                                        }
                                    }
                                }
                                Text {
                                    visible: explainPanel.app.currentMoving(explainPanel.app.current)
                                    height: 28
                                    verticalAlignment: Text.AlignVCenter
                                    font.pixelSize: 19
                                    font.bold: true
                                    color: Theme.c("#1b1f24")
                                    text: "toward " + explainPanel.app.bearingText(explainPanel.app.currentToward(explainPanel.app.current))
                                }
                            }
                            Text {
                                width: parent.width
                                wrapMode: Text.WordWrap
                                font.pixelSize: 15
                                color: Theme.c("#1b1f24")
                                textFormat: Text.PlainText
                                text: explainPanel.app.current ? "Current station: " + explainPanel.app.current.name + ", "
                                      + (explainPanel.app.current.depth ? explainPanel.app.current.depth + " below the surface" : "near the surface") : ""
                            }
                            Text {
                                width: parent.width
                                wrapMode: Text.WordWrap
                                font.pixelSize: 15
                                color: Theme.c("#3d4650")
                                visible: text !== ""
                                text: explainPanel.app.current ? explainPanel.app.currentNextWords(explainPanel.app.current) : ""
                            }
                        }
                        Text {
                            id: currentChevron
                            anchors { right: parent.right; verticalCenter: parent.verticalCenter }
                            text: explainPanel.app.currentOpen ? "▲" : "▼"
                            font.pixelSize: 15
                            color: Theme.c("#5b6670")
                        }
                        TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: explainPanel.app.currentOpen = !explainPanel.app.currentOpen }
                    }
                    CurrentGraph {
                        app: explainPanel.app
                        visible: explainPanel.app.currentOpen
                        width: parent.width
                        height: 250
                        reading: explainPanel.app.current
                    }
                    Text {
                        width: parent.width
                        wrapMode: Text.WordWrap
                        font.pixelSize: 13
                        color: Theme.c("#3d4650")
                        // Only where it changes how the graph reads; "predictions, not for
                        // navigation" is in the first-run notice.
                        visible: explainPanel.app.currentOpen && !!explainPanel.app.current && explainPanel.app.current.estimated
                        text: "NOAA gives only the times and strengths in the circles; the curve between them is a guess."
                    }
                }
            }
            // Tide here (FR-ENV-001): the station and the height; opened, the day's curve and
            // the other stations nearby.
            Rectangle {
                id: tideCard
                visible: !!explainPanel.app.tideStation
                width: parent.width
                height: tideColumn.implicitHeight + 20
                radius: 8
                color: Theme.c("#e8f1fb")
                Column {
                    id: tideColumn
                    anchors { left: parent.left; right: parent.right; top: parent.top; margins: 10 }
                    spacing: 8
                    Item {
                        width: parent.width
                        height: tideSummary.implicitHeight
                        Column {
                            id: tideSummary
                            anchors { left: parent.left; right: tideChevron.left; rightMargin: 8 }
                            spacing: 2
                            // The charted depth or clearance with the tide, first.
                            Repeater {
                                model: explainPanel.app.tide ? explainPanel.app.tide.readings : []
                                Text {
                                    required property var modelData
                                    width: tideSummary.width
                                    wrapMode: Text.WordWrap
                                    font.pixelSize: 19
                                    font.bold: true
                                    color: Theme.c("#1b1f24")
                                    text: modelData
                                }
                            }
                            // With the station's map symbol, the "T" (ChartView's tide-stations
                            // layers), as the chart doesn't name it.
                            Row {
                                width: parent.width
                                spacing: 6
                                visible: !!explainPanel.app.tideStation
                                Rectangle {
                                    id: tideMark
                                    width: 20; height: 20; radius: 10
                                    color: Theme.mkeep("#0b6fa4")
                                    border.color: Theme.mkeep("#ffffff")
                                    border.width: 1.5
                                    Text {
                                        anchors.centerIn: parent
                                        text: "T"
                                        font.pixelSize: 13
                                        color: Theme.mkeep("#ffffff")
                                    }
                                }
                                Text {
                                    id: tideStationText
                                    width: parent.width - tideMark.width - parent.spacing
                                    wrapMode: Text.WordWrap
                                    font.pixelSize: 15
                                    color: Theme.c("#1b1f24")
                                    text: explainPanel.app.tideStation ? "Tide station: " + explainPanel.app.tideStation.name + ", " + explainPanel.app.nmText(explainPanel.app.tideStation.distance_m) : ""
                                }
                            }
                            Text {
                                width: parent.width
                                wrapMode: Text.WordWrap
                                // The headline on a station's own tap; else under the figures.
                                readonly property bool lead: !!explainPanel.app.tide && explainPanel.app.tide.readings.length === 0
                                font.pixelSize: lead ? 19 : 15
                                font.bold: lead
                                color: Theme.c("#1b1f24")
                                text: {
                                    const t = explainPanel.app.tide
                                    if (!t || t.height_m === undefined || t.height_m === null) return "—"
                                    return explainPanel.app.tideHeightText(t.height_m) + (t.next ? (t.next.high ? ", rising" : ", falling") : "")
                                }
                            }
                            Text {
                                width: parent.width
                                visible: !!explainPanel.app.tide && !!explainPanel.app.tide.next
                                font.pixelSize: 15
                                color: Theme.c("#3d4650")
                                text: {
                                    const n = explainPanel.app.tide ? explainPanel.app.tide.next : null
                                    return n ? (n.high ? "High " : "Low ") + explainPanel.app.tideHeightText(n.height_m) + " at " + explainPanel.app.dayAndTime(n.unix) : ""
                                }
                            }
                        }
                        Text {
                            id: tideChevron
                            anchors { right: parent.right; verticalCenter: parent.verticalCenter }
                            text: explainPanel.app.tideOpen ? "▲" : "▼"
                            font.pixelSize: 15
                            color: Theme.c("#5b6670")
                        }
                        TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: explainPanel.app.tideOpen = !explainPanel.app.tideOpen }
                    }
                    TideGraph {
                        app: explainPanel.app
                        visible: explainPanel.app.tideOpen
                        width: parent.width
                        height: 170
                        tide: explainPanel.app.tide
                    }
                    Text {
                        visible: explainPanel.app.tideOpen
                        width: parent.width
                        wrapMode: Text.WordWrap
                        font.pixelSize: 13
                        color: Theme.c("#3d4650")
                        text: "Heights above chart datum (the chart's depths are measured from it). A prediction: wind and pressure move the real tide."
                              + (explainPanel.app.tide && explainPanel.app.tide.follows ? " Worked out from " + explainPanel.app.tide.follows + "." : "")
                    }
                    // Nearest first and always in that order, the one in use selected, so a
                    // button stays where it is when another is chosen.
                    // Only one (a station itself was tapped): nothing to choose.
                    Repeater {
                        model: explainPanel.app.tideOpen && explainPanel.app.tide && explainPanel.app.tide.stations.length > 1 ? explainPanel.app.tide.stations : []
                        Rectangle {
                            id: stationRow
                            required property var modelData
                            readonly property bool inUse: !!explainPanel.app.tide && modelData.id === explainPanel.app.tide.chosen
                            width: tideColumn.width
                            height: 44
                            radius: 8
                            color: inUse ? Theme.c("#1e2a33") : "transparent"
                            border.color: inUse ? Theme.c("#1e2a33") : Theme.c("#8c96a0")
                            Text {
                                anchors { left: parent.left; right: parent.right; margins: 10; verticalCenter: parent.verticalCenter }
                                elide: Text.ElideRight
                                font.pixelSize: 15
                                color: stationRow.inUse ? Theme.c("#ffffff") : Theme.c("#1b1f24")
                                textFormat: Text.PlainText
                                text: modelData.name + ", " + explainPanel.app.nmText(modelData.distance_m)
                            }
                            TapHandler {
                                gesturePolicy: TapHandler.ReleaseWithinBounds
                                onTapped: {
                                    explainPanel.app.tideStationChosen = modelData.id
                                    explainPanel.app.askTide()
                                }
                            }
                        }
                    }
                }
            }
            // The wind forecast here at the time shown (FR-ENV-003, ADR-0010 §6): a card of its
            // own, as the tide's, not a line under the position.
            Rectangle {
                id: windCard
                visible: !!explainPanel.app.windHere
                width: parent.width
                height: windCardColumn.implicitHeight + 20
                radius: 8
                color: Theme.c("#eef3f8")
                Column {
                    id: windCardColumn
                    readonly property var w: explainPanel.app.windHere
                    anchors { left: parent.left; right: parent.right; top: parent.top; margins: 10 }
                    spacing: 2
                    Text {
                        width: parent.width
                        font.pixelSize: 15
                        color: Theme.c("#3d4650")
                        // The model and how far apart its points are.
                        text: "Wind forecast (" + (explainPanel.app.windHere && explainPanel.app.windHere.model ? explainPanel.app.windHere.model : "GFS")
                              + (explainPanel.app.windHere && explainPanel.app.windHere.resolution ? ", " + explainPanel.app.windHere.resolution : "") + ")"
                              + (explainPanel.app.windRoutePoint && explainPanel.app.windRoutePoint.arrival
                                 ? " on arrival, " + explainPanel.app.dayAndTime(explainPanel.app.windRoutePoint.arrival) : "")
                    }
                    // The speed with its color on the map beside it, and the way the wind
                    // blows as a small arrow, as the map's.
                    Flow {
                        width: windCardColumn.width
                        spacing: 8
                        Item {
                            width: 22; height: 28
                            Rectangle {
                                anchors.centerIn: parent
                                width: 22; height: 22; radius: 4
                                color: windCardColumn.w ? explainPanel.app.windBandColor(windCardColumn.w.kn) : "transparent"
                                border.width: 1
                                border.color: Theme.c("#40000000")
                            }
                        }
                        Text {
                            height: 28
                            verticalAlignment: Text.AlignVCenter
                            font.pixelSize: 19
                            font.bold: true
                            color: Theme.c("#1b1f24")
                            text: windCardColumn.w ? explainPanel.app.speedText(windCardColumn.w.kn) : ""
                        }
                        // Pointing where the wind goes (up is north), as the arrows on the map.
                        Item {
                            width: 22; height: 28
                        Shape {
                            width: 22; height: 22
                            anchors.centerIn: parent
                            rotation: windCardColumn.w ? windCardColumn.w.from_deg + 180 : 0
                            ShapePath {
                                strokeColor: Theme.c("#1b1f24")
                                strokeWidth: 2.5
                                fillColor: "transparent"
                                capStyle: ShapePath.RoundCap
                                PathPolyline { path: [Qt.point(11, 21), Qt.point(11, 8)] }
                            }
                            ShapePath {
                                strokeColor: Theme.c("#1b1f24")
                                strokeWidth: 1
                                fillColor: Theme.c("#1b1f24")
                                joinStyle: ShapePath.RoundJoin
                                PathPolyline { path: [Qt.point(11, 1), Qt.point(16.5, 10), Qt.point(5.5, 10), Qt.point(11, 1)] }
                            }
                        }
                        }
                        Text {
                            height: 28
                            verticalAlignment: Text.AlignVCenter
                            font.pixelSize: 19
                            font.bold: true
                            color: Theme.c("#1b1f24")
                            text: windCardColumn.w ? "from " + Math.round(windCardColumn.w.from_deg) % 360 + "° true" : ""
                        }
                        Text {
                            visible: !!windCardColumn.w && !!windCardColumn.w.gust_kn
                            height: 28
                            verticalAlignment: Text.AlignVCenter
                            font.pixelSize: 19
                            font.bold: true
                            color: Theme.c("#1b1f24")
                            text: windCardColumn.w && windCardColumn.w.gust_kn ? "gusts " + explainPanel.app.speedText(windCardColumn.w.gust_kn) : ""
                        }
                    }
                    Text {
                        width: parent.width
                        wrapMode: Text.WordWrap
                        font.pixelSize: 13
                        color: Theme.c("#5b6670")
                        text: explainPanel.app.windHere ? "NOAA forecast made " + explainPanel.app.agoText(explainPanel.app.windHere.made_unix) + "." : ""
                    }
                }
            }
            Text {
                visible: !!explainPanel.app.explained && explainPanel.app.explained.entries.length === 0 && !!explainPanel.app.explained.note
                width: parent.width
                wrapMode: Text.WordWrap
                font.pixelSize: 16
                color: Theme.c("#1b1f24")
                text: explainPanel.app.explained ? (explainPanel.app.explained.note || "") : ""
            }
            Repeater {
                model: explainPanel.app.explained ? explainPanel.app.explained.entries : []
                Row {
                    id: entry
                    required property var modelData
                    width: entries.width
                    spacing: 12
                    // Its symbol as on the chart (the chart set's sprite at 2x, shown at half size).
                    Item {
                        id: symbolBox
                        width: 44; height: 44
                        // In the chart's colors (dark mode has no symbols of its own), on a
                        // patch of the chart's water where the card is dark (as Android's).
                        readonly property var symbol: entry.modelData.icon
                            ? explainPanel.app.chartStyles.symbol(explainPanel.app.chartsetName, entry.modelData.icon, Theme.chart) : ({})
                        Rectangle {
                            visible: Theme.palette !== Theme.chart
                            anchors.fill: parent
                            radius: 8
                            color: Theme.m("#cfe2f1")
                        }
                        Image {
                            z: 1
                            visible: !!symbolBox.symbol.url
                            anchors.centerIn: parent
                            source: symbolBox.symbol.url || ""
                            sourceClipRect: Qt.rect(symbolBox.symbol.x || 0, symbolBox.symbol.y || 0,
                                                    symbolBox.symbol.width || 0, symbolBox.symbol.height || 0)
                            width: (symbolBox.symbol.width || 0) / 2
                            height: (symbolBox.symbol.height || 0) / 2
                        }
                        // A sample of how the object is drawn on the map: a boundary's colour
                        // and dashes, a bridge's grey, a pier's land colour, so it's clear what
                        // the words refer to. An area's symbol goes over it, as on the map.
                        // The core sends the day colours; Theme.c turns them for dusk and night.
                        Canvas {
                            id: swatchCanvas
                            readonly property var sw: entry.modelData.swatch
                            visible: !!sw
                            anchors.fill: parent
                            renderTarget: Canvas.Image
                            onSwChanged: requestPaint()
                            Connections {
                                target: Theme
                                function onPaletteChanged() { swatchCanvas.requestPaint() }
                            }
                            onPaint: {
                                const ctx = getContext("2d")
                                ctx.reset()
                                const s = sw
                                if (!s) return
                                const left = 5, right = width - 5, top = 11, bottom = height - 11
                                const lw = Math.max(1.5, s.width)
                                if (s.fill) {
                                    ctx.globalAlpha = s.fill_opacity
                                    ctx.fillStyle = Theme.m(s.fill)
                                    ctx.fillRect(left, top, right - left, bottom - top)
                                }
                                if (!s.line) return
                                ctx.globalAlpha = s.opacity
                                ctx.strokeStyle = Theme.m(s.line)
                                ctx.lineWidth = lw
                                // MapLibre's dashes are in line widths, as here.
                                ctx.setLineDash(s.dash.map(d => d * lw))
                                ctx.beginPath()
                                if (s.wave) {
                                    const mid = height / 2
                                    for (let x = left; x <= right; x += 1) {
                                        const y = mid + 4 * Math.sin((x - left) / (right - left) * 2 * Math.PI * 2.5)
                                        if (x === left) ctx.moveTo(x, y); else ctx.lineTo(x, y)
                                    }
                                } else if (s.shape === "line") {
                                    ctx.moveTo(left, height / 2)
                                    ctx.lineTo(right, height / 2)
                                } else {
                                    ctx.rect(left + lw / 2, top + lw / 2, right - left - lw, bottom - top - lw)
                                }
                                ctx.stroke()
                            }
                        }
                    }
                    Column {
                        width: entry.width - symbolBox.width - entry.spacing
                        spacing: 3
                        Text {
                            width: parent.width
                            wrapMode: Text.WordWrap
                            text: entry.modelData.title
                            font.pixelSize: 17
                            font.bold: true
                            color: entry.modelData.warning ? Theme.c("#b42318") : Theme.c("#1b1f24")
                        }
                        Text {
                            visible: !!entry.modelData.name
                            width: parent.width
                            wrapMode: Text.WordWrap
                            textFormat: Text.PlainText
                            text: "“" + (entry.modelData.name || "") + "”"
                            font.pixelSize: 15
                            color: Theme.c("#1b1f24")
                        }
                        // A bridge's clearance and mast check, boxed where it is seen first;
                        // under the clearance, what it is with the tide (FR-ENV-001). A line
                        // or pipe gets the box for that alone.
                        Rectangle {
                            id: calloutBox
                            readonly property var tideLines: {
                                const e = entry.modelData
                                const said = (e.callout || []).concat(e.lines || []).join(" ")
                                return (explainPanel.app.tide ? explainPanel.app.tide.clearances : [])
                                    .filter(c => c.what === e.title && said.includes(c.charted))
                                    .map(c => c.text)
                            }
                            readonly property var shown: {
                                const c = entry.modelData.callout || []
                                return c.slice(0, 1).concat(tideLines, c.slice(1))
                            }
                            visible: shown.length > 0
                            width: parent.width
                            height: callout.implicitHeight + 16
                            radius: 6
                            color: entry.modelData.warning ? Theme.c("#fdecea") : Theme.c("#e8f1fb")
                            border.color: entry.modelData.warning ? Theme.c("#b42318") : Theme.c("#2b6cb0")
                            Column {
                                id: callout
                                anchors { left: parent.left; right: parent.right; top: parent.top; margins: 8 }
                                spacing: 3
                                Repeater {
                                    model: calloutBox.shown
                                    Text {
                                        required property var modelData
                                        required property int index
                                        width: parent.width
                                        wrapMode: Text.WordWrap
                                        text: modelData
                                        font.pixelSize: index === 0 ? 17 : 15
                                        font.bold: index === 0
                                        color: Theme.c("#1b1f24")
                                    }
                                }
                            }
                        }
                        // A danger's depth with the tide, after the charted one (FR-ENV-001).
                        Repeater {
                            model: {
                                const lines = entry.modelData.lines
                                const extra = (explainPanel.app.tide ? explainPanel.app.tide.dangers : [])
                                    .filter(d => d.what === entry.modelData.title && lines.join(" ").includes(d.charted))
                                if (extra.length === 0) return lines
                                const at = lines.findIndex(l => l.includes(extra[0].charted))
                                return lines.slice(0, at + 1).concat(extra.map(d => d.text), lines.slice(at + 1))
                            }
                            Text {
                                required property var modelData
                                width: parent.width
                                wrapMode: Text.WordWrap
                                text: modelData
                                font.pixelSize: 15
                                color: Theme.c("#3d4650")
                            }
                        }
                    }
                }
            }
                // A suggested route (FR-NAV-015): worked out around shallow water,
                // dangers, low bridges and traffic lanes, from the boat or from the route's last route
                // point to here. Each way is a picture and a short label, no long wording; at the
                // end of the card, as they're always there.
                Column {
                    id: routeFrom
                    visible: !actions.onWp && !explainPanel.app.routeFollowing && explainPanel.app.shownChart.showRoute
                             && !explainPanel.app.boatTapped && (explainPanel.app.core.hasPosition || explainPanel.app.wps.length > 0)
                    width: entries.width
                    spacing: 10
                    Rectangle { width: parent.width; height: 1; color: Theme.c("#e1e6eb") }
                    component RouteFromButton: Rectangle {
                        id: fromButton
                        property bool fromBoat: true
                        property alias label: fromLabel.text
                        function choose() {
                            const at = explainPanel.app.tapAt
                            explainPanel.app.core.suggestRouteOpen(fromButton.fromBoat, at[0], at[1])
                            explainPanel.app.tapAt = null
                        }
                        activeFocusOnTab: true
                        Accessible.role: Accessible.Button
                        Accessible.name: label
                        Accessible.onPressAction: choose()
                        Keys.onSpacePressed: choose()
                        Keys.onReturnPressed: choose()
                        Keys.onEnterPressed: choose()
                        Rectangle {
                            anchors { fill: parent; margins: -4 }
                            radius: 16
                            visible: fromButton.activeFocus
                            color: "transparent"
                            border.width: 2
                            border.color: Theme.keep("#2563eb")
                        }
                        width: (routeFrom.width - 10) / 2
                        height: 80
                        radius: 12
                        color: fromTap.pressed ? Theme.c("#d8dee4") : fromBoat ? Theme.c("#fff1e8") : Theme.c("#e9effc")
                        // From here to the tapped place: the boat's arrow or the route point, a dashed
                        // way, and the place's ring.
                        Shape {
                            id: fromArt
                            width: 120; height: 44
                            scale: 0.75
                            anchors { horizontalCenter: parent.horizontalCenter; top: parent.top; topMargin: 6 }
                            preferredRendererType: Shape.CurveRenderer
                            readonly property color ink: fromButton.fromBoat ? Theme.keep("#ea580c") : explainPanel.app.routeColour
                            ShapePath {
                                strokeColor: fromArt.ink
                                strokeWidth: 3
                                strokeStyle: ShapePath.DashLine
                                dashPattern: [2, 1.6]
                                fillColor: "transparent"
                                capStyle: ShapePath.RoundCap
                                startX: 30; startY: 24
                                PathCubic { x: 94; y: 22; control1X: 55; control1Y: 6; control2X: 70; control2Y: 40 }
                            }
                            // The boat: an arrowhead, as on the chart.
                            ShapePath {
                                strokeColor: fromButton.fromBoat ? Theme.keep("#7a1d12") : "transparent"
                                strokeWidth: 1.2
                                fillColor: fromButton.fromBoat ? Theme.keep("#d93a26") : "transparent"
                                startX: 14; startY: 8
                                PathLine { relativeX: -9; relativeY: 26 }
                                PathLine { relativeX: 9; relativeY: -6 }
                                PathLine { relativeX: 9; relativeY: 6 }
                                PathLine { relativeX: -9; relativeY: -26 }
                            }
                            // The place: a ring with ticks, as the tap's ring.
                            ShapePath {
                                strokeColor: Theme.c("#1b1f24")
                                strokeWidth: 2
                                fillColor: "transparent"
                                PathAngleArc { centerX: 106; centerY: 22; radiusX: 10; radiusY: 10; startAngle: 0; sweepAngle: 360 }
                                PathMove { x: 106; y: 7 } PathLine { x: 106; y: 13 }
                                PathMove { x: 106; y: 31 } PathLine { x: 106; y: 37 }
                                PathMove { x: 91; y: 22 } PathLine { x: 97; y: 22 }
                                PathMove { x: 115; y: 22 } PathLine { x: 121; y: 22 }
                            }
                        }
                        // The route point it starts from, numbered.
                        Rectangle {
                            visible: !fromButton.fromBoat
                            x: fromArt.x + 17; y: fromArt.y + 14
                            width: 18; height: 18; radius: 9
                            color: explainPanel.app.routeColour
                            Text { anchors.centerIn: parent; text: explainPanel.app.wps.length; font.pixelSize: 11; font.bold: true; color: Theme.keep("#ffffff") }
                        }
                        Text {
                            id: fromLabel
                            anchors { horizontalCenter: parent.horizontalCenter; bottom: parent.bottom; bottomMargin: 10 }
                            font.pixelSize: 15; font.bold: true; color: Theme.c("#1b1f24")
                        }
                        TapHandler {
                            id: fromTap
                            gesturePolicy: TapHandler.ReleaseWithinBounds
                            onTapped: fromButton.choose()
                        }
                    }
                    Row {
                        spacing: 10
                        RouteFromButton { visible: explainPanel.app.core.hasPosition; fromBoat: true; label: "Route from boat" }
                        RouteFromButton { visible: explainPanel.app.wps.length > 0; fromBoat: false; label: "Continue route" }
                    }
                }
        }
    }
}
