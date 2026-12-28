// Dangers ahead (FR-NAV-012): the nearest one not acknowledged, in plain words, with a countdown
// and OK when it may be acknowledged (not close and straight ahead: the core says). A tap on the
// words shows what it is (the tap card). Under them, where the chart shows less than another to be
// had, a line that there may be more. Main.qml places it at the top of the page.
import QtQuick

Rectangle {
    id: aheadCard
    // Main.qml: the core's ahead state (ahead, aheadNow, countdown) and explainSpot.
    required property var app

    height: Math.max(56, aheadWords.height + 20)
    radius: 12
    color: Theme.alarmFill
    Text {
        id: aheadIcon
        anchors { left: parent.left; leftMargin: 14; verticalCenter: parent.verticalCenter }
        text: "⚠"
        font.pixelSize: 20
        color: Theme.alarmInk
    }
    Column {
        id: aheadWords
        anchors { left: aheadIcon.right; leftMargin: 10; right: aheadButtons.left; rightMargin: 10
                  verticalCenter: parent.verticalCenter }
        spacing: 2
        Text {
            width: parent.width
            wrapMode: Text.WordWrap
            text: aheadCard.app.ahead.warning || ""
            font.pixelSize: 17
            font.bold: true
            color: Theme.alarmInk
        }
        Text {
            width: parent.width
            visible: (aheadCard.app.ahead.charts || {}).detail === "less"
            wrapMode: Text.WordWrap
            text: "Less detailed chart here: there may be more"
            font.pixelSize: 14
            color: Theme.alarmInk
        }
        TapHandler {
            gesturePolicy: TapHandler.ReleaseWithinBounds
            onTapped: {
                const h = (aheadCard.app.ahead.hazards || []).find(x => !x.acked)
                if (!h) return
                aheadCard.app.tapAt = [h.lat, h.lon]
                aheadCard.app.explainAsked = [h.lat, h.lon, 16, 30]
                aheadCard.app.askExplain()
            }
        }
    }
    Row {
        id: aheadButtons
        anchors { right: parent.right; rightMargin: 8; verticalCenter: parent.verticalCenter }
        spacing: 8
        // Close ahead its alarm sounds: Silence quiets it; the warning stays
        // until it's passed.
        Rectangle {
            visible: !!aheadCard.app.ahead.sounding
            width: visible ? aheadSilenceText.implicitWidth + 32 : 0
            height: 44
            radius: 8
            color: Theme.alarmInk
            Text {
                id: aheadSilenceText
                anchors.centerIn: parent
                text: "Silence"
                font.pixelSize: 16
                font.bold: true
                color: Theme.alarmFill
            }
            TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: aheadCard.app.core.alarmsSilence() }
        }
        Rectangle {
            id: aheadOk
            visible: !!aheadCard.app.ahead.can_ack
            width: visible ? okText.implicitWidth + 32 : 0
            height: 44
            radius: 8
            color: Theme.alarmInk
            Text {
                id: okText
                anchors.centerIn: parent
                text: "OK"
                font.pixelSize: 16
                font.bold: true
                color: Theme.alarmFill
            }
            TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: aheadCard.app.core.aheadAck() }
        }
    }
}
