// The dashboard's time-zone list (DashboardPage.openZonePicker), for a clock, sun or moon tile's
// setup: a search box over the zones' names; the one tapped goes in the draft's
// `page.zonePickKey` field.
import QtQuick

SheetDialog {
    required property var page
    visible: page.zonePicking
    title: "Time zone"
    closeX: true
    onDismissed: page.zonePicking = false
    // Each time it opens, the search starts empty.
    onVisibleChanged: if (visible) zoneSearchInput.text = ""
    Column {
        width: parent.width
        spacing: 10
        Rectangle {
            width: parent.width
            height: 44
            radius: 8
            color: Theme.c("#ffffff")
            border.color: zoneSearchInput.activeFocus ? Theme.keep("#ea580c") : Theme.c("#8c96a0")
            border.width: zoneSearchInput.activeFocus ? 2 : 1
            TextInput {
                id: zoneSearchInput
                anchors { fill: parent; leftMargin: 12; rightMargin: 12 }
                verticalAlignment: TextInput.AlignVCenter
                font.pixelSize: 16
                color: Theme.c("#1b1f24")
                clip: true
                selectByMouse: true
                inputMethodHints: Qt.ImhNoPredictiveText
                property string doneText: "Search"
                onTextEdited: page.zoneSearch = text
            }
            Text {
                visible: zoneSearchInput.text === ""
                anchors { left: parent.left; leftMargin: 12; verticalCenter: parent.verticalCenter }
                text: "Search: a city or region, e.g. Paris, Pacific"
                font.pixelSize: 16
                color: Theme.c("#8c96a0")
            }
        }
        ListView {
            width: parent.width
            height: Math.min(contentHeight, 360)
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            model: page.zoneRows
            delegate: Rectangle {
                id: zoneRow
                required property string modelData
                width: ListView.view.width
                height: 48
                color: zoneTap.pressed ? Theme.c("#e6eaee") : "transparent"
                Column {
                    anchors { left: parent.left; leftMargin: 10; verticalCenter: parent.verticalCenter }
                    Text { text: page.zoneCity(zoneRow.modelData); font.pixelSize: 16; color: Theme.c("#1b1f24") }
                    Text { text: zoneRow.modelData.replace(/_/g, " "); font.pixelSize: 12; color: Theme.c("#5b6670") }
                }
                TapHandler {
                    id: zoneTap
                    gesturePolicy: TapHandler.ReleaseWithinBounds
                    onTapped: {
                        page.setDraft(page.zonePickKey, parent.modelData)
                        page.zonePicking = false
                    }
                }
            }
        }
    }
}
