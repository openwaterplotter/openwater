// Who gives a value, in a line under its name (FR-DAT-015): "From instruments", "Calculated by
// OpenWater from apparent wind and GPS speed". It follows the value: an instrument may start or
// stop while it's read.
import QtQuick

Row {
    id: row
    // The value, one of the core's `boatValues`; nothing is said of one that isn't there.
    property var value
    // Before the words, where a dialog lists several: "True wind".
    property string about: ""
    // What it was worked out from too, on as many lines as it takes; else one line.
    property bool full: true
    // Signal K's own name for the source, for those who asked for its names.
    property bool named: false
    property color color: Theme.c("#5b6670")
    visible: !!value && value.origin !== undefined
    spacing: 7
    SourceIcon {
        id: icon
        y: (metrics.height - height) / 2
        origin: row.visible ? row.value.origin : ""
        color: row.color
    }
    Text {
        width: row.width - icon.width - row.spacing
        wrapMode: row.full ? Text.WordWrap : Text.NoWrap
        elide: row.full ? Text.ElideNone : Text.ElideRight
        // The source's name is whatever a server sends.
        textFormat: Text.PlainText
        text: {
            const v = row.value
            if (!v || v.origin === undefined) return ""
            return (row.about ? row.about + ": " : "") + v.origin_text
                + (row.full && v.origin_how ? " " + v.origin_how : "")
                + (row.named && v.origin_name ? " (" + v.origin_name + ")" : "")
        }
        font.pixelSize: 14
        color: row.color
        FontMetrics { id: metrics; font.pixelSize: 14 }
    }
}
