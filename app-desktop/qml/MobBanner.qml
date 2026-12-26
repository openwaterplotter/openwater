// The crew overboard banner (FR-NAV-010), at the top of the page: while its alarm sounds, Silence
// for this alarm alone, a button that counts down and fills until it presses itself; then, on the pages without its card
// (MobCard), that it's still on, with Show. Apart from the other alarms' card (AlarmCard), so that
// neither hides the other. Main.qml says what's in it and places it.
import QtQuick

Rectangle {
    id: mobBanner
    // Main.qml: mob, mobAlarmText, mobAwayText, showMob, core.
    required property var app
    readonly property bool sounding: app.mobAlarmText !== ""
    // How full the button is, 0 to 1. The core says the whole seconds left: each second it glides on
    // to where it is when that second is over.
    property real filled: 0
    readonly property var mob: app.mob || ({})
    readonly property real fillTo: mob.sounding ? (mob.sound_s - mob.quiet_in_s + 1) / mob.sound_s : 0
    onFillToChanged: {
        fillGlide.stop()
        if (fillTo === 0) { filled = 0; return }
        filled = Math.max(filled, fillTo - 1 / mob.sound_s)
        fillGlide.to = fillTo
        fillGlide.start()
    }
    NumberAnimation { id: fillGlide; target: mobBanner; property: "filled"; duration: 1000 }

    height: Math.max(56, bannerText.implicitHeight + 20)
    radius: 12
    color: Theme.alarmFill
    Text {
        id: bannerIcon
        anchors { left: parent.left; leftMargin: 14; verticalCenter: parent.verticalCenter }
        text: "⚠"
        font.pixelSize: 20
        color: Theme.alarmInk
    }
    Text {
        id: bannerText
        anchors { left: bannerIcon.right; leftMargin: 10; right: bannerButton.left; rightMargin: 10
                  verticalCenter: parent.verticalCenter }
        wrapMode: Text.WordWrap
        text: mobBanner.sounding ? mobBanner.app.mobAlarmText : mobBanner.app.mobAwayText
        font.pixelSize: 17
        font.bold: true
        color: Theme.alarmInk
        TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: mobBanner.app.showMob() }
    }
    Rectangle {
        id: bannerButton
        anchors { right: parent.right; rightMargin: 8; verticalCenter: parent.verticalCenter }
        width: buttonText.implicitWidth + 32
        height: 44
        radius: 8
        color: Theme.alarmInk
        Rectangle {
            visible: mobBanner.sounding
            height: parent.height
            // Never narrower than its own round corners, which would stick out past the button's.
            width: Math.max(2 * radius, parent.width * mobBanner.filled)
            radius: parent.radius
            color: Theme.alarmFill
            opacity: 0.25
        }
        Text {
            id: buttonText
            anchors.centerIn: parent
            text: mobBanner.sounding ? "Silence (" + mobBanner.mob.quiet_in_s + ")" : "Show"
            font.pixelSize: 16
            font.bold: true
            color: Theme.alarmFill
        }
        TapHandler {
            gesturePolicy: TapHandler.ReleaseWithinBounds
            onTapped: if (mobBanner.sounding) mobBanner.app.core.mobSilence()
                      else mobBanner.app.showMob()
        }
    }
}
