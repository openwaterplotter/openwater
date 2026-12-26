// Man overboard (FR-NAV-010, mob.rs): the way back to the mark and how long it's been, large
// enough to read from the helm; the position, to read out over the radio; and Cancel. In the tap
// card's place on the Chart page (Main.qml), which also keeps the boat and the mark in view.
import QtQuick

Rectangle {
    id: mobCard
    // Main.qml: units and words (mobDistance, mobElapsed, mobAge, bearingText, positionText,
    // timeOfDay), and the core.
    required property var app
    // The core's `alarm.mob`; null: none.
    property var mob: null
    readonly property var m: mob || ({})
    readonly property bool placed: m.lat !== undefined && m.lat !== null
    // The room it has. Short of it (a small screen), it's tighter.
    property real room: 1000
    readonly property bool tight: room < 320
    height: head.height + body.implicitHeight + (tight ? 20 : 28)
    radius: 16
    color: Theme.c("#ffffff")
    border.color: Theme.c("#33000000")
    // Taps on the card stay on it, not on the map below.
    TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds }
    MouseArea { anchors.fill: parent; acceptedButtons: Qt.NoButton; onWheel: wheel => wheel.accepted = true }

    Rectangle {
        id: head
        anchors { left: parent.left; right: parent.right; top: parent.top }
        height: mobCard.tight ? 46 : 56
        topLeftRadius: mobCard.radius
        topRightRadius: mobCard.radius
        color: Theme.keep("#c4231a")
        Text {
            anchors { left: parent.left; leftMargin: 18; right: elapsed.left; rightMargin: 10; verticalCenter: parent.verticalCenter }
            text: "Man overboard"
            fontSizeMode: Text.HorizontalFit
            minimumPixelSize: 14
            font.pixelSize: 23
            font.bold: true
            color: Theme.keep("#ffffff")
        }
        Text {
            id: elapsed
            anchors { right: parent.right; rightMargin: 18; verticalCenter: parent.verticalCenter }
            text: mobCard.app.mobElapsed(mobCard.m.elapsed_s)
            font.pixelSize: 27
            font.bold: true
            color: Theme.keep("#ffffff")
        }
    }
    Column {
        id: body
        anchors { left: parent.left; right: parent.right; top: head.bottom; leftMargin: 18; rightMargin: 18
                  topMargin: mobCard.tight ? 6 : 12 }
        spacing: mobCard.tight ? 6 : 12
        Row {
            width: parent.width
            Repeater {
                model: [{ "name": "Distance back", "text": mobCard.app.mobDistance(mobCard.m.distance_m) },
                        { "name": "Bearing back", "text": typeof mobCard.m.bearing_deg === "number" ? mobCard.app.bearingText(mobCard.m.bearing_deg) : "—" }]
                Column {
                    required property var modelData
                    width: body.width / 2
                    Text {
                        width: parent.width
                        horizontalAlignment: Text.AlignHCenter
                        text: parent.modelData.name
                        font.pixelSize: 16
                        color: Theme.c("#4d5a64")
                    }
                    Text {
                        width: parent.width - 8
                        anchors.horizontalCenter: parent.horizontalCenter
                        horizontalAlignment: Text.AlignHCenter
                        text: parent.modelData.text
                        fontSizeMode: Text.HorizontalFit
                        minimumPixelSize: 20
                        font.pixelSize: mobCard.tight ? 38 : 48
                        font.bold: true
                        color: Theme.c("#14191e")
                    }
                }
            }
        }
        Rectangle { width: parent.width; height: 1; color: Theme.c("#d6dce0") }
        Column {
            width: parent.width
            spacing: 2
            Text {
                width: parent.width
                wrapMode: Text.WordWrap
                text: {
                    const at = mobCard.app.timeOfDay(mobCard.m.since || 0)
                    if (!mobCard.placed) return "Went overboard at " + at + ". There was no position to mark."
                    const age = mobCard.m.position_age_s
                    return typeof age === "number"
                        ? "Went overboard near here, " + at + " (position " + mobCard.app.mobAge(age) + " old)"
                        : "Went overboard here, " + at
                }
                font.pixelSize: 16
                color: Theme.c("#4d5a64")
            }
            Text {
                visible: mobCard.placed
                width: parent.width
                text: mobCard.placed ? mobCard.app.positionText(mobCard.m.lat, mobCard.m.lon) : ""
                fontSizeMode: Text.HorizontalFit
                minimumPixelSize: 14
                font.pixelSize: 21
                font.bold: true
                color: Theme.c("#14191e")
            }
        }
        AppButton {
            width: parent.width
            height: mobCard.tight ? 48 : 58
            radius: height / 2
            frame: 0
            fill: Theme.c("#1e2a33")
            textColor: Theme.c("#ffffff")
            font.pixelSize: 22
            font.bold: true
            text: "Cancel MOB"
            onClicked: mobCard.app.core.mobCancel()
        }
    }
}
