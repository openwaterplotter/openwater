// The route bar: at the top of the chart while there's a route
// and it isn't being followed: its size, how long it takes at the planning speed, Settings and
// Follow. Main.qml places it (beside the strip when they fit) and gives it its room.
import QtQuick

Rectangle {
    id: routeBar
    // Main.qml: route, wps, routePlan, the time and unit texts, estimatesOpen, shownChart.
    required property var app
    // The width Main.qml has for it: the top lane less its margins.
    property real room
    // The wide layout's width, for placing it beside the strip.
    readonly property real wideWidth: routeBarRow.implicitWidth + 64
    // What the wide layout needs decides between it and the narrow one (the small screens, or
    // the tap panel open beside it), where the text wraps above the buttons.
    // The wide row keeps its size while hidden (opacity, not visible) to measure that.
    // Back to the wide one only with room to spare: a digit more in its times doesn't switch it
    // to and fro.
    readonly property real spare: room - routeBarRow.implicitWidth - 40
    property bool narrow: false
    onSpareChanged: narrow = spare < (narrow ? 30 : 0)
    width: narrow ? room : Math.min(room, wideWidth)
    height: narrow ? narrowPlan.implicitHeight + 24 : routeBarRow.implicitHeight + 28
    radius: 12
    color: Theme.c("#ffffff")
    border.color: Theme.c("#33000000")
    TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds }
    MouseArea { anchors.fill: parent; acceptedButtons: Qt.NoButton; onWheel: wheel => wheel.accepted = true }
    readonly property var r: routeBar.app.route
    // The route's size, and at the boat's planning speed and fuel burn (the Settings button)
    // how long it takes, when you'd arrive if you left now, and the fuel. The boat's actual
    // speed isn't used until following.
    readonly property string planSize: routeBar.app.wps.length === 1 ? "1 route point"
        : routeBar.app.wps.length + " route points · " + routeBar.app.nmText((routeBar.app.route.legs || []).reduce((a, l) => a + l.distance_m, 0))
    readonly property bool hasPlan: r.plan_s !== undefined && r.plan_s !== null
    // With the timeline open or a leave time ahead: when it leaves and arrives, following the
    // grip as it moves. It says what the grip does.
    readonly property var trip: routeBar.app.core.routePlan
    readonly property bool hasLeave: !!trip.arrive_unix && (routeBar.app.timeBarOpen || trip.leave_unix > routeBar.app.clockNow / 1000 + 60)
    readonly property string planEstimate: !hasPlan ? ""
        : (hasLeave ? "Leave " + routeBar.app.dayAndTime(trip.leave_unix + routeBar.app.planShift)
                      + " · Arrive " + routeBar.app.dayAndTime(trip.arrive_unix + routeBar.app.planShift)
                    : routeBar.app.durationText(r.plan_s) + " · ETA " + routeBar.app.clockText(r.plan_s))
          + (r.plan_fuel_l !== undefined && r.plan_fuel_l !== null ? " · " + routeBar.app.fuelText(r.plan_fuel_l) : "")
    function follow() {
        // The selection stays: a route point picked while following can be
        // edited (deleted, moved) as soon as following stops.
        routeBar.app.core.routeFollow(true)
        // To the boat too, close enough to see around it, as the follow
        // button does.
        if (routeBar.app.core.hasPosition) routeBar.app.shownChart.followAgain()
    }
    Row {
        id: routeBarRow
        anchors.centerIn: parent
        spacing: 36
        opacity: routeBar.narrow ? 0 : 1
        enabled: !routeBar.narrow
        Column {
            anchors.verticalCenter: parent.verticalCenter
            spacing: 4
            Text { text: routeBar.planSize; font.pixelSize: 15; color: Theme.c("#1b1f24") }
            Text { visible: routeBar.hasPlan; text: routeBar.planEstimate; font.pixelSize: 14; color: Theme.c("#5b6670") }
        }
        RouteBarButton {
            anchors.verticalCenter: parent.verticalCenter
            color: Theme.c("#ffffff")
            border.color: Theme.c("#1e2a33")
            border.width: 1.5
            text: "Settings"
            ink: Theme.c("#1e2a33")
            onClicked: routeBar.app.estimatesOpen = true
        }
        RouteBarButton {
            anchors.verticalCenter: parent.verticalCenter
            color: routeBar.app.routeColour
            text: "Follow"
            strong: true
            ink: Theme.keep("#ffffff")
            onClicked: routeBar.follow()
        }
    }
    // The narrow layout: the words wrap above the two buttons.
    Column {
        id: narrowPlan
        visible: routeBar.narrow
        anchors { left: parent.left; right: parent.right; top: parent.top; margins: 12 }
        spacing: 8
        Text { width: parent.width; wrapMode: Text.WordWrap; text: routeBar.planSize; font.pixelSize: 15; color: Theme.c("#1b1f24") }
        Text { width: parent.width; wrapMode: Text.WordWrap; visible: routeBar.hasPlan; text: routeBar.planEstimate; font.pixelSize: 14; color: Theme.c("#5b6670") }
        Row {
            spacing: 12
            RouteBarButton {
                color: Theme.c("#ffffff")
                border.color: Theme.c("#1e2a33")
                border.width: 1.5
                text: "Settings"
                ink: Theme.c("#1e2a33")
                onClicked: routeBar.app.estimatesOpen = true
            }
            RouteBarButton {
                color: routeBar.app.routeColour
                text: "Follow"
                strong: true
                ink: Theme.keep("#ffffff")
                onClicked: routeBar.follow()
            }
        }
    }
}
