// A suggested route (FR-NAV-015), first step: the values it will use, each with where it comes
// from and −/+ to change it for this route, and what the charts measure depths and clearances
// from (plain words, the datum in brackets). Plan route works it out in the core, which puts it
// on the chart as the route (SuggestCard.qml); while it works, and if it fails, this says so.
import QtQuick
import QtQuick.Shapes

Rectangle {
    id: suggestDialog
    required property var app
    // The dialog's values, in metres: the core's (the boat's settings, or as last chosen).
    property real depth: 0
    property real mast: 0
    property real margin: 30
    property bool lanes: true
    // Set to the core's values each time it asks again.
    readonly property string stage: app.suggestStage
    onStageChanged: {
        if (stage === "ask") {
            depth = app.suggest.safety_depth
            mast = app.suggest.mast_height
            // On a round number in the unit shown: 100 ft, not 98 ft for 30 m.
            margin = stepped(app.suggest.margin_m, 0, app.heightU, marginStep)
            lanes = app.suggest.avoid_lanes
        }
    }
    // A step of a length shown in unit `u`, landing on a round value there.
    function stepped(value, direction, u, step) {
        const shown = value * u.factor
        return Math.max(0, Math.round((shown + direction * step) / step) * step / u.factor)
    }
    // The margin steps by 5 m, or 10 ft.
    readonly property real marginStep: app.heightsInMetres ? 5 : 10
    function problemText(p) {
        switch (p) {
        case "no_way": return "There's no way through with these values. Try a smaller depth or distance from dangers, or check the mast height."
        case "too_far": return "That's too far for one route (over 100 nm). Add a route point partway, then route from it."
        case "no_chart_at_start": return "There's no chart where the route starts. Install charts for that area first."
        case "no_chart_at_end": return "There's no chart at the place you tapped. Install charts for that area first."
        case "no_charts": return "There are no charts on this device yet."
        case "no_position": return "The boat's position isn't known yet."
        case "no_route": return "There's no route point to start from."
        case "following": return "Stop following the route first."
        default: return "No route could be calculated."
        }
    }

    color: Theme.keep("#66000000")
    TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds }
    Rectangle {
        anchors.centerIn: parent
        width: Math.min(560, parent.width - 32)
        height: Math.min(parent.height - 24, suggestColumn.implicitHeight + 40)
        radius: 16
        color: Theme.c("#ffffff")
        TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds }
        MouseArea { anchors.fill: parent; acceptedButtons: Qt.NoButton; onWheel: wheel => wheel.accepted = true }
        Flickable {
            anchors { fill: parent; margins: 20 }
            contentHeight: suggestColumn.implicitHeight
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            Column {
                id: suggestColumn
                width: parent.width
                spacing: 12
                readonly property bool working: suggestDialog.app.suggestStage === "working"
                // Failed for a reason other values can't fix: only Close.
                readonly property bool stuck: suggestDialog.app.suggestStage === "failed" && suggestDialog.app.suggest.problem !== "no_way"
                Item {
                    width: parent.width
                    height: 40
                    Text {
                        anchors.verticalCenter: parent.verticalCenter
                        text: "Suggested route"; font.pixelSize: 22; font.bold: true; color: Theme.c("#1b1f24")
                    }
                    Rectangle {
                        anchors { right: parent.right; rightMargin: -10; verticalCenter: parent.verticalCenter }
                        width: 48; height: 48; radius: 24
                        color: suggestCloseTap.pressed ? Theme.c("#1a000000") : "transparent"
                        Text { anchors.centerIn: parent; text: "✕"; font.pixelSize: 22; color: Theme.c("#1b1f24") }
                        TapHandler { id: suggestCloseTap; gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: suggestDialog.app.core.suggestRouteClose() }
                    }
                }
                Text {
                    visible: !suggestColumn.stuck
                    width: parent.width
                    wrapMode: Text.WordWrap
                    font.pixelSize: 15
                    color: Theme.c("#5b6670")
                    text: (suggestDialog.app.suggest.from_boat ? "From the boat" : "From route point " + suggestDialog.app.wps.length)
                          + " to the place you tapped, " + suggestDialog.app.nmText(suggestDialog.app.suggest.distance_m || 0)
                          + " away. OpenWater will plan around these:"
                }
                // One row each: a picture, what it means for the route and where the value
                // comes from, and −/+ (or a switch).
                component SuggestRow: Item {
                    id: row
                    property string title
                    property string source
                    property string value
                    property bool stepper: true
                    property bool switchOn: false
                    property string art
                    signal less()
                    signal more()
                    signal toggled()
                    width: suggestColumn.width
                    height: Math.max(64, rowText.implicitHeight + 20)
                    visible: !suggestColumn.stuck
                    Rectangle { width: parent.width; height: 1; color: Theme.c("#e1e6eb") }
                    Item {
                        id: rowArt
                        width: 36; height: 36
                        anchors.verticalCenter: parent.verticalCenter
                        // Water at a depth: the surface and an arrow down.
                        Shape {
                            anchors.fill: parent
                            visible: row.art === "depth"
                            preferredRendererType: Shape.CurveRenderer
                            ShapePath {
                                strokeColor: Theme.keep("#5b8fc9"); strokeWidth: 2; fillColor: "transparent"
                                startX: 4; startY: 10
                                PathLine { x: 32; y: 10 }
                            }
                            ShapePath {
                                strokeColor: Theme.c("#1b1f24"); strokeWidth: 2; fillColor: "transparent"
                                startX: 18; startY: 10
                                PathLine { x: 18; y: 30 }
                                PathMove { x: 13; y: 25 } PathLine { x: 18; y: 30 } PathLine { x: 23; y: 25 }
                            }
                        }
                        // A mast under a bridge.
                        Shape {
                            anchors.fill: parent
                            visible: row.art === "mast"
                            preferredRendererType: Shape.CurveRenderer
                            ShapePath {
                                strokeColor: Theme.c("#1b1f24"); strokeWidth: 3; fillColor: "transparent"
                                startX: 2; startY: 6
                                PathLine { x: 34; y: 6 }
                            }
                            ShapePath {
                                strokeColor: Theme.c("#1b1f24"); strokeWidth: 2; fillColor: "transparent"
                                startX: 18; startY: 31
                                PathLine { x: 18; y: 12 }
                                PathLine { x: 27; y: 26 }
                                PathLine { x: 18; y: 26 }
                                PathMove { x: 9; y: 31 } PathLine { x: 27; y: 31 }
                            }
                        }
                        // A danger in a dashed ring.
                        Shape {
                            anchors.fill: parent
                            visible: row.art === "margin"
                            preferredRendererType: Shape.CurveRenderer
                            ShapePath {
                                strokeColor: Theme.keep("#ea580c"); strokeWidth: 2; fillColor: "transparent"
                                strokeStyle: ShapePath.DashLine; dashPattern: [2, 1.5]
                                PathAngleArc { centerX: 18; centerY: 18; radiusX: 15; radiusY: 15; startAngle: 0; sweepAngle: 360 }
                            }
                            ShapePath {
                                strokeColor: Theme.c("#1b1f24"); strokeWidth: 2; fillColor: "transparent"
                                startX: 13; startY: 13
                                PathLine { x: 23; y: 23 }
                                PathMove { x: 23; y: 13 } PathLine { x: 13; y: 23 }
                            }
                        }
                        // A lane's edges and a route across it.
                        Shape {
                            anchors.fill: parent
                            visible: row.art === "lanes"
                            preferredRendererType: Shape.CurveRenderer
                            ShapePath {
                                strokeColor: Theme.keep("#c0479b"); strokeWidth: 2; fillColor: "transparent"
                                strokeStyle: ShapePath.DashLine; dashPattern: [2.5, 2]
                                startX: 9; startY: 2
                                PathLine { x: 17; y: 34 }
                                PathMove { x: 21; y: 2 } PathLine { x: 29; y: 34 }
                            }
                            ShapePath {
                                strokeColor: suggestDialog.app.routeColour; strokeWidth: 2.5; fillColor: "transparent"
                                startX: 2; startY: 22
                                PathLine { x: 34; y: 14 }
                            }
                        }
                    }
                    Column {
                        id: rowText
                        anchors { left: rowArt.right; leftMargin: 14; right: rowControl.visible ? rowControl.left : rowSwitch.left; rightMargin: 10; verticalCenter: parent.verticalCenter }
                        spacing: 2
                        Text { width: parent.width; wrapMode: Text.WordWrap; text: row.title; font.pixelSize: 16; font.bold: true; color: Theme.c("#1b1f24") }
                        Text { width: parent.width; wrapMode: Text.WordWrap; text: row.source; font.pixelSize: 13; color: Theme.c("#5b6670") }
                    }
                    Row {
                        id: rowControl
                        visible: row.stepper
                        anchors { right: parent.right; verticalCenter: parent.verticalCenter }
                        spacing: 6
                        SettingsPage.RoundButton { width: 44; height: 44; radius: 22; text: "−"; autoRepeat: true; enabled: !suggestColumn.working; onClicked: row.less() }
                        Text {
                            anchors.verticalCenter: parent.verticalCenter
                            width: 70
                            horizontalAlignment: Text.AlignHCenter
                            text: row.value; font.pixelSize: 17; font.bold: true; color: Theme.c("#1b1f24")
                        }
                        SettingsPage.RoundButton { width: 44; height: 44; radius: 22; text: "+"; autoRepeat: true; enabled: !suggestColumn.working; onClicked: row.more() }
                    }
                    SettingsPage.Switch {
                        id: rowSwitch
                        visible: !row.stepper
                        anchors { right: parent.right; verticalCenter: parent.verticalCenter }
                        on: row.switchOn
                        onToggled: if (!suggestColumn.working) row.toggled()
                    }
                }
                SuggestRow {
                    art: "depth"
                    title: "Water at least " + suggestDialog.app.boatText(suggestDialog.depth) + " deep"
                    source: Math.abs(suggestDialog.depth - suggestDialog.app.safetyDepth) < 0.005
                            ? "Safety depth, from Settings, Boat"
                            : "Changed for this route (Settings, Boat: " + suggestDialog.app.boatText(suggestDialog.app.safetyDepth) + ")"
                    value: suggestDialog.app.boatText(suggestDialog.depth)
                    onLess: suggestDialog.depth = suggestDialog.stepped(suggestDialog.depth, -1, suggestDialog.app.heightU, suggestDialog.app.heightsInMetres ? 0.5 : 1)
                    onMore: suggestDialog.depth = suggestDialog.stepped(suggestDialog.depth, 1, suggestDialog.app.heightU, suggestDialog.app.heightsInMetres ? 0.5 : 1)
                }
                SuggestRow {
                    art: "mast"
                    readonly property real setting: suggestDialog.app.core.settings["boat.mast_height"] ?? 0
                    title: suggestDialog.mast > 0 ? "Under bridges and lines, mast " + suggestDialog.app.boatText(suggestDialog.mast)
                                                  : "Bridges and lines not checked"
                    source: Math.abs(suggestDialog.mast - setting) >= 0.005
                            ? "Changed for this route (Settings, Boat: " + (setting > 0 ? suggestDialog.app.boatText(setting) : "not set") + ")"
                            : suggestDialog.mast > 0 ? "Mast height, from Settings, Boat" : "No mast height in Settings, Boat"
                    value: suggestDialog.mast > 0 ? suggestDialog.app.boatText(suggestDialog.mast) : "—"
                    onLess: suggestDialog.mast = suggestDialog.stepped(suggestDialog.mast, -1, suggestDialog.app.heightU, suggestDialog.app.heightsInMetres ? 0.5 : 1)
                    onMore: suggestDialog.mast = suggestDialog.stepped(suggestDialog.mast, 1, suggestDialog.app.heightU, suggestDialog.app.heightsInMetres ? 0.5 : 1)
                }
                SuggestRow {
                    art: "margin"
                    title: "Keep " + suggestDialog.app.unitText("whole_height", suggestDialog.margin) + " from dangers and shore"
                    source: Math.abs(suggestDialog.margin - 30) < 0.5 ? "OpenWater's choice; less in a narrow passage"
                                                                     : "Changed for this route; less in a narrow passage"
                    value: suggestDialog.app.unitText("whole_height", suggestDialog.margin)
                    onLess: suggestDialog.margin = suggestDialog.stepped(suggestDialog.margin, -1, suggestDialog.app.heightU, suggestDialog.marginStep)
                    onMore: suggestDialog.margin = Math.min(500, suggestDialog.stepped(suggestDialog.margin, 1, suggestDialog.app.heightU, suggestDialog.marginStep))
                }
                SuggestRow {
                    art: "lanes"
                    stepper: false
                    switchOn: suggestDialog.lanes
                    title: suggestDialog.lanes ? "Stay out of shipping lanes" : "Shipping lanes allowed"
                    source: suggestDialog.lanes ? "Crosses them straight across where it must" : "The route may run along them"
                    onToggled: suggestDialog.lanes = !suggestDialog.lanes
                }
                Rectangle { visible: !suggestColumn.stuck; width: parent.width; height: 1; color: Theme.c("#e1e6eb") }
                Text {
                    visible: !suggestColumn.stuck
                    width: parent.width
                    wrapMode: Text.WordWrap
                    font.pixelSize: 14
                    color: Theme.c("#5b6670")
                    text: "Depths are as charted"
                          + ((suggestDialog.app.suggest.depth_datum || []).length ? ", at " + suggestDialog.app.suggestDatums(suggestDialog.app.suggest.depth_datum) : "")
                          + ((suggestDialog.app.suggest.height_datum || []).length && suggestDialog.mast > 0
                             ? ". Bridge and cable clearances are at " + suggestDialog.app.suggestDatums(suggestDialog.app.suggest.height_datum) : "")
                          + ". The tide isn't added. Changes to the numbers are for this route only; the shipping lanes choice is remembered."
                }
                Text {
                    visible: suggestDialog.app.suggestStage === "failed"
                    width: parent.width
                    wrapMode: Text.WordWrap
                    font.pixelSize: 15
                    font.bold: true
                    color: Theme.c("#b42318")
                    text: suggestDialog.problemText(suggestDialog.app.suggest.problem)
                }
                Row {
                    anchors.right: parent.right
                    spacing: 10
                    RouteBarButton {
                        color: Theme.c("#ffffff")
                        border.color: Theme.c("#1e2a33")
                        border.width: 1.5
                        text: suggestColumn.stuck ? "Close" : "Cancel"
                        ink: Theme.c("#1e2a33")
                        onClicked: suggestDialog.app.core.suggestRouteClose()
                    }
                    RouteBarButton {
                        visible: !suggestColumn.stuck
                        color: suggestColumn.working ? Theme.c("#c3cbd2") : Theme.keep("#ea580c")
                        text: suggestColumn.working ? "Calculating…" : "Plan route"
                        strong: true
                        ink: Theme.keep("#ffffff")
                        onClicked: if (!suggestColumn.working)
                            suggestDialog.app.core.suggestRoutePlan(suggestDialog.depth, suggestDialog.mast, suggestDialog.margin, suggestDialog.lanes)
                    }
                }
            }
        }
    }
}
