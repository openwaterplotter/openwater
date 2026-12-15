// A download on a limited connection (FR-ACQ-006): a laptop on a phone's hotspot, or a
// connection Windows is told is metered, while Settings, Connections doesn't allow it. The
// download waits in CoreBridge (meteredAsk) for the answer here: this time, always, or not now.
//
// The wind turned on with no forecast here, or an old one, and only a limited connection to get
// one asks the same, after a moment (how old the wind shown is comes with its answer); not
// again for an hour after Not now.
import QtQuick

Rectangle {
    id: metered
    required property var core
    // Main.qml: pastTime, downloadWind and the chart shown (whether its wind is on).
    required property var app

    readonly property var ask: core.meteredAsk || {}
    readonly property bool asking: ask.cmd !== undefined
    // Date.now() before which the wind doesn't ask again.
    property real windAskAfter: 0
    readonly property bool windWaits: {
        const n = core.network || {}, w = core.weather || {}
        return n.metered === true && n.may_download !== true && w.needs_wifi === true
            && (typeof w.shown_made_unix !== "number" || w.newer_likely === true)
    }

    // What's to be downloaded, and how much.
    function words() {
        const w = core.weather || {}
        switch (ask.cmd) {
        case "weather_download":
            return typeof w.shown_made_unix === "number"
                ? "The wind forecast here is from " + app.pastTime(w.shown_made_unix) + ". A newer one uses a few MB."
                : "There's no wind forecast here yet. Getting it uses a few MB."
        case "charts_refresh": return "The list of charts is about 10 MB."
        case "charts_get": {
            const b = (core.charts || {}).get_size || 0
            return b > 0 ? "These charts are " + Math.max(1, Math.round(b / 1e6)) + " MB." : "Charts can be large."
        }
        default: return "Chart updates can be large."
        }
    }
    function no() {
        if (ask.cmd === "weather_download") windAskAfter = Date.now() + 3600 * 1000
        core.meteredAnswer("no")
    }

    Timer {
        id: windMeteredAsk
        interval: 1500
        onTriggered: if (metered.windWaits && metered.app.shownChart && metered.app.shownChart.windLayerOn
                         && !metered.asking && Date.now() >= metered.windAskAfter) metered.app.downloadWind()
    }
    Connections {
        target: metered.app.shownChart
        function onWindLayerOnChanged() { if (metered.app.shownChart.windLayerOn) windMeteredAsk.restart() }
    }

    visible: asking
    color: Theme.keep("#66000000")
    TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: metered.no() }
    Rectangle {
        anchors.centerIn: parent
        width: Math.min(460, parent.width - 32)
        height: meteredColumn.implicitHeight + 40
        radius: 16
        color: Theme.c("#ffffff")
        TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds }
        MouseArea { anchors.fill: parent; acceptedButtons: Qt.NoButton; onWheel: wheel => wheel.accepted = true }
        Column {
            id: meteredColumn
            anchors { left: parent.left; right: parent.right; top: parent.top; margins: 20 }
            spacing: 12
            Text { text: "Use this connection?"; font.pixelSize: 22; font.bold: true; color: Theme.c("#1b1f24") }
            Text {
                width: parent.width
                wrapMode: Text.WordWrap
                text: "This computer is on a connection with a data limit, like a phone's hotspot. " + (metered.asking ? metered.words() : "")
                font.pixelSize: 16
                color: Theme.c("#1b1f24")
            }
            Text {
                width: parent.width
                wrapMode: Text.WordWrap
                text: "Always is for charts and weather. Change it in Settings, Connections."
                font.pixelSize: 14
                color: Theme.c("#5b6670")
            }
            Flow {
                width: parent.width
                spacing: 10
                Rectangle {
                    width: meteredOnceText.implicitWidth + 48
                    height: 48
                    radius: 8
                    color: Theme.c("#1e2a33")
                    Text { id: meteredOnceText; anchors.centerIn: parent; text: "Just this time"; font.pixelSize: 17; color: Theme.c("white") }
                    TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: metered.core.meteredAnswer("once") }
                }
                DialogButton { text: "Always"; onClicked: metered.core.meteredAnswer("always") }
                DialogButton { text: "Not now"; onClicked: metered.no() }
            }
        }
    }
}
