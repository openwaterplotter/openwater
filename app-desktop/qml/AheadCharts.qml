// While dangers ahead (FR-NAV-012) looks on a less detailed chart than there is, or where nothing
// is charted, this says so, with Download where there's a better chart to be had. No way to close
// it: with no warning on the screen, nothing else says that small dangers may be missing. It goes
// once the charts are there or the boat has moved on. Main.qml places it.
import QtQuick

Rectangle {
    id: aheadCharts
    // The core's ahead.charts ({detail: "less" or "none", download: [lat, lon] or null}), or null.
    property var charts: null
    // The widest it may be: longer words wrap.
    property real maxWidth: 400
    signal download(real lat, real lon)

    // Whether there's anything to say.
    readonly property bool needed: !!charts

    readonly property bool none: !!charts && charts.detail === "none"
    readonly property var at: charts ? charts.download || null : null
    readonly property real buttonRoom: at ? get.width + 8 : 0

    width: words.x + words.width + (at ? buttonRoom + 6 : 16)
    height: Math.max(44, words.height + 20)
    radius: 22
    color: Theme.c("#e6ffffff")
    border.color: Theme.c("#33000000")
    // Its own taps, not the chart's under it.
    TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds }

    Rectangle {
        id: dot
        x: 14
        anchors.verticalCenter: parent.verticalCenter
        width: 14; height: 14; radius: 7
        color: Theme.keep("#ea580c")
    }
    Text {
        id: words
        x: dot.x + dot.width + 8
        anchors.verticalCenter: parent.verticalCenter
        width: Math.min(implicitWidth, aheadCharts.maxWidth - x - aheadCharts.buttonRoom - 16)
        wrapMode: Text.WordWrap
        font.pixelSize: 15
        color: Theme.c("#1b1f24")
        text: aheadCharts.none ? "Dangers ahead: no chart here" : "Dangers ahead: less detailed chart here"
    }
    AppButton {
        id: get
        visible: !!aheadCharts.at
        anchors { right: parent.right; rightMargin: 4; verticalCenter: parent.verticalCenter }
        implicitWidth: labelWidth + 28
        implicitHeight: 36
        radius: 18
        frame: 0
        fill: Theme.keep("#ea580c")
        textColor: Theme.keep("white")
        font.pixelSize: 15
        font.bold: true
        text: "Download"
        onClicked: aheadCharts.download(aheadCharts.at[0], aheadCharts.at[1])
    }
}
