// A clock tile (docs/10 §10.12): the time, large, with the day and date and
// the time zone. It's the Clock's time (§10.7): with the timeline moved, the time shown there,
// in amber, with how far from now. Its time zone is this device's, the boat's (from the GPS), UTC
// or one chosen (set up by the page, which works out the zone's offset).
import QtQuick
import "Times.js" as Times

Rectangle {
    id: tile
    // Milliseconds since 1970, the time to show.
    property real at: Date.now()
    // The timeline's offset from now, seconds (0: now), and in words.
    property real timeShift: 0
    property string shiftText: ""
    // The zone's offset from UTC at that time, seconds; NaN: this device's own zone.
    property real zoneOffset: NaN
    // What the zone is called on the tile ("Boat", "UTC", "Paris"); "" for this device's.
    property string zoneName: ""
    property string name: ""
    property string palette: "day"
    property string layout: "standard"
    property string labelAlign: "center"
    property string valueAlign: "center"

    readonly property bool far: layout === "far"
    readonly property bool shifted: timeShift !== 0
    function c(day) { return Theme.at(day, palette, false) }
    readonly property real margin: 8 + border.width
    readonly property int align: valueAlign === "left" ? Text.AlignLeft : valueAlign === "right" ? Text.AlignRight : Text.AlignHCenter

    // The clock's fields in its zone: this device's from the Date as it is; another's from the
    // Date moved by that zone's offset, read as UTC (JavaScript can't format in another zone).
    readonly property bool ownZone: isNaN(zoneOffset)
    readonly property var d: ownZone ? new Date(at) : new Date(at + zoneOffset * 1000)
    readonly property var days: ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"]
    readonly property var months: ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]
    // 12-hour with AM/PM, or 24-hour (setting "units.time", passed in by the page).
    property bool clock12: false
    function hm(h, m) { return Times.hm(h, m, clock12) }
    readonly property string timeText: ownZone ? hm(d.getHours(), d.getMinutes()) : hm(d.getUTCHours(), d.getUTCMinutes())
    readonly property string dateText: ownZone ? days[d.getDay()] + " " + months[d.getMonth()] + " " + d.getDate()
                                               : days[d.getUTCDay()] + " " + months[d.getUTCMonth()] + " " + d.getUTCDate()
    // "UTC−8", "UTC+5:30", "UTC".
    readonly property string offsetText: Times.utcText(ownZone ? -new Date(at).getTimezoneOffset() : Math.round(zoneOffset / 60))

    color: c("#ffffff")
    border.color: shifted ? Theme.keep("#b7791f") : c("#d5dbe0")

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

    // The time as big as fits, the date and zone (and how far from now) under it.
    Text {
        id: time
        x: tile.margin
        y: label.y + label.height
        width: parent.width - 2 * tile.margin
        height: Math.max(1, (tile.height - y - tile.margin) * 0.68)
        horizontalAlignment: tile.align
        verticalAlignment: Text.AlignVCenter
        fontSizeMode: Text.Fit
        minimumPixelSize: 12
        font.pixelSize: 120
        font.bold: true
        text: tile.timeText
        color: tile.shifted ? Theme.keep("#b7791f") : tile.c("#1b1f24")
    }
    Text {
        x: tile.margin
        y: time.y + time.height
        width: parent.width - 2 * tile.margin
        height: Math.max(1, tile.height - y - tile.margin)
        horizontalAlignment: tile.align
        verticalAlignment: Text.AlignTop
        fontSizeMode: Text.Fit
        minimumPixelSize: 10
        font.pixelSize: 22
        elide: Text.ElideRight
        text: tile.dateText + "  " + (tile.zoneName !== "" ? tile.zoneName + " " : "") + tile.offsetText
              + (tile.shifted ? "  ·  " + tile.shiftText : "")
        color: tile.shifted ? Theme.keep("#b7791f") : tile.c("#5b6670")
    }
}
