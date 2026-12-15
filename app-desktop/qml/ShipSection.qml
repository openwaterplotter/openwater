// A ship in the chart card (FR-DAT-010): tapped ships come first in
// the card, like the tide and the current, with what's charted under them below, so a ship
// or an aid never hides the chart. What it is and what it's doing, how close it will pass
// and when (CPA, TCPA, worked out by the core with both holding course and speed), then its
// motion, size and voyage. Its figures follow the ship as reports come in.
// Used in the tap card (TapCard.qml) and the watched ships' rows (Main.qml).
import QtQuick

Rectangle {
    id: shipSection
    // Main.qml: units, the clock, and the watched ships (watching, setWatching).
    required property var app
    required property var ship
    // Its name as a title; not in a watched row, which already says it.
    property bool titled: true
    readonly property bool fromBoat: has(ship.distance_m)
    height: shipColumn.implicitHeight + 20
    radius: 8
    // A beacon being tested ("MOB TEST") isn't a distress: not red.
    color: ship.alarm || (ship.beacon && !ship.beacon_test) ? Theme.c("#fdecea") : Theme.c("#eaf4ec")
    function has(v) { return v !== undefined && v !== null }
    // A ship's length or width, in the unit heights are shown in, whole.
    function sizeText(m) { return shipSection.app.unitText("whole_height", m) }
    function agoText(s) { return s < 60 ? s + " s" : shipSection.app.durationText(s) }

    Column {
        id: shipColumn
        anchors { left: parent.left; right: parent.right; top: parent.top; margins: 10 }
        spacing: 8
        Item {
            width: parent.width
            height: Math.max(shipTitle.implicitHeight, watchBox.height)
        Column {
            id: shipTitle
            anchors { left: parent.left; right: watchBox.left; rightMargin: 8 }
            spacing: 2
            Text {
                width: parent.width
                visible: shipSection.titled
                // A rescue beacon sends no name: titled by what it is.
                textFormat: Text.PlainText
                text: shipSection.ship.name || (shipSection.ship.beacon ? (shipSection.ship.kind || "Rescue beacon")
                      : shipSection.has(shipSection.ship.aton) ? "Aid to navigation" : "Unknown ship")
                elide: Text.ElideRight
                font.pixelSize: 19
                font.bold: true
                color: Theme.c("#1b1f24")
            }
            Text {
                width: parent.width
                visible: text !== ""
                // Its kind, unless the title already says it (a beacon with no name).
                textFormat: Text.PlainText
                text: [shipSection.ship.beacon && !shipSection.ship.name ? "" : shipSection.ship.kind, shipSection.ship.doing].filter(t => !!t).join(" · ")
                wrapMode: Text.WordWrap
                font.pixelSize: 15
                color: Theme.c("#5b6670")
            }
            // Its last safety message (AIS type 14), as it sent it: "MOB ACTIVE".
            Text {
                width: parent.width
                visible: !!shipSection.ship.safety_text
                textFormat: Text.PlainText
                text: "Message: “" + (shipSection.ship.safety_text || "") + "”"
                      + (shipSection.has(shipSection.ship.safety_age_s) ? ", " + shipSection.agoText(shipSection.ship.safety_age_s) + " ago" : "")
                wrapMode: Text.WordWrap
                font.pixelSize: 15
                color: Theme.c("#1b1f24")
            }
        }
        // Watch it: brackets on the chart, and a row above the card.
        // Not for an aid, which stays put.
        Rectangle {
            id: watchBox
            readonly property bool on: shipSection.app.watching(shipSection.ship.mmsi)
            visible: !shipSection.has(shipSection.ship.aton)
            anchors { right: parent.right; top: parent.top }
            width: visible ? watchRow.implicitWidth + 20 : 0
            height: 40
            radius: 8
            color: on ? Theme.c("#1e2a33") : Theme.c("#ffffff")
            border.color: Theme.c("#8c96a0")
            border.width: on ? 0 : 1.5
            Row {
                id: watchRow
                anchors.centerIn: parent
                spacing: 6
                Rectangle {
                    anchors.verticalCenter: parent.verticalCenter
                    width: 18; height: 18; radius: 4
                    color: "transparent"
                    border.color: watchBox.on ? Theme.c("#ffffff") : Theme.c("#5b6670")
                    border.width: 2
                    Text { anchors.centerIn: parent; visible: watchBox.on; text: "✓"; font.pixelSize: 14; font.bold: true; color: Theme.c("#ffffff") }
                }
                Text {
                    anchors.verticalCenter: parent.verticalCenter
                    text: "Watch"
                    font.pixelSize: 15
                    font.bold: true
                    color: watchBox.on ? Theme.c("#ffffff") : Theme.c("#1b1f24")
                }
            }
            TapHandler {
                gesturePolicy: TapHandler.ReleaseWithinBounds
                onTapped: shipSection.app.setWatching(shipSection.ship.mmsi, !watchBox.on)
            }
        }
        }
        // Why it's red: passing inside the alarm's limits, or a rescue beacon. A beacon
        // being tested ("MOB TEST") says so instead, in gray: nobody needs help.
        Rectangle {
            visible: !!shipSection.ship.alarm || !!shipSection.ship.beacon
            width: parent.width
            height: alarmWhy.implicitHeight + 16
            radius: 8
            color: shipSection.ship.beacon_test ? Theme.keep("#475467") : Theme.keep("#b42318")
            Text {
                id: alarmWhy
                anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter; margins: 10 }
                wrapMode: Text.WordWrap
                font.pixelSize: 15
                font.bold: true
                color: Theme.keep("white")
                text: shipSection.ship.beacon_test
                      ? "A rescue beacon being tested: it says nobody needs help, so its alarm doesn't sound."
                      : shipSection.ship.beacon
                      ? "A rescue beacon: someone may be in the water or in a life raft near it."
                      : "Passing closer than your alarm allows (Settings → Alarms)."
            }
        }
        // Not alarming yet, but it will: the danger ahead, in red as the
        // timeline's mark is, outlined rather than filled so it isn't taken for the alarm.
        Rectangle {
            visible: shipSection.has(shipSection.ship.alarm_in_s) && !shipSection.ship.alarm
            width: parent.width
            height: alarmLater.implicitHeight + 16
            radius: 8
            color: Theme.c("#ffffff")
            border.color: Theme.keep("#b42318")
            border.width: 2
            Text {
                id: alarmLater
                anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter; margins: 10 }
                wrapMode: Text.WordWrap
                font.pixelSize: 15
                font.bold: true
                color: Theme.keep("#b42318")
                text: "If you both hold course and speed, it will pass within "
                      + shipSection.app.nmText(shipSection.app.core.settings["alarms.ships_distance"] ?? 926)
                      + " and the alarm will sound at " + shipSection.app.clockText(shipSection.ship.alarm_in_s) + "."
            }
        }
        // From our boat: how far now, how close it will pass, and when.
        Row {
            visible: shipSection.fromBoat
            spacing: 8
            Repeater {
                id: shipTiles
                // Not getting closer: two tiles, the second saying so.
                model: {
                    const s = shipSection.ship
                    const tiles = [{ "big": shipSection.fromBoat ? shipSection.app.nmText(s.distance_m) : "—",
                                     "small": shipSection.fromBoat ? "away, " + shipSection.app.bearingText(s.bearing_deg) : "" }]
                    // Red when it alarms now or will.
                    if (shipSection.has(s.cpa_m))
                        tiles.push({ "big": shipSection.app.nmText(s.cpa_m),
                                     "small": shipSection.has(s.aton) ? "closest you pass" : "closest it comes",
                                     "warn": (!!s.alarm && !s.beacon) || shipSection.has(s.alarm_in_s) },
                                   { "big": shipSection.app.durationText(s.tcpa_s), "small": "until then" })
                    else if (!shipSection.has(s.aton))
                        tiles.push({ "big": "—", "small": "not getting closer" })
                    return tiles
                }
                Rectangle {
                    required property var modelData
                    width: (shipColumn.width - 8 * (shipTiles.count - 1)) / shipTiles.count
                    height: 58
                    radius: 8
                    color: Theme.c("#ffffff")
                    Column {
                        anchors.centerIn: parent
                        width: parent.width - 8
                        Text { width: parent.width; horizontalAlignment: Text.AlignHCenter; text: modelData.big; font.pixelSize: 19; font.bold: true; color: modelData.warn ? Theme.keep("#b42318") : Theme.c("#1b1f24") }
                        Text { width: parent.width; horizontalAlignment: Text.AlignHCenter; text: modelData.small; elide: Text.ElideRight; font.pixelSize: 12; color: Theme.c("#5b6670") }
                    }
                }
            }
        }
        Text {
            visible: !shipSection.fromBoat
            width: parent.width
            wrapMode: Text.WordWrap
            font.pixelSize: 14
            color: Theme.c("#5b6670")
            text: "How close it will pass shows once your boat's position is known."
        }
        // Its motion, size and voyage: what it sent.
        Repeater {
            model: {
                const s = shipSection.ship
                const lines = []
                const motion = []
                if (shipSection.has(s.sog_knots)) motion.push("Speed " + shipSection.app.speedText(s.sog_knots))
                if (shipSection.has(s.cog_deg) && !s.still) motion.push("course " + shipSection.app.bearingText(s.cog_deg))
                if (shipSection.has(s.heading_deg)) motion.push("heading " + shipSection.app.bearingText(s.heading_deg))
                if (motion.length) lines.push(motion.join(", "))
                const size = []
                if (shipSection.has(s.length_m)) size.push(shipSection.sizeText(s.length_m) + " long")
                if (shipSection.has(s.beam_m)) size.push(shipSection.sizeText(s.beam_m) + " wide")
                if (shipSection.has(s.draft_m)) size.push("draws " + shipSection.app.boatText(s.draft_m))
                if (size.length) {
                    const t = size.join(", ")
                    lines.push(t.charAt(0).toUpperCase() + t.slice(1))
                }
                if (s.destination) lines.push("Going to " + s.destination)
                return lines
            }
            Text {
                required property var modelData
                width: shipColumn.width
                wrapMode: Text.WordWrap
                font.pixelSize: 15
                color: Theme.c("#1b1f24")
                text: modelData
            }
        }
        Text {
            width: parent.width
            wrapMode: Text.WordWrap
            font.pixelSize: 14
            color: shipSection.ship.lost ? Theme.c("#b42318") : Theme.c("#5b6670")
            text: shipSection.ship.lost
                  ? "Not heard for " + shipSection.agoText(shipSection.ship.age_s) + ": it may have moved on from here."
                  : "Heard " + shipSection.agoText(shipSection.ship.age_s || 0) + " ago"
        }
        // For calling it on the radio (DSC) or looking it up.
        Text {
            width: parent.width
            wrapMode: Text.WordWrap
            font.pixelSize: 13
            color: Theme.c("#5b6670")
            text: ["MMSI " + shipSection.ship.mmsi,
                   shipSection.ship.call_sign ? "call sign " + shipSection.ship.call_sign : "",
                   shipSection.ship.class ? "class " + shipSection.ship.class + " AIS" : ""].filter(t => !!t).join(" · ")
        }
    }
}
