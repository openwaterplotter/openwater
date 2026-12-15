// The dashboard's style (as Android's StyleSheet): for
// all its tiles, in four tabs, in a sheet at the side of a wide window or along the bottom of a
// tall one, with the dashboard in plain view beside it, changing as it's styled. Each choice is
// a picture of what it does. A tap beside it closes it (nothing to save: each change is kept).
import QtQuick

Item {
    id: styleSheet
    required property var page
    visible: page.styleOpen
    anchors.fill: parent
    z: 50
    readonly property bool side: page.width >= 600 && page.width > page.height
    // Beside the sheet: a tap closes it; presses and drags go no further (the tiles stay put).
    MouseArea {
        anchors.fill: parent
        preventStealing: true
        property point from
        onPressed: (m) => from = Qt.point(m.x, m.y)
        onReleased: (m) => { if (Math.hypot(m.x - from.x, m.y - from.y) < 10) page.styleOpen = false }
        onWheel: wheel => wheel.accepted = true
    }
    Rectangle {
        id: styleCard
        readonly property real most: styleSheet.side ? styleSheet.height : styleSheet.height * 0.63
        width: styleSheet.side ? Math.min(400, styleSheet.width / 2) : Math.min(640, styleSheet.width)
        height: styleSheet.side ? styleSheet.height
                : Math.min(most, styleHead.height + styleTabs.height + styleBody.implicitHeight + 40)
        x: styleSheet.side ? styleSheet.width - width : (styleSheet.width - width) / 2
        y: styleSheet.height - height
        radius: 24
        color: Theme.c("#ffffff")
        border.color: Theme.c("#dfe4e8")
        // Square where it meets the window's edges: the right one at the side, the bottom one
        // along the bottom.
        Rectangle {
            visible: styleSheet.side
            anchors { right: parent.right; top: parent.top; bottom: parent.bottom }
            width: parent.radius
            color: parent.color
        }
        Rectangle {
            visible: !styleSheet.side
            anchors { left: parent.left; right: parent.right; bottom: parent.bottom }
            height: parent.radius
            color: parent.color
        }
        Rectangle {
            visible: styleSheet.side
            anchors { left: parent.left; top: parent.top; bottom: parent.bottom; topMargin: parent.radius; bottomMargin: 0 }
            width: parent.radius
            color: parent.color
            Rectangle { anchors.left: parent.left; anchors.top: parent.top; anchors.bottom: parent.bottom; width: 1; color: Theme.c("#dfe4e8") }
        }
        MouseArea { anchors.fill: parent; preventStealing: true; onWheel: wheel => wheel.accepted = true }
        // Its name, and Close.
        Item {
            id: styleHead
            anchors { left: parent.left; right: parent.right; top: parent.top }
            height: 60
            Text {
                anchors { left: parent.left; leftMargin: 20; verticalCenter: parent.verticalCenter }
                text: "Style"
                font.pixelSize: 22
                color: Theme.c("#141a21")
            }
            Item {
                anchors { right: parent.right; rightMargin: 6; verticalCenter: parent.verticalCenter }
                width: 48; height: 48
                Text { anchors.centerIn: parent; text: "✕"; font.pixelSize: 22; color: Theme.c("#141a21") }
                TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: page.styleOpen = false }
            }
        }
        // Tabs, as Android's: they share the width; the one chosen in blue, underlined.
        Item {
            id: styleTabs
            anchors { left: parent.left; right: parent.right; top: styleHead.bottom }
            height: 53
            Row {
                id: styleTabRow
                Repeater {
                    model: [{ "id": "colors", "text": "Colors" }, { "id": "names", "text": "Labels" },
                            { "id": "tiles", "text": "Tiles" }, { "id": "picture", "text": "Picture" }]
                    Item {
                        id: styleTab
                        required property var modelData
                        readonly property bool on: page.styleTab === modelData.id
                        width: styleTabs.width / 4
                        height: 52
                        Text {
                            anchors.centerIn: parent
                            text: styleTab.modelData.text
                            font.pixelSize: 16
                            font.weight: Font.Medium
                            color: styleTab.on ? Theme.keep("#1a43b8") : Theme.c("#4a5560")
                        }
                        Rectangle {
                            visible: styleTab.on
                            anchors { left: parent.left; right: parent.right; bottom: parent.bottom; leftMargin: 14; rightMargin: 14 }
                            height: 3
                            radius: 1.5
                            color: Theme.keep("#1a43b8")
                        }
                        TapHandler {
                            gesturePolicy: TapHandler.ReleaseWithinBounds
                            onTapped: { page.styleTab = styleTab.modelData.id; styleFlick.contentY = 0 }
                        }
                    }
                }
            }
            Rectangle { anchors.left: parent.left; anchors.right: parent.right; anchors.bottom: parent.bottom; height: 1; color: Theme.c("#dfe4e8") }
        }
        Flickable {
            id: styleFlick
            anchors { left: parent.left; right: parent.right; top: styleTabs.bottom; bottom: parent.bottom }
            clip: true
            contentWidth: width
            contentHeight: styleBody.implicitHeight + 40
            interactive: contentHeight > height
            boundsBehavior: Flickable.StopAtBounds
            Column {
                id: styleBody
                x: 20
                y: 20
                width: styleFlick.width - 40
                spacing: 18
                // Colors.
                PictureChoices {
                    page: styleSheet.page
                    visible: page.styleTab === "colors"
                    title: "Tiles"; key: "colors"
                    choices: [{ "id": "light", "text": "Light" }, { "id": "dark", "text": "Dark" }]
                    chosen: page.style.colors === "dark" ? "dark" : "light"
                }
                // Else choosing Light would seem not to work.
                StyleNote {
                    visible: page.styleTab === "colors" && Theme.palette !== "day"
                    text: Theme.palette === "dark" ? "Dark mode makes every tile dark." : "Dusk and Night make every tile dark."
                }
                // Picture: once one is chosen on the Picture tab.
                PictureChoices {
                    page: styleSheet.page
                    visible: page.styleTab === "colors"
                    title: "Background"; key: "background"
                    choices: [{ "id": "tiles", "text": "Same as tiles" }, { "id": "apart", "text": "Different" }]
                             .concat(page.styleHasPicture ? [{ "id": "picture", "text": "Picture" }] : [])
                    chosen: page.styleBackground
                }
                // Labels.
                PictureChoices {
                    page: styleSheet.page
                    visible: page.styleTab === "names"
                    title: "Names"; key: "labels"
                    choices: [{ "id": "full", "text": "Full" }, { "id": "short", "text": "Short" }]
                    chosen: page.shortLabels ? "short" : "full"
                }
                PictureChoices {
                    page: styleSheet.page
                    visible: page.styleTab === "names"
                    title: "Text"; key: "layout"
                    choices: [{ "id": "standard", "text": "Standard" }, { "id": "far", "text": "Large" }]
                    chosen: page.tileLayout
                }
                // The name and the value, each aligned its own way.
                AlignChoice {
                    visible: page.styleTab === "names"
                    width: parent.width
                    title: "Name"; chosen: page.labelAlign
                    onPicked: (id) => page.setStyle("labelAlign", id)
                }
                AlignChoice {
                    visible: page.styleTab === "names"
                    width: parent.width
                    title: "Value"; chosen: page.valueAlign
                    onPicked: (id) => page.setStyle("valueAlign", id)
                }
                // Tiles: a slider for each, then the size.
                Repeater {
                    model: page.styleTab === "tiles" ? page.tileNumbers : []
                    StyleSlider {
                        page: styleSheet.page
                        required property var modelData
                        width: styleBody.width
                        key: modelData.key
                        title: modelData.title
                        low: modelData.low
                        high: modelData.high
                        value: page.styleNumber(modelData.key, modelData.otherwise, modelData.low, modelData.high)
                    }
                }
                // A dashboard smaller than the screen (made on a smaller one): as made, or
                // stretched to the edges. Editing always shows it as made.
                PictureChoices {
                    page: styleSheet.page
                    visible: page.styleTab === "tiles"
                    title: "Size"; key: "size"
                    choices: [{ "id": "made", "text": "As made" }, { "id": "fill", "text": "Fill the screen" }]
                    chosen: page.style.size === "fill" ? "fill" : "made"
                }
                StyleNote {
                    visible: page.styleTab === "tiles"
                    text: "Fill the screen stretches tiles that stop short of its edges. Editing shows them as made."
                }
                // A picture behind the tiles, which the user centers and scales:
                // the screen, small, with the picture as it sits; then Change and Remove.
                PictureFraming {
                    visible: page.styleTab === "picture" && page.styleHasPicture
                    width: parent.width
                    aspect: page.width / Math.max(1, page.height)
                    source: page.pictureUrl(page.style.picture)
                    frame: page.backgroundFrame
                    onFramed: (f) => page.setStyle("picture_frame", f)
                }
                Row {
                    visible: page.styleTab === "picture"
                    width: parent.width
                    spacing: 12
                    SheetButton {
                        width: page.styleHasPicture ? (parent.width - 12) / 2 : parent.width
                        text: page.styleHasPicture ? "Change" : "Choose a picture"
                        onClicked: { page.pictureFor = "background"; picturePicker.pick() }
                    }
                    SheetButton {
                        visible: page.styleHasPicture
                        width: (parent.width - 12) / 2
                        text: "Remove"
                        stop: true
                        onClicked: page.setStyles({ "picture": "", "picture_frame": null,
                                                    "background": page.style.background === "picture" ? "apart" : page.style.background })
                    }
                }
            }
        }
    }

    component StyleNote: Note { color: Theme.c("#4a5560") }

    // A wide button in the sheet, as Android's: tonal, or red for Remove.
    component SheetButton: AppButton {
        property bool stop: false
        height: 48
        radius: 24
        frame: 0
        fill: stop ? Theme.keep("#b42318") : Theme.c("#e6edfd")
        textColor: stop ? Theme.keep("#ffffff") : Theme.keep("#1a43b8")
        font.weight: Font.Medium
    }
}
