// Day and night along a bar: today from midnight to midnight where the boat
// is, shaded by how light it is (night, nautical twilight, civil twilight, daylight), with the
// hours, a mark at the Clock's time (so it follows the timeline), and what comes next. The page
// gives the stretches from the core's sky (sky.rs, DashLayout.lightStretches) and the words.
import QtQuick

Rectangle {
    id: tile
    // Today's light: [{light, from, to}] (light "day", "civil", "nautical", "night"; unix s), and
    // the day's start and end (midnight to midnight in the tile's time zone), and now.
    property var stretches: []
    property real dayStart: NaN
    property real dayEnd: NaN
    property real now: NaN
    // Each hour mark's words, at 0, 6, 12, 18 and 24 hours into the day ("06:00", or "6 AM").
    property var hourTexts: []
    // What comes next ("Sunset in 2 h 1 min"), sunrise and sunset, and which time.
    property string nextText: ""
    property string riseText: "--"
    property string setText: "--"
    property string zoneText: ""
    property string note: ""
    property string name: ""
    property string palette: "day"
    property string layout: "standard"
    property string labelAlign: "center"

    readonly property bool far: layout === "far"
    function c(day) { return Theme.at(day, palette, false) }
    readonly property real margin: 8 + border.width
    readonly property bool ready: tile.note === "" && stretches.length > 0 && dayEnd > dayStart
    function xAt(t) { return (t - dayStart) / (dayEnd - dayStart) * bar.width }
    // The sky's colour for each light: pale by day, deepening through twilight to night.
    readonly property var lights: ({ "day": Theme.keep("#8fd0f8"), "civil": Theme.keep("#3f86c6"),
                                     "nautical": Theme.keep("#1f4b85"), "night": Theme.keep("#0f2140") })

    color: c("#ffffff")
    border.color: c("#d5dbe0")

    Text {
        id: label
        x: tile.margin
        y: tile.margin
        width: parent.width - 2 * tile.margin
        horizontalAlignment: tile.labelAlign === "left" ? Text.AlignLeft
                           : tile.labelAlign === "right" ? Text.AlignRight : Text.AlignHCenter
        elide: Text.ElideRight
        textFormat: Text.PlainText
        text: tile.name
        font.pixelSize: tile.far ? Math.max(16, Math.min(40, tile.height * 0.14)) : Math.max(13, Math.min(20, tile.height * 0.1))
        font.bold: tile.far
        color: tile.far ? tile.c("#1b1f24") : tile.c("#5b6670")
    }

    Text {
        visible: tile.note !== ""
        anchors { left: parent.left; right: parent.right; top: label.bottom; bottom: parent.bottom; margins: tile.margin }
        horizontalAlignment: Text.AlignHCenter
        verticalAlignment: Text.AlignVCenter
        wrapMode: Text.WordWrap
        text: tile.note
        font.pixelSize: Math.max(13, Math.min(20, tile.height * 0.1))
        color: tile.c("#5b6670")
    }

    // What's next, large, above the bar.
    Text {
        id: next
        visible: tile.ready && text !== ""
        x: tile.margin
        y: label.y + label.height + 2
        width: parent.width - 2 * tile.margin
        height: visible ? Math.max(16, Math.min(34, tile.height * 0.18)) : 0
        horizontalAlignment: Text.AlignHCenter
        verticalAlignment: Text.AlignVCenter
        fontSizeMode: Text.Fit
        minimumPixelSize: 11
        font.pixelSize: height * 0.8
        font.bold: true
        text: tile.nextText
        color: tile.c("#1b1f24")
    }

    // The bar: the day's light, the hour marks under it, the time now over it.
    Item {
        id: bar
        visible: tile.ready
        x: tile.margin
        y: next.y + next.height + 6
        width: parent.width - 2 * tile.margin
        height: Math.max(12, Math.min(44, (tile.height - y - tile.margin) * 0.42))
        Rectangle {
            id: frame
            anchors.fill: parent
            radius: Math.min(6, height / 3)
            color: tile.lights.night
            clip: true
            Repeater {
                model: tile.stretches
                Rectangle {
                    required property var modelData
                    x: tile.xAt(modelData.from)
                    width: Math.max(0, tile.xAt(modelData.to) - x)
                    height: frame.height
                    color: tile.lights[modelData.light] || tile.lights.night
                }
            }
        }
        // Now: a line across the bar with a small mark above it.
        Rectangle {
            visible: !isNaN(tile.now) && tile.now >= tile.dayStart && tile.now <= tile.dayEnd
            x: tile.xAt(tile.now) - width / 2
            y: -4
            width: 3
            height: parent.height + 8
            radius: 1.5
            color: Theme.keep("#f59e0b")
            border.color: tile.c("#1b1f24")
            border.width: 0.5
        }
    }
    // The hours: midnight, 06, noon, 18 and midnight, under their places on the bar.
    Item {
        id: hours
        visible: tile.ready
        x: bar.x
        y: bar.y + bar.height + 2
        width: bar.width
        height: Math.max(12, Math.min(18, tile.height * 0.09))
        // On a narrow bar, only 06, noon and 18: the ends' midnights would run into them.
        readonly property bool narrow: width < 70 * tile.hourTexts.length
        Repeater {
            model: tile.hourTexts
            Text {
                required property string modelData
                required property int index
                readonly property real at: index / 4 * hours.width
                visible: !hours.narrow || (index > 0 && index < 4)
                x: index === 0 ? 0 : index === 4 ? hours.width - width : at - width / 2
                text: modelData
                font.pixelSize: hours.height * 0.85
                color: tile.c("#5b6670")
            }
        }
    }
    // Sunrise and sunset, and which time, as many lines as fit whole.
    Column {
        id: lines
        visible: tile.ready
        anchors { left: parent.left; right: parent.right; top: hours.bottom; bottom: parent.bottom
                  leftMargin: tile.margin; rightMargin: tile.margin; bottomMargin: tile.margin; topMargin: 2 }
        clip: true
        readonly property var texts: ["Sunrise " + tile.riseText + "  ·  Sunset " + tile.setText, tile.zoneText].filter(t => t !== "")
        readonly property int fits: Math.max(0, Math.min(texts.length, Math.floor(height / (10 * 1.35))))
        readonly property real lineSize: Math.max(10, Math.min(16, height / (Math.max(1, fits) * 1.35)))
        Repeater {
            model: lines.texts.slice(0, lines.fits)
            Text {
                required property string modelData
                required property int index
                width: lines.width
                horizontalAlignment: Text.AlignHCenter
                fontSizeMode: Text.HorizontalFit
                minimumPixelSize: 9
                text: modelData
                font.pixelSize: lines.lineSize
                color: index === 0 ? tile.c("#3d4650") : tile.c("#5b6670")
            }
        }
    }
}
