// While charts download or update (e.g. after "Update all" on the banner): a small progress chip;
// a tap opens the chart manager. When all is well nothing shows: the banner
// warns when needed, and Settings → Charts has the details. Main.qml places it top left.
import QtQuick

Rectangle {
    id: chartStatus
    // What's happening, in the chart manager's words (ChartManager.qml's jobText).
    property string text
    signal clicked()

    width: chartStatusRow.implicitWidth + 24
    height: 44
    radius: 22
    color: Theme.c("#e6ffffff")
    border.color: Theme.c("#33000000")

    Row {
        id: chartStatusRow
        anchors.centerIn: parent
        spacing: 8
        Rectangle {
            anchors.verticalCenter: parent.verticalCenter
            width: 14; height: 14; radius: 7
            color: Theme.keep("#ea580c")
        }
        Text {
            anchors.verticalCenter: parent.verticalCenter
            font.pixelSize: 15
            color: Theme.c("#1b1f24")
            text: chartStatus.text
        }
    }
    TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: chartStatus.clicked() }
}
