// The strip's card (as Android's StripCard.kt): every figure, in panels, each group a gray panel
// with lines between its figures, its name a small label above; Stop while following. Opened by a
// tap on the strip (ChartView speedChip); Main.qml places it under the strip and closes it on a
// tap beside it.

import QtQuick

Rectangle {
    id: stripCard
    // Main.qml: the strip's figures (stripFigures), the route and its units, stripCardOpen.
    required property var app
    // As tall as its figures; Main.qml caps it to the room under the strip.
    readonly property real fullHeight: stripCardColumn.implicitHeight + 16 + (stripStop.visible ? stripStop.height + 14 : 0)

    radius: 16
    color: Theme.c("#ffffff")
    border.color: Theme.c("#33000000")
    MouseArea { anchors.fill: parent; onWheel: wheel => wheel.accepted = true }
    readonly property var r: stripCard.app.route || {}
    readonly property var f: stripCard.app.stripFigures
    readonly property bool hasNext: stripCard.app.routeFollowing && r.next !== undefined && r.next !== null
    Flickable {
        anchors { fill: parent; margins: 12; topMargin: 2; bottomMargin: stripStop.visible ? stripStop.height + 26 : 14 }
        clip: true
        contentHeight: stripCardColumn.implicitHeight
        interactive: contentHeight > height
        boundsBehavior: Flickable.StopAtBounds
        Column {
            id: stripCardColumn
            width: parent.width
            StripGroup {
                text: "The boat"
                rows: [
                    ["Speed", stripCard.f.speed ? stripCard.f.speed.text + " " + stripCard.f.speed.unit : "—"],
                    stripCard.f.course ? [stripCard.f.course.name, stripCard.f.course.text] : null,
                    stripCard.f.depth ? ["Depth", stripCard.f.depth.text + " " + stripCard.f.depth.unit] : null,
                    stripCard.f.wind ? ["Wind", stripCard.f.wind.text + " " + stripCard.f.wind.unit] : null
                ].filter(x => !!x)
            }
            StripGroup {
                visible: stripCard.hasNext
                point: stripCard.hasNext ? stripCard.r.next + 1 : 0
                text: stripCard.hasNext ? "To route point " + (stripCard.r.next + 1) : ""
                rows: !stripCard.hasNext ? [] : [
                    stripCard.r.to_next && Strip.known(stripCard.r.to_next.distance_m) ? ["Distance", stripCard.app.nmText(stripCard.r.to_next.distance_m)] : null,
                    ["Time", Strip.known(stripCard.r.next_eta_s) ? stripCard.app.durationText(stripCard.r.next_eta_s) : "—"],
                    stripCard.r.to_next && Strip.known(stripCard.r.to_next.bearing_deg) ? ["Bearing", stripCard.app.bearingText(stripCard.r.to_next.bearing_deg)] : null,
                    ["Velocity made good", Strip.known(stripCard.r.vmg_knots) ? stripCard.app.speedText(stripCard.r.vmg_knots) : "—"]
                ].filter(x => !!x)
            }
            StripGroup {
                visible: stripCard.app.routeFollowing && Strip.known(stripCard.r.remaining_m)
                flag: true
                text: "To the end"
                rows: !visible ? [] : [
                    ["Distance", stripCard.app.nmText(stripCard.r.remaining_m)],
                    ["Arrives", Strip.known(stripCard.r.final_eta_s) ? stripCard.app.clockText(stripCard.r.final_eta_s) : "—"]
                ]
            }
        }
    }
    // Following: Stop, the route bar's place while the strip shows; kept
    // in sight at the bottom, under what scrolls.
    RouteBarButton {
        id: stripStop
        visible: stripCard.app.routeFollowing
        anchors { left: parent.left; right: parent.right; bottom: parent.bottom; margins: 14 }
        color: Theme.keep("#b42318")
        text: "Stop"
        strong: true
        ink: Theme.keep("#ffffff")
        onClicked: {
            stripCard.app.stripCardOpen = false
            stripCard.app.core.routeFollow(false)
        }
    }
    component StripGroup: Column {
        id: stripGroup
        property alias text: groupText.text
        property int point: 0
        property bool flag: false
        property var rows: []
        width: stripCardColumn.width
        Row {
            leftPadding: 4
            topPadding: 12
            bottomPadding: 6
            spacing: 8
            StripPoint { visible: stripGroup.point > 0; number: stripGroup.point; anchors.verticalCenter: parent.verticalCenter }
            StripFlag { visible: stripGroup.flag; anchors.verticalCenter: parent.verticalCenter }
            Text {
                id: groupText
                anchors.verticalCenter: parent.verticalCenter
                font.pixelSize: 12
                font.bold: true
                font.capitalization: Font.AllUppercase
                font.letterSpacing: 0.8
                color: Theme.c("#4a5560")
            }
        }
        Rectangle {
            width: parent.width
            height: groupRows.implicitHeight
            radius: 14
            color: Theme.c("#f1f4f6")
            Column {
                id: groupRows
                x: 12
                width: parent.width - 24
                Repeater {
                    model: rows
                    Item {
                        required property var modelData
                        required property int index
                        width: groupRows.width
                        height: 44
                        Rectangle { visible: index > 0; width: parent.width; height: 1; color: Theme.c("#dfe4e8") }
                        Text {
                            anchors { left: parent.left; verticalCenter: parent.verticalCenter }
                            text: modelData[0]
                            font.pixelSize: 16
                            color: Theme.c("#1b1f24")
                        }
                        Text {
                            anchors { right: parent.right; verticalCenter: parent.verticalCenter }
                            text: modelData[1]
                            font.pixelSize: 20
                            font.bold: true
                            color: Theme.c("#1b1f24")
                        }
                    }
                }
            }
        }
    }
}
