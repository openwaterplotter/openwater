// Adding a tile at the tapped cell (`page.addAt`): the kinds of tile by category, each a card with
// a picture, grayed with the reason when it doesn't fit there or the boat sends nothing for it.
import QtQuick

SheetDialog {
    required property var page
    visible: page.addAt !== null && !page.choosingValue && page.tileDraft === null
    title: page.addOpen ? page.addOpen.title : "Add a tile"
    closeX: true
    maxWidth: 960
    margin: 56
    onDismissed: page.addAt = null
    Column {
        width: parent.width
        spacing: 12
        // Back to the categories.
        Item {
            visible: !!page.addOpen
            width: allTilesText.implicitWidth + 24
            height: 44
            Text {
                id: allTilesText
                anchors.verticalCenter: parent.verticalCenter
                text: "‹  All tiles"
                font.pixelSize: 17
                font.bold: true
                color: Theme.keep("#1d4ed8")
            }
            TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: page.addCategory = "" }
        }
        // The cards in rows. A timeline is a strip: across the whole width, on a row of its own
        // after the others, so the anchor alarm and chart above it can be larger.
        Flow {
            id: addGrid
            width: parent.width
            spacing: 12
            // On a category's page, its tiles as large as fit two or three across.
            readonly property var shown: page.addOpen ? page.addOpen.types : []
            readonly property int squares: shown.filter(t => t !== "timeline").length
            // Three across at most (four make the pictures too small); more
            // go on a new row.
            readonly property int across: page.addOpen ? Math.max(1, Math.min(squares, 3, Math.floor((width + spacing) / 260)))
                                                       : Math.max(2, Math.min(3, Math.floor((width + spacing) / 240)))
            readonly property real cell: (width - (across - 1) * spacing) / across
            Repeater {
                // The categories, or the open one's tiles.
                model: page.addOpen ? page.addOpen.types.map(t => ({ "id": t, "title": page.addTitles[t], "types": [t] }))
                                    : page.addCategories
                Rectangle {
                    id: addCard
                    required property var modelData
                    // A category with one tile adds it at once; a tile in an open category, itself.
                    readonly property bool single: modelData.types.length === 1
                    readonly property string why: single ? page.addWhy(modelData.types[0]) : ""
                    readonly property bool strip: !!page.addOpen && modelData.id === "timeline"
                    width: strip ? addGrid.width : addGrid.cell
                    height: strip ? Math.min(180, width * 0.22) : width * (page.addOpen ? 0.7 : 0.82)
                    radius: 12
                    color: addTap.pressed ? Theme.c("#e3e8ec") : Theme.c("#f1f4f6")
                    border.color: Theme.c("#d5dbe0")
                    opacity: why === "" ? 1 : 0.55
                    // Its pictures: the first three of its tiles, side by side (overlapping a
                    // little); the rest are seen once it's open.
                    Item {
                        id: pics
                        anchors { left: parent.left; right: parent.right; top: parent.top; bottom: cardTitle.top; margins: 10 }
                        // A value's tile shows its looks instead: a number,
                        // a half dial and a dial; a percentage as a number, bar and circle.
                        readonly property var items: page.addLooks[addCard.modelData.id] && !page.addOpen
                                                     ? page.addLooks[addCard.modelData.id]
                                                     : addCard.modelData.types.slice(0, 3).map(t => ({ "type": t, "shape": "" }))
                        readonly property int n: items.length
                        Repeater {
                            model: pics.items
                            TilePreview {
                                required property var modelData
                                required property int index
                                readonly property real w: pics.n === 1 ? pics.width : pics.width / (pics.n * 0.8 + 0.2)
                                x: pics.n === 1 ? 0 : index * w * 0.8
                                width: w
                                height: pics.height
                                type: modelData.type
                                shape: modelData.shape
                                palette: page.tilePalette
                                window: page.window
                            }
                        }
                    }
                    Text {
                        id: cardTitle
                        anchors { left: parent.left; right: parent.right; bottom: whyText.visible ? whyText.top : parent.bottom
                                  leftMargin: 10; rightMargin: 10; bottomMargin: whyText.visible ? 0 : 10 }
                        horizontalAlignment: Text.AlignHCenter
                        elide: Text.ElideRight
                        text: addCard.modelData.title
                        font.pixelSize: 17
                        font.bold: true
                        color: Theme.c("#1b1f24")
                    }
                    // Under the name: why it can't go here; else, for a tile that shows one of
                    // many values, how many (the picture's one value could
                    // read as the only one).
                    readonly property int count: single && ["number", "percent", "bars"].indexOf(modelData.types[0]) >= 0
                                                 ? page.valueCount(modelData.types[0]) : -1
                    readonly property string sub: count < 0 ? "" : count === 0 ? "None sent yet"
                                                : count === 1 ? "1 value to choose from" : count + " values to choose from"
                    Text {
                        id: whyText
                        visible: addCard.why !== "" || addCard.sub !== ""
                        anchors { left: parent.left; right: parent.right; bottom: parent.bottom; margins: 8 }
                        horizontalAlignment: Text.AlignHCenter
                        elide: Text.ElideRight
                        text: addCard.why !== "" ? addCard.why : addCard.sub
                        font.pixelSize: 13
                        color: addCard.why !== "" ? Theme.c("#9a3412") : Theme.c("#5b6670")
                    }
                    TapHandler {
                        id: addTap
                        gesturePolicy: TapHandler.ReleaseWithinBounds
                        onTapped: {
                            if (!addCard.single) page.addCategory = addCard.modelData.id
                            else page.addKind(addCard.modelData.types[0])
                        }
                    }
                }
            }
        }
    }
}
