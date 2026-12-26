// The alarm card (FR-DAT-010, ADR-0008 §6; alarms.rs): a ship passing close or a rescue beacon,
// the anchor alarm, the countdown timer at zero, or the test alarm, sounding until silenced
// (core_bridge). The core decides; this says which and how close. A tap on a ship's words opens its
// card. Somebody overboard (FR-NAV-010) comes before them all, on the pages without its own card:
// not to silence, but to go back to. Main.qml places it at the top of the page, under the
// dangers-ahead card.
import QtQuick

Rectangle {
    id: shipAlarmCard
    // Main.qml: the alarm and what it says (mobAwayText, alarm, alarmShip, alarmText, anchorAlarmText,
    // timerAlarmText, testAlarmText).
    required property var app

    height: Math.max(56, shipAlarmText.implicitHeight + 20)
    radius: 12
    color: Theme.alarmFill
    Text {
        id: shipAlarmIcon
        anchors { left: parent.left; leftMargin: 14; verticalCenter: parent.verticalCenter }
        text: "⚠"
        font.pixelSize: 20
        color: Theme.alarmInk
    }
    Text {
        id: shipAlarmText
        anchors { left: shipAlarmIcon.right; leftMargin: 10; right: silenceButton.left; rightMargin: 10
                  verticalCenter: parent.verticalCenter }
        wrapMode: Text.WordWrap
        text: shipAlarmCard.app.mobAwayText !== "" ? shipAlarmCard.app.mobAwayText
              : shipAlarmCard.app.anchorAlarmText !== "" ? shipAlarmCard.app.anchorAlarmText
              : shipAlarmCard.app.alarmShip ? shipAlarmCard.app.alarmText(shipAlarmCard.app.alarmShip)
              : shipAlarmCard.app.timerAlarmText !== "" ? shipAlarmCard.app.timerAlarmText : shipAlarmCard.app.testAlarmText
        font.pixelSize: 17
        font.bold: true
        color: Theme.alarmInk
        TapHandler {
            gesturePolicy: TapHandler.ReleaseWithinBounds
            onTapped: if (shipAlarmCard.app.mobAwayText !== "") shipAlarmCard.app.showMob()
                      else if (shipAlarmCard.app.anchorAlarmText === "" && !!shipAlarmCard.app.alarmShip) shipAlarmCard.app.showShip(shipAlarmCard.app.alarmShip.mmsi)
        }
    }
    Rectangle {
        id: silenceButton
        anchors { right: parent.right; rightMargin: 8; verticalCenter: parent.verticalCenter }
        width: silenceText.implicitWidth + 32
        height: 44
        radius: 8
        color: Theme.alarmInk
        Text {
            id: silenceText
            anchors.centerIn: parent
            text: shipAlarmCard.app.mobAwayText !== "" ? "Show" : "Silence"
            font.pixelSize: 16
            font.bold: true
            color: Theme.alarmFill
        }
        TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: {
            if (shipAlarmCard.app.mobAwayText !== "") shipAlarmCard.app.showMob()
            else shipAlarmCard.app.core.alarmsSilence()
        } }
    }
}
