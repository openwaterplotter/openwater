// Choosing a number tile's value: for a new tile, or a tile's "Show".
import QtQuick
import "DashLayout.js" as L

SheetDialog {
    required property var page
    visible: page.choosingValue
    title: "Show"
    onDismissed: page.leaveValueList()
    onVisibleChanged: if (visible) { page.valueSearch = ""; valueSearchInput.text = "" }
    Column {
      width: parent.width
      spacing: 10
      // Back: to the Add dialog for a new tile, else to the tile's setup.
      Item {
        width: backText.implicitWidth + 24
        height: 44
        Text {
            id: backText
            anchors.verticalCenter: parent.verticalCenter
            text: "‹  Back"
            font.pixelSize: 17
            font.bold: true
            color: Theme.keep("#1d4ed8")
        }
        // On a button-sized area, not the words alone, so a click on the words works too.
        TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: page.leaveValueList() }
      }
      // Search, and the order.
      Rectangle {
        width: parent.width
        height: 44
        radius: 8
        color: Theme.c("#ffffff")
        border.color: valueSearchInput.activeFocus ? Theme.keep("#ea580c") : Theme.c("#8c96a0")
        border.width: valueSearchInput.activeFocus ? 2 : 1
        TextInput {
            id: valueSearchInput
            anchors { fill: parent; leftMargin: 12; rightMargin: 12 }
            verticalAlignment: TextInput.AlignVCenter
            font.pixelSize: 16
            color: Theme.c("#1b1f24")
            clip: true
            selectByMouse: true
            inputMethodHints: Qt.ImhNoAutoUppercase | Qt.ImhNoPredictiveText
            onTextChanged: page.valueSearch = text
        }
        Text {
            visible: valueSearchInput.text === ""
            anchors { left: parent.left; leftMargin: 12; verticalCenter: parent.verticalCenter }
            text: "Search"
            font.pixelSize: 16
            color: Theme.c("#8c96a0")
        }
      }
      Row {
        spacing: 8
        Repeater {
            model: [{ "id": "useful", "text": "Most useful" }, { "id": "az", "text": "A–Z" }, { "id": "group", "text": "By group" }]
            BarButton {
                required property var modelData
                height: 40
                text: modelData.text
                filled: page.valueSort === modelData.id
                onClicked: page.valueSort = modelData.id
            }
        }
      }
      // Each value's Signal K name under it, for those who know them;
      // remembered on this screen.
      SwitchRow {
        width: parent.width
        text: "Show Signal K names"
        on: page.core.settings["dashboards.signalk_names"] === true
        onToggled: page.core.setSetting("dashboards.signalk_names", !on)
      }
      Text {
        visible: page.valueModel.count === 0
        text: (page.valueFor === "percent" || page.valueFor === "bars") && page.valueSearch === ""
              ? "The boat isn't sending any percentages right now."
              : page.valueFor === "direction" && page.valueSearch === ""
              ? "The boat isn't sending any directions right now." : "Nothing the boat sends matches."
        font.pixelSize: 16
        color: Theme.c("#5b6670")
      }
      ListView {
        id: valueList
        width: parent.width
        height: Math.min(contentHeight, page.height - 300)
        clip: true
        model: page.valueModel
        spacing: 4
        // Set once: the rows have no group (and so no headings) in the other orders. Changing it as
        // the rows are replaced made Qt 6.8 call into a row being deleted, and the app stopped.
        section.property: "group"
        section.delegate: Text {
            required property string section
            text: section
            topPadding: 8
            bottomPadding: 4
            font.pixelSize: 14
            font.bold: true
            color: Theme.c("#5b6670")
        }
        delegate: Rectangle {
            id: valueRow
            required property string path
            required property string name
            required property string abbr
            // The row as the tap below and the texts read it.
            readonly property var value: page.core.boatValues.find(v => v.path === path)
            readonly property var modelData: ({ "path": path, "name": name, "short": abbr,
                                                "now": page.valueText(value || null) })
            width: ListView.view.width
            // The same for every row, sent or not: rows don't move as values come and go.
            height: page.signalkNames ? 82 : 64
            radius: 8
            readonly property bool chosen: !!page.tileDraft && (page.tileDraft.type === "bars"
                                           ? (page.tileDraft.paths || []).indexOf(path) >= 0 : page.tileDraft.path === path)
            color: chosen ? Theme.c("#1e2a33") : Theme.c("#f1f4f6")
            Column {
                id: rowNames
                anchors { left: parent.left; leftMargin: 14; verticalCenter: parent.verticalCenter }
                width: parent.width - nowText.implicitWidth - 44
                spacing: 2
                Text {
                    id: rowName
                    width: parent.width
                    elide: Text.ElideRight
                    // A short label only where it's an abbreviation, not the name again in capitals.
                    textFormat: Text.PlainText
                    text: valueRow.modelData.name + (L.isAbbreviation(valueRow.modelData.short, valueRow.modelData.name)
                                                            ? "  (" + valueRow.modelData.short + ")" : "")
                    font.pixelSize: 17
                    color: valueRow.chosen ? Theme.c("#ffffff") : Theme.c("#1b1f24")
                }
                SourceLine {
                    width: parent.width
                    value: valueRow.value
                    full: false
                    named: page.signalkNames
                    color: valueRow.chosen ? Theme.c("#d5dbe0") : Theme.c("#5b6670")
                }
                // Its Signal K name, under the whole row (beside the value it would be cut too
                // soon); cut in the middle where still too long (the end tells them apart).
                Text {
                    visible: page.signalkNames
                    width: valueRow.width - 28
                    elide: Text.ElideMiddle
                    text: valueRow.path
                    font.pixelSize: 13
                    font.family: "monospace"
                    color: valueRow.chosen ? Theme.c("#d5dbe0") : Theme.c("#5b6670")
                }
            }
            Text {
                id: nowText
                // Level with the name: the Signal K name runs under both.
                anchors { right: parent.right; rightMargin: 14 }
                y: rowNames.y + (rowName.height - height) / 2
                text: parent.modelData.now.text === "--" ? "Not sent"
                      : parent.modelData.now.text + (parent.modelData.now.unit ? " " + parent.modelData.now.unit : "")
                font.pixelSize: 15
                color: parent.chosen ? Theme.c("#d5dbe0") : Theme.c("#5b6670")
            }
            TapHandler {
                gesturePolicy: TapHandler.ReleaseWithinBounds
                onTapped: {
                    page.valuePicked(parent.modelData)
                    page.choosingValue = false
                }
            }
        }
    }
    }
}
