// Choosing what the strip shows (as Android's StripEditor): the strip
// itself shows its places (ChartView speedChip); tap one (orange ring), then pick its figure
// here (check), each with its value now; one on another place shows that place's number, and
// a pick swaps them. Kept at once (a choice, not typed: no Save); Done ends it.
import QtQuick

Rectangle {
    id: stripChooser
    // Main.qml: the strip's places and choices (stripIds, stripPlace, stripPick), stripChoosing.
    required property var app
    // As tall as its list; Main.qml caps it to the room under the strip.
    readonly property real fullHeight: chooseColumn.implicitHeight + 24 + chooseDone.height + 12

    radius: 16
    color: Theme.c("#ffffff")
    border.color: Theme.c("#33000000")
    MouseArea { anchors.fill: parent; onWheel: wheel => wheel.accepted = true }
    readonly property string chosen: stripChooser.app.stripIds.slice(0, stripChooser.app.stripMost)[stripChooser.app.stripPlace] || ""
    Flickable {
        anchors { fill: parent; margins: 12; bottomMargin: chooseDone.height + 24 }
        clip: true
        contentHeight: chooseColumn.implicitHeight
        interactive: contentHeight > height
        boundsBehavior: Flickable.StopAtBounds
        Column {
            id: chooseColumn
            width: parent.width
            Repeater {
                model: stripChooser.app.stripChoices.concat(stripChooser.chosen !== "" && stripChooser.app.stripIds.length > 1
                                                  ? [{ "id": "", "title": "Nothing" }] : [])
                Rectangle {
                    id: choiceRow
                    required property var modelData
                    readonly property bool here: modelData.id !== "" && modelData.id === stripChooser.chosen
                    readonly property int at: modelData.id === "" ? -1 : stripChooser.app.stripIds.slice(0, stripChooser.app.stripMost).indexOf(modelData.id)
                    // (The route's, not following: when they apply, so "—" isn't taken for
                    // missing data.)
                    readonly property var cell: modelData.id === "" ? null : stripChooser.app.stripCell(modelData.id)
                    width: chooseColumn.width
                    height: 48
                    radius: 10
                    color: here ? Theme.c("#fdf0e8") : "transparent"
                    Item {
                        id: chooseMark
                        x: 6
                        width: 24
                        height: parent.height
                        Text {
                            anchors.centerIn: parent
                            visible: choiceRow.here
                            text: "✓"
                            font.pixelSize: 20
                            font.bold: true
                            color: Theme.keep("#ea580c")
                        }
                        Rectangle {
                            anchors.centerIn: parent
                            visible: !choiceRow.here && choiceRow.at >= 0
                            width: 22; height: 22; radius: 11
                            color: Theme.c("#1e2a33")
                            Text { anchors.centerIn: parent; text: choiceRow.at + 1
                                   font.pixelSize: 12; font.bold: true; color: Theme.c("#ffffff") }
                        }
                    }
                    Text {
                        anchors { left: chooseMark.right; leftMargin: 12; verticalCenter: parent.verticalCenter }
                        text: modelData.title
                        font.pixelSize: 16
                        font.bold: parent.here
                        color: Theme.c("#1b1f24")
                    }
                    Text {
                        anchors { right: parent.right; rightMargin: 6; verticalCenter: parent.verticalCenter }
                        text: parent.modelData.id === "" ? ""
                            : parent.cell ? (parent.cell.text + (parent.cell.unit ? " " + parent.cell.unit : "")) : "When following"
                        font.pixelSize: 15
                        font.bold: true
                        color: Theme.c("#5b6670")
                    }
                    TapHandler {
                        gesturePolicy: TapHandler.ReleaseWithinBounds
                        onTapped: stripChooser.app.stripPick(parent.modelData.id === "" ? null : parent.modelData.id)
                    }
                }
            }
        }
    }
    RouteBarButton {
        id: chooseDone
        anchors { right: parent.right; bottom: parent.bottom; margins: 12 }
        text: "Done"
        color: Theme.c("#1e2a33")
        ink: Theme.c("#ffffff")
        strong: true
        onClicked: stripChooser.app.stripChoosing = false
    }
}
