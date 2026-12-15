// A notice at the top of the screen (FR-GPS-009: "GPS found on USB ..."): the core's, or one
// from the app (`show`), for 6 s or until tapped. Main.qml places it.
import QtQuick

Rectangle {
    id: notice
    required property var core
    // The widest it may be; a long one ("... You can take out the USB drive now.") wraps.
    property real maxWidth: 400
    property string text: ""

    function show(words) {
        text = words
        noticeTimer.restart()
    }
    Connections {
        target: notice.core
        function onNoticeChanged() { notice.show(notice.core.notice) }
    }
    Timer {
        id: noticeTimer
        interval: 6000
        onTriggered: notice.text = ""
    }

    width: Math.min(noticeLabel.implicitWidth + 40, maxWidth)
    height: Math.max(52, noticeLabel.height + 28)
    radius: 26
    color: Theme.keep("#1e2a33")
    Text {
        id: noticeLabel
        anchors.centerIn: parent
        width: parent.width - 40
        horizontalAlignment: Text.AlignHCenter
        wrapMode: Text.WordWrap
        text: notice.text
        color: Theme.keep("white")
        font.pixelSize: 16
    }
    TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: notice.text = "" }
}
