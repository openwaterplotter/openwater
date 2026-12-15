// "Download charts?": where the map, or the boat, is somewhere NOAA has more detailed charts than
// this device, the core offers them (charts.offer). Not now and Yes both tell the core
// (Main.qml answerOffer), so it doesn't ask again near there; Yes downloads them.
import QtQuick

Rectangle {
    id: offerCard
    // Main.qml: the offer (chartsState.offer) and answerOffer.
    required property var app

    height: offerRow.implicitHeight + 24
    radius: 12
    color: Theme.c("#ffffff")
    border.color: Theme.c("#33000000")
    TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds }
    MouseArea { anchors.fill: parent; acceptedButtons: Qt.NoButton; onWheel: wheel => wheel.accepted = true }
    Row {
        id: offerRow
        anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter; margins: 14 }
        spacing: 12
        Text {
            anchors.verticalCenter: parent.verticalCenter
            width: offerRow.width - notNow.width - yes.width - 2 * offerRow.spacing
            wrapMode: Text.WordWrap
            font.pixelSize: 16
            color: Theme.c("#1b1f24")
            text: {
                const o = offerCard.app.offer, boat = o && o.at === "boat"
                if (o && o.some_installed)
                    return (boat ? "More detailed charts available where your boat is." : "More detailed charts available here.")
                           + " Download them?"
                return (boat ? "No charts where your boat is." : "No charts here.") + " Download charts?"
            }
        }
        Text {
            id: notNow
            anchors.verticalCenter: parent.verticalCenter
            text: "Not now"
            font.pixelSize: 16
            color: Theme.c("#5b6670")
            padding: 10
            TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: offerCard.app.answerOffer(false) }
        }
        Rectangle {
            id: yes
            anchors.verticalCenter: parent.verticalCenter
            width: yesText.implicitWidth + 36
            height: 44
            radius: 8
            color: Theme.keep("#ea580c")
            Text {
                id: yesText
                anchors.centerIn: parent
                text: "Yes"
                font.pixelSize: 16
                font.bold: true
                color: Theme.keep("white")
            }
            TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: offerCard.app.answerOffer(true) }
        }
    }
}
