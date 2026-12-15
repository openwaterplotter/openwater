// The anchor alarm tile (FR-NAV-011, docs/10 §10.12): a circle round the
// anchor as wide as the alarm distance, the boat in it as the chart's red arrow, and its trail
// since the anchor went down. Two modes: not anchored, the buttons drop the anchor where the boat
// is or at a typed position; anchored, it watches, and turns red when the boat drags past the
// circle. The core keeps the anchor and decides the alarm (anchor.rs); this only draws it.
//
// The picture is a Canvas, repainted when what it draws changes (`paintKey`); the boat is an
// Image over it, so it turns smoothly.
import QtQuick
import "DashLayout.js" as L

Rectangle {
    id: tile
    // The core's `alarm.anchor` ({lat, lon, radius_m, distance_m, bearing_deg, alarm, silenced,
    // trail}), or null when not anchored.
    property var anchor: null
    // The alarm distance when not anchored (the setting), metres.
    property real radiusM: 30
    property bool hasPosition: false
    property bool stale: false
    property real lat: NaN
    property real lon: NaN
    // The compass heading, degrees true; NaN without a compass.
    property real heading: NaN
    // Another direction for the boat when there's no compass and no anchor: its course.
    property real course: NaN
    // The course is only the last known one (or there's none): the arrow is faded, as on the chart.
    property bool courseUncertain: false
    // The app's window, which writes lengths in the user's units (Main.qml unitText).
    property var app: null
    property string boatIcon: ""
    property string boatIconStale: ""
    property string name: ""
    property string palette: "day"
    property string labelAlign: "center"
    // In edit mode the buttons don't work: a tap sets up the tile.
    property bool editing: false
    // The chart behind the circle (off by default: it's a second map to draw,
    // which costs on a Pi): a ChartView as a backdrop, needing the window, and a view name of its
    // own for what it asks the core.
    property bool showChart: false
    property var window: null
    property string viewName: ""
    signal dropHere()
    signal typePosition()
    signal raise()
    // The anchor tapped: adjust where it is.
    signal adjust()

    function c(day) { return Theme.at(day, palette, false) }
    readonly property real margin: 8 + border.width
    readonly property bool anchored: anchor !== null
    readonly property string why: anchored && anchor.alarm ? anchor.alarm : ""
    readonly property bool danger: why !== ""
    readonly property real radius_m: anchored ? anchor.radius_m : radiusM
    function lengthText(m) { return app ? app.unitText("whole_height", m) : "" }
    // The alarm distance as it's set (DashboardPage: whole metres, or feet by 5).
    function radiusText(m) { return app ? app.unitText("limit_height", m) : "" }

    color: c("#ffffff")
    border.color: danger ? Theme.keep("#d92d20") : c("#d5dbe0")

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
        font.pixelSize: Math.max(13, Math.min(20, tile.height * 0.06))
        color: tile.c("#5b6670")
    }

    // ---- The picture: metres east and north of its centre (the anchor; the boat before it's
    // dropped), scaled so the circle fits with a margin, and the boat and trail when outside it.
    readonly property var centre: anchored ? [anchor.lat, anchor.lon] : [lat, lon]
    readonly property var boatAt: hasPosition && !isNaN(lat) && !isNaN(centre[0])
                                  ? L.anchorOffset(centre[0], centre[1], lat, lon) : null
    // Without a position (none, or the timeline at another time): no boat, no trail, no distance.
    readonly property var trailAt: anchored && hasPosition ? (anchor.trail || []).map(p => L.anchorOffset(anchor.lat, anchor.lon, p[0], p[1])) : []
    readonly property real span: {
        let far = boatAt ? Math.hypot(boatAt[0], boatAt[1]) : 0
        for (const p of trailAt) far = Math.max(far, Math.hypot(p[0], p[1]))
        return L.anchorSpan(radius_m, far)
    }
    readonly property real scale: Math.max(1, Math.min(picture.width, picture.height) / 2 - 6) / span
    function px(m) { return [picture.width / 2 + m[0] * scale, picture.height / 2 - m[1] * scale] }
    // The bow: the compass heading, else towards the anchor, else (not anchored) the course.
    readonly property real bow: !isNaN(heading) ? heading
                              : anchored && typeof anchor.bearing_deg === "number" ? anchor.bearing_deg
                              : !isNaN(course) ? course : 0
    // The bow from a compass, the anchor or a current course; otherwise a guess, shown faded
    // (one symbol for the boat, with a subtle sign when its way is unknown).
    readonly property bool bowKnown: !isNaN(heading)
                                     || (anchored && typeof anchor.bearing_deg === "number")
                                     || (!isNaN(course) && !courseUncertain)

    Item {
        id: picture
        anchors { left: parent.left; right: parent.right; top: label.bottom; bottom: status.top
                  margins: tile.margin; topMargin: 2; bottomMargin: 4 }
        clip: true
        // The chart behind, at the picture's scale, north up, centred where the picture is.
        Loader {
            id: backdrop
            anchors.fill: parent
            active: tile.showChart && !!tile.window && !isNaN(tile.centre[0])
            sourceComponent: Component {
                ChartView {
                    window: tile.window
                    core: tile.window.core
                    chartStyles: tile.window.chartStyles
                    viewName: tile.viewName
                    backdrop: true
                    shown: tile.visible
                    layers: ({ "ais": false, "tides": false, "currents": false, "wind": false })
                    showRoute: false
                    showRouteBar: false
                    showSpeed: false
                    showLayersButton: false
                }
            }
            readonly property string viewKey: [tile.centre[0], tile.centre[1], tile.scale, width, height].join("|")
            function place() { if (item) item.showAt(tile.centre[0], tile.centre[1], 1 / tile.scale) } // qmllint disable missing-property
            onViewKeyChanged: place()
            onLoaded: place()
            // The map gets its size a moment after it's made.
            Timer { running: backdrop.status === Loader.Ready; interval: 500; onTriggered: backdrop.place() }
        }
        Canvas {
            id: canvas
            anchors.fill: parent
            readonly property string paintKey: [width, height, tile.scale, tile.radius_m, tile.anchored, tile.danger,
                                                tile.palette, tile.showChart, tile.trailAt.length,
                                                tile.trailAt.length ? tile.trailAt[tile.trailAt.length - 1].join() : ""].join("|")
            onPaintKeyChanged: requestPaint()
            onPaint: {
                const g = getContext("2d")
                g.reset()
                const mid = tile.px([0, 0])
                const r = tile.radius_m * tile.scale
                const ink = tile.danger ? Theme.keep("#d92d20") : tile.c("#1d4ed8")
                // The circle: filled lightly, solid round a dropped anchor, dashed before.
                g.beginPath()
                g.arc(mid[0], mid[1], r, 0, 2 * Math.PI)
                // A little stronger over the chart, to stand out from its colors.
                g.globalAlpha = tile.showChart ? 0.14 : 0.08
                g.fillStyle = ink
                g.fill()
                g.globalAlpha = 1
                g.lineWidth = 2
                g.strokeStyle = ink
                if (!tile.anchored) g.setLineDash([6, 5])
                g.stroke()
                g.setLineDash([])
                // The trail since the anchor went down.
                if (tile.trailAt.length > 1) {
                    g.beginPath()
                    tile.trailAt.forEach((p, i) => {
                        const q = tile.px(p)
                        if (i === 0) g.moveTo(q[0], q[1])
                        else g.lineTo(q[0], q[1])
                    })
                    if (tile.boatAt) {
                        const b = tile.px(tile.boatAt)
                        g.lineTo(b[0], b[1])
                    }
                    // Yellow on a dark edge, as the chart draws a track.
                    g.lineJoin = "round"
                    g.lineCap = "round"
                    g.globalAlpha = 0.7
                    g.lineWidth = 4
                    g.strokeStyle = Theme.keep("#713f12")
                    g.stroke()
                    g.globalAlpha = 1
                    g.lineWidth = 2.2
                    g.strokeStyle = Theme.keep("#facc15")
                    g.stroke()
                }
                if (tile.anchored) drawAnchor(g, mid[0], mid[1], tile.c("#1b1f24"))
            }
            // An anchor: a ring, the shank, the stock across it, and the arms curving up to the
            // flukes; about 22 px tall.
            function drawAnchor(g, x, y, ink) {
                g.save()
                g.translate(x, y)
                g.strokeStyle = ink
                g.lineWidth = 2.2
                g.lineCap = "round"
                g.beginPath(); g.arc(0, -8, 2.6, 0, 2 * Math.PI); g.stroke()
                g.beginPath(); g.moveTo(0, -5.4); g.lineTo(0, 11); g.stroke()
                g.beginPath(); g.moveTo(-5, -2); g.lineTo(5, -2); g.stroke()
                g.beginPath(); g.arc(0, 2, 9, 0.2 * Math.PI, 0.8 * Math.PI); g.stroke()
                g.beginPath(); g.moveTo(-9, 3); g.lineTo(-7.3, 6.8); g.stroke()
                g.beginPath(); g.moveTo(9, 3); g.lineTo(7.3, 6.8); g.stroke()
                g.restore()
            }
        }
        // The anchor, to tap: a finger's width round it (locked).
        Item {
            visible: tile.anchored && !tile.editing
            readonly property var at: tile.px([0, 0])
            x: at[0] - width / 2
            y: at[1] - height / 2
            width: 56; height: 56
            TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: tile.adjust() }
        }
        // The boat, as on the chart: the red arrow, gray when the position is old.
        Image {
            visible: !!tile.boatAt
            readonly property var at: tile.boatAt ? tile.px(tile.boatAt) : [0, 0]
            x: at[0] - width / 2
            y: at[1] - height / 2
            width: 28; height: 28
            rotation: tile.bow
            opacity: tile.bowKnown ? 1 : 0.55
            source: tile.stale ? tile.boatIconStale : tile.boatIcon
        }
    }

    // ---- What's happening, in words: how far, or what's wrong. ----
    Column {
        id: status
        anchors { left: parent.left; right: parent.right; bottom: buttons.top; margins: tile.margin; bottomMargin: 6 }
        spacing: 0
        Text {
            width: parent.width
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.WordWrap
            maximumLineCount: 2
            elide: Text.ElideRight
            font.pixelSize: Math.max(14, Math.min(22, tile.height * 0.065))
            font.bold: true
            color: tile.danger ? Theme.keep("#d92d20") : tile.c("#1b1f24")
            text: tile.why === "dragging" ? "Dragging: " + tile.lengthText(tile.anchor.distance_m || 0) + " from the anchor"
                : tile.why === "no_position" ? "No position: the anchor isn't being watched"
                : tile.anchored ? (tile.hasPosition && typeof tile.anchor.distance_m === "number" ? tile.lengthText(tile.anchor.distance_m) + " from the anchor"
                                                                              : "Waiting for a position")
                : "Not anchored"
        }
        Text {
            width: parent.width
            horizontalAlignment: Text.AlignHCenter
            elide: Text.ElideRight
            font.pixelSize: Math.max(12, Math.min(16, tile.height * 0.05))
            color: tile.c("#5b6670")
            text: (tile.anchored && tile.anchor.silenced ? "Silenced · " : "") + "Alarm beyond " + tile.radiusText(tile.radius_m)
        }
    }

    // ---- Its buttons (locked): drop here or at a typed position; raise. ----
    Row {
        id: buttons
        anchors { horizontalCenter: parent.horizontalCenter; bottom: parent.bottom; bottomMargin: tile.margin }
        spacing: 8
        readonly property real each: (tile.width - 2 * tile.margin - spacing) / 2
        TileButton {
            visible: !tile.anchored
            width: buttons.each
            text: tile.hasPosition && !tile.stale ? "Drop anchor here" : "No position yet"
            filled: true
            enabled: tile.hasPosition && !tile.stale
            onClicked: tile.dropHere()
        }
        TileButton {
            visible: !tile.anchored
            width: buttons.each
            text: "Type position"
            onClicked: tile.typePosition()
        }
        TileButton {
            visible: tile.anchored
            width: tile.width - 2 * tile.margin
            text: "Raise anchor"
            onClicked: tile.raise()
        }
    }

    component TileButton: AppButton {
        property bool filled: false
        height: 44
        // Not while the dashboard is being arranged; not faded for it either.
        active: !tile.editing
        opacity: enabled ? 1 : 0.5
        ink: tile.c("#1e2a33")
        fill: filled ? tile.c("#1e2a33") : "transparent"
        frame: filled ? 0 : 1.5
        textColor: filled ? tile.c("#ffffff") : tile.c("#1e2a33")
        font.bold: true
    }
}
