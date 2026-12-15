// The suggested route on the chart (FR-NAV-015), under the route bar: check it, what it kept to,
// how many hazards (Review lists them; a tap shows what's there), Change values, and Accept.
import QtQuick
import QtQuick.Shapes

Rectangle {
    id: suggestCard
    required property var app
    // Review open: the hazards listed.
    property bool review: false
    Connections {
        target: suggestCard.app
        function onSuggestChanged() { if (suggestCard.app.suggestStage !== "done") suggestCard.review = false }
    }

    height: suggestCardColumn.implicitHeight + 24
    radius: 12
    color: Theme.c("#ffffff")
    border.color: Theme.keep("#ea580c")
    border.width: 2
    TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds }
    MouseArea { anchors.fill: parent; acceptedButtons: Qt.NoButton; onWheel: wheel => wheel.accepted = true }
    Column {
        id: suggestCardColumn
        anchors { left: parent.left; right: parent.right; top: parent.top; margins: 12 }
        spacing: 8
        Rectangle {
            width: parent.width
            height: checkText.implicitHeight + 16
            radius: 8
            color: Theme.c("#fff4e5")
            Shape {
                id: checkArt
                x: 10; y: 9
                width: 22; height: 22
                preferredRendererType: Shape.CurveRenderer
                ShapePath {
                    strokeColor: Theme.keep("#7a4a00"); strokeWidth: 1.2; fillColor: Theme.keep("#f2a516")
                    startX: 11; startY: 2
                    PathLine { x: 21; y: 20 } PathLine { x: 1; y: 20 } PathLine { x: 11; y: 2 }
                }
                ShapePath {
                    strokeColor: Theme.keep("#141a21"); strokeWidth: 2; fillColor: "transparent"
                    startX: 11; startY: 8
                    PathLine { x: 11; y: 14 }
                    PathMove { x: 11; y: 16.5 } PathLine { x: 11; y: 18 }
                }
            }
            Text {
                id: checkText
                anchors { left: checkArt.right; leftMargin: 10; right: parent.right; rightMargin: 10; top: parent.top; topMargin: 8 }
                wrapMode: Text.WordWrap
                textFormat: Text.StyledText
                font.pixelSize: 14
                color: Theme.c("#1b1f24")
                text: "<b>Suggested route.</b> Check it against the chart before you follow it. Water "
                      + suggestCard.app.boatText(suggestCard.app.suggest.safety_depth || 0) + " or deeper"
                      + ((suggestCard.app.suggest.mast_height || 0) > 0 ? ", under " + suggestCard.app.boatText(suggestCard.app.suggest.mast_height) : "")
                      + ", " + suggestCard.app.unitText("whole_height", suggestCard.app.suggest.margin_m || 0) + " from dangers"
                      + (suggestCard.app.suggest.avoid_lanes ? ", out of shipping lanes" : "") + ". "
                      + "Depths are as charted"
                      + ((suggestCard.app.suggest.depth_datum || []).length ? " at " + suggestCard.app.suggestDatums(suggestCard.app.suggest.depth_datum) : "")
                      + ((suggestCard.app.suggest.height_datum || []).length && (suggestCard.app.suggest.mast_height || 0) > 0
                         ? " and clearances at " + suggestCard.app.suggestDatums(suggestCard.app.suggest.height_datum) : "")
                      + "; the tide wasn't added."
            }
        }
        // How many hazards to verify, and Review: the list, each with the yellow triangle and
        // why; a tap marks it on the route and brings it into view.
        Text {
            width: parent.width
            wrapMode: Text.WordWrap
            font.pixelSize: 15
            font.bold: true
            color: Theme.c("#1b1f24")
            readonly property int count: suggestCard.app.routeHazards.length
            text: count === 0 ? "No hazards found along the route."
                  : count === 1 ? "There is 1 hazard for you to verify along the route."
                  : "There are " + count + " hazards for you to verify along the route."
        }
        Flickable {
            id: hazardList
            visible: suggestCard.review
            width: parent.width
            height: visible ? Math.min(hazardColumn.implicitHeight, 4 * 64) : 0
            contentHeight: hazardColumn.implicitHeight
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            Column {
                id: hazardColumn
                width: hazardList.width
                spacing: 6
                Repeater {
                    model: suggestCard.review ? suggestCard.app.routeHazards : []
                    Rectangle {
                        id: hazardRow
                        required property var modelData
                        readonly property bool picked: suggestCard.app.selectedHazard === modelData.id
                        width: hazardColumn.width
                        height: Math.max(48, hazardWords.implicitHeight + 14)
                        radius: 8
                        color: hazardTap.pressed || picked ? Theme.c("#fdf1c4") : Theme.c("#f6f7f9")
                        border.color: picked ? Theme.keep("#7a4a00") : "transparent"
                        border.width: 1.5
                        HazardMark {
                            id: hazardIcon
                            anchors { left: parent.left; leftMargin: 10; verticalCenter: parent.verticalCenter }
                            size: 26
                        }
                        Text {
                            id: hazardWords
                            anchors { left: hazardIcon.right; leftMargin: 10; right: parent.right; rightMargin: 10
                                      verticalCenter: parent.verticalCenter }
                            wrapMode: Text.WordWrap
                            textFormat: Text.StyledText
                            font.pixelSize: 14
                            color: Theme.c("#1b1f24")
                            text: "<b>" + hazardRow.modelData.title + ".</b> " + hazardRow.modelData.reason
                        }
                        TapHandler {
                            id: hazardTap
                            gesturePolicy: TapHandler.ReleaseWithinBounds
                            onTapped: suggestCard.app.showHazard(hazardRow.modelData)
                        }
                    }
                }
            }
        }
        Item {
            width: parent.width
            height: 44
            RouteBarButton {
                visible: suggestCard.app.routeHazards.length > 0
                anchors.left: parent.left
                color: Theme.c("#ffffff")
                border.color: Theme.c("#1e2a33")
                border.width: 1.5
                text: suggestCard.review ? "Hide" : "Review"
                ink: Theme.c("#1e2a33")
                onClicked: suggestCard.review = !suggestCard.review
            }
            Row {
                anchors.right: parent.right
                spacing: 10
                RouteBarButton {
                    color: Theme.c("#ffffff")
                    border.color: Theme.c("#1e2a33")
                    border.width: 1.5
                    text: "Change limits"
                    ink: Theme.c("#1e2a33")
                    onClicked: suggestCard.app.core.suggestRouteChange()
                }
                RouteBarButton {
                    color: suggestCard.app.routeColour
                    text: "Accept"
                    strong: true
                    ink: Theme.keep("#ffffff")
                    onClicked: suggestCard.app.core.suggestRouteClose()
                }
            }
        }
    }
}
