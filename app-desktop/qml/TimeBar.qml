// The timeline (FR-UI-013): the time shown, then a strip of time that moves under
// a line pinned at its left. Drag it, or flick it and it carries on. Route points sit at the times
// the boat arrives at them, from a leave time moved by the grip on the first one. It needs nothing
// on the chart, so a dashboard can use it too (docs/10 §10.7).
import QtQuick
import QtQuick.Shapes

Rectangle {
    id: bar
    required property var app
    required property var core
    // A dashboard's timeline tile: no close button (it's there while the tile is).
    // Its buttons are on the strip, as on the Chart page's: one timeline, the same everywhere,
    // and no card over the chart covering what's there.
    property bool closable: true
    // Its colors: the app's palette, or a dashboard's, so a dark dashboard's timeline is dark
    // too, as the tiles take theirs ("" is the app's).
    property string palette: ""
    function c(day) { return palette === "" ? Theme.c(day) : Theme.at(day, palette, false) }
    function keep(day) { return palette === "" ? Theme.keep(day) : Theme.at(day, palette, true) }
    color: bar.c("#ffffff")

    // An hour is the same length on every screen, about 2 cm: so the 7" screen
    // shows some 6 hours and a 24" monitor a day or more. Screen.pixelDensity is the screen's own
    // (logical) pixels per millimeter; kept to a sane range in case a screen reports nonsense.
    readonly property real pixelsPerMm: Math.max(2.5, Math.min(12, Screen.pixelDensity || 3.8))
    // Fine (the Fine button): a minute as long as an hour, ticks every 10 s, a mark each minute.
    readonly property real pixelsPerHour: 20 * pixelsPerMm * (app.timeFine ? 60 : 1)
    readonly property int tickS: app.timeFine ? 60 : 3600
    // Things on the strip are kept a finger apart (1 cm), not a fixed time apart.
    readonly property real fingerSeconds: Math.max(10 * pixelsPerMm, 36) / pixelsPerHour * 3600
    // Far enough in for the grip, left of a first route point that's on the line.
    readonly property real pinX: 68
    // Seconds from now of the strip: the finger's while it moves, the app's otherwise. The app's goes
    // in 5-minute steps; this keeps the strip smooth.
    property real raw: 0
    readonly property bool scrubbing: scrub.active || scrubFling.running || grip.dragging
    readonly property real shown: scrubbing ? raw : app.timeOffset
    readonly property real at: app.clockNow / 1000 + shown
    function xOf(unix) { return pinX + (unix - at) / 3600 * pixelsPerHour }

    readonly property var plan: core.routePlan || ({})
    readonly property var arrivals: plan.arrivals || []
    // While the grip is held, the whole trip moves by this many seconds; let go and it's saved.
    property real tripShift: 0
    readonly property int firstPoint: arrivals.findIndex(a => a !== null && a !== undefined)
    // Which route points are drawn: a finger apart so they don't pile up, and the first and last
    // always. The others are still on the chart to tap.
    readonly property var drawn: {
        const gap = fingerSeconds
        const out = arrivals.map(() => false)
        let kept = -1, last = -1
        arrivals.forEach((a, i) => {
            if (a === null || a === undefined) return
            last = i
            if (kept < 0 || a - arrivals[kept] >= gap) {
                out[i] = true
                kept = i
            }
        })
        // The last, in place of one too close before it, unless that's the first.
        if (last >= 0 && !out[last]) {
            if (kept !== firstPoint) out[kept] = false
            out[last] = true
        }
        return out
    }
    // Ships passing close: a mark at the time each passes closest, within the
    // alarm's distance and the next hour (holding course and speed, the same figures as the alarm
    // and the ship card); red when it alarms now or will (the timeline shows what's coming, as
    // the tide does), green only when it won't (at the dock, the alarm off).
    // A finger apart, the soonest kept.
    readonly property var passes: {
        const limit = core.settings["alarms.ships_distance"] ?? 926
        const now = app.clockNow / 1000
        const all = []
        for (const s of core.shipList || []) {
            if (s.cpa_m === undefined || s.cpa_m === null || s.tcpa_s === undefined || s.tcpa_s === null) continue
            if (s.cpa_m > limit || s.tcpa_s > 3600 || (s.aton !== undefined && s.aton !== null)) continue
            const alarm = !!s.alarm || (s.alarm_in_s !== undefined && s.alarm_in_s !== null)
            all.push({ "mmsi": s.mmsi, "at": now + s.tcpa_s, "alarm": alarm })
        }
        all.sort((a, b) => a.at - b.at)
        const kept = []
        for (const p of all) {
            const last = kept[kept.length - 1]
            if (!last || p.at - last.at >= fingerSeconds) kept.push(p)
            else if (p.alarm) last.alarm = true
        }
        return kept
    }
    onVisibleChanged: if (!visible) playing = false

    // ---- Play: the time runs on by itself, an hour a second, or four with
    // Faster, to watch the wind change (and the tide, the currents, the ghosts with it). It
    // stops at the end of the wind forecast while the wind is on the chart, else at the end of
    // the timeline; Stop stops it where it is, and so does moving the time any other way (a
    // drag, a tap on a mark, Back to now). ----
    property bool playing: false
    property bool fast: false
    // Where play left the time, to notice it moved by something else.
    property real playAt: 0
    // Where this play stops: at the last route point's arrival when it started before it,
    // so the trip can be watched to its end; played again from there, on
    // to the end.
    property real playStop: 0
    readonly property real playEnd: {
        const f = app.windForecast
        if (!app.windBarbsWanted || !f) return app.latestOffset
        return Math.max(0, Math.min(app.latestOffset, f.last_unix - app.clockNow / 1000))
    }
    function play(faster) {
        fast = faster
        // At the end already: from now again.
        if (app.timeOffset >= playEnd - 60) app.setTimeOffset(0)
        playAt = app.timeOffset
        const times = arrivals.filter(a => a !== null && a !== undefined)
        const arrive = times.length > 0 ? Math.max(...times) + tripShift - app.clockNow / 1000 : null
        playStop = arrive !== null && app.timeOffset < arrive - 60 ? Math.min(arrive, playEnd) : playEnd
        playing = true
    }
    Timer {
        running: bar.playing
        interval: 100
        repeat: true
        onTriggered: {
            if (Math.abs(app.timeOffset - bar.playAt) > 1) {
                bar.playing = false
                return
            }
            // An hour a second (four faster); with Fine a minute (four), the same pace across the
            // strip either way.
            const next = app.timeOffset + (bar.fast ? 4 : 1) * (app.timeFine ? 6 : 360)
            bar.playAt = Math.min(next, bar.playStop)
            app.setTimeOffset(bar.playAt)
            if (next >= bar.playStop) bar.playing = false
        }
    }

    // The wind forecast's own times (every 3 hours for GFS): between them the wind is worked out
    // from the two either side, so these are where it really changes.
    // Where the wind's arrows go: one between each pair of route points,
    // where there's room. With a route: in the middle of each leg (from the leave time to the
    // first route point, then point to point), more along a long one, about one each three
    // hours, spread evenly; none where the leg is too short to hold one between its route
    // points. Without a route: every three hours. Each with the wind sample nearest its time.
    readonly property real windArrowRoomPx: 48
    // The wind on the timeline only along the route: from the leave time to the
    // last route point; none without a route. [start, end] in unix seconds (before the grip's
    // shift), or null.
    // Seconds between the wind band's pieces (the core's, wind::ALONG_STEP_S).
    readonly property real windStep: {
        const d = app.windAlongData
        return d && d.length > 1 ? Math.max(60, d[1].t - d[0].t) : 300
    }
    // The wind band's pieces: one per run of the same color, between the leave time and the last
    // route point. A piece every 5 minutes would be up to 1,200 items, each placed again at every
    // frame of a drag on the Pi.
    readonly property var windPieces: {
        const d = app.windAlongData, span = routeSpan
        if (!d || d.length === 0 || !span) return []
        const out = []
        for (const w of d) {
            const t0 = Math.max(w.t, span[0]), t1 = Math.min(w.t + windStep, span[1])
            if (t1 <= t0) continue
            const c = String(app.windBandColor(w.kn))
            const last = out[out.length - 1]
            if (last && last.c === c && Math.abs(last.t1 - t0) < 1) last.t1 = t1
            else out.push({ "t0": t0, "t1": t1, "c": c })
        }
        return out
    }
    readonly property var routeSpan: {
        const times = arrivals.filter(a => a !== null && a !== undefined)
        if (times.length === 0) return null
        return [Math.min(plan.leave_unix || times[0], times[0]), times[times.length - 1]]
    }
    readonly property var windArrows: {
        const d = app.windAlongData
        if (!d || d.length === 0 || !routeSpan) return []
        const first = d[0].t
        const at = t => d[Math.max(0, Math.min(d.length - 1, Math.round((t - first) / bar.windStep)))]
        const out = []
        const times = arrivals.filter(a => a !== null && a !== undefined)
        const ends = [plan.leave_unix || first].concat(times)
        for (let i = 0; i + 1 < ends.length; i++) {
            const a = ends[i], b = ends[i + 1]
            const span = b - a
            if (span / 3600 * pixelsPerHour < windArrowRoomPx) continue
            const n = Math.max(1, Math.round(span / 10800))
            for (let k = 0; k < n; k++) {
                const t = a + span * (k + 0.5) / n
                if (t < first - 900 || t > d[d.length - 1].t + 900) continue
                out.push({ "t": t, "w": at(t) })
            }
        }
        return out
    }
    readonly property var windTimes: app.windBarbsWanted && app.windForecast ? (app.windForecast.times || []) : []

    function moveStrip(px) {
        raw = Math.max(app.earliestOffset, Math.min(app.latestOffset, raw - px / pixelsPerHour * 3600))
        app.scrubTo(raw)
    }

    Rectangle { anchors { left: parent.left; right: parent.right; top: parent.top } height: 1; color: bar.c("#33000000") }

    // The time shown, and how far from now (the card used to say it).
    Rectangle {
        id: selected
        x: 10; y: 8
        width: 88
        height: parent.height - 16
        radius: 10
        color: app.timeShifted ? bar.keep("#7a5c00") : bar.c("#1e2a33")
        readonly property var date: new Date(app.clockNow + app.timeOffset * 1000)
        Column {
            anchors.centerIn: parent
            Text {
                anchors.horizontalCenter: parent.horizontalCenter
                text: app.timeShifted ? Qt.formatDateTime(selected.date, "ddd d") : "Now"
                font.pixelSize: 13
                color: app.timeShifted ? bar.keep("#ffffff") : bar.c("#ffffff")
            }
            Text {
                anchors.horizontalCenter: parent.horizontalCenter
                text: app.clockOf(selected.date)
                font.pixelSize: 18
                font.bold: true
                color: app.timeShifted ? bar.keep("#ffffff") : bar.c("#ffffff")
            }
            Text {
                visible: app.timeShifted
                anchors.horizontalCenter: parent.horizontalCenter
                width: selected.width - 8
                horizontalAlignment: Text.AlignHCenter
                elide: Text.ElideRight
                text: app.offsetText(app.timeOffset)
                font.pixelSize: 11
                color: bar.keep("#ffffff")
            }
        }
    }

    Item {
        id: track
        anchors { left: selected.right; right: parent.right; top: parent.top; bottom: parent.bottom; margins: 8; rightMargin: 10 }
        clip: true
        Rectangle { anchors.fill: parent; color: bar.c("#eef1f3") }

        // The days, each with its name kept in view. Only what fits is made, and reused as it moves.
        Repeater {
            model: Math.ceil(track.width / bar.pixelsPerHour / 24) + 2
            Rectangle {
                required property int index
                readonly property var start: {
                    const d = new Date(bar.at * 1000)
                    return new Date(d.getFullYear(), d.getMonth(), d.getDate() + index)
                }
                readonly property var end: new Date(start.getFullYear(), start.getMonth(), start.getDate() + 1)
                x: bar.xOf(start.getTime() / 1000)
                width: bar.xOf(end.getTime() / 1000) - x
                height: track.height
                color: start.getDate() % 2 ? bar.c("#eef1f3") : bar.c("#e3e8ec")
                Rectangle { width: 2; height: parent.height; color: bar.c("#8c96a0") }
                Text {
                    x: Math.max(6, bar.pinX + 6 - parent.x)
                    y: 3
                    text: Qt.formatDate(parent.start, "ddd MMM d")
                    font.pixelSize: 12
                    font.bold: true
                    color: bar.c("#3d4650")
                }
            }
        }
        Repeater {
            model: Math.ceil(track.width / (bar.pixelsPerHour * bar.tickS / 3600)) + 3
            Item {
                required property int index
                readonly property real unix: Math.floor(bar.at / bar.tickS) * bar.tickS + (index - 1) * bar.tickS
                readonly property int hour: new Date(unix * 1000).getHours()
                // Every hour named when there's room for it; fine, every minute.
                readonly property bool labelled: app.timeFine || bar.pixelsPerHour >= 50 || hour % 2 === 0
                x: bar.xOf(unix)
                height: track.height
                Rectangle { y: parent.height - height; width: 1; height: parent.labelled ? 12 : 6; color: bar.c("#8c96a0") }
                Text {
                    visible: parent.labelled
                    x: 3
                    y: parent.height - height - 1
                    text: app.timeFine ? app.clockOf(new Date(parent.unix * 1000)) : app.hourMark(new Date(parent.unix * 1000))
                    font.pixelSize: 11
                    color: bar.c("#3d4650")
                }
            }
        }
        // Fine: a small tick every 10 seconds.
        Repeater {
            model: app.timeFine ? Math.ceil(track.width / (bar.pixelsPerHour * 10 / 3600)) + 3 : 0
            Rectangle {
                required property int index
                readonly property real unix: Math.floor(bar.at / 10) * 10 + (index - 1) * 10
                visible: Math.round(unix) % 60 !== 0
                x: bar.xOf(unix)
                y: track.height - height
                width: 1; height: 5
                color: bar.c("#8c96a0")
            }
        }
        // The wind forecast's times: a dot near the top and a faint line down, so where the
        // wind really changes can be seen, and stopped on.
        Repeater {
            model: bar.windTimes
            Item {
                required property real modelData
                x: bar.xOf(modelData)
                visible: x > -6 && x < track.width + 6
                height: track.height
                Rectangle { x: -0.5; width: 1; height: parent.height; color: bar.keep("#1d4f91"); opacity: 0.25 }
                Rectangle { x: -4; y: 22; width: 8; height: 8; radius: 4; color: bar.keep("#1d4f91") }
            }
        }
        // The wind where the boat will be: a band of the map's colors along
        // the strip, a piece per 5 minutes merged where the color stays the same, along the route from the leave time to its last point
        // only, none without a route (at the boat or the map's middle it would say nothing about
        // the trip). Small arrows (windArrows: on each leg) show the way it blows
        // across the boat, the boat heading right along the strip to its next route point:
        // a following wind points right, a head wind left, wind on the port beam
        // down, on the starboard beam up. The compass direction is on the map.
        Item {
            id: windBand
            visible: app.windAlongData.length > 0 && !!bar.routeSpan
            // Through the route points' middles.
            y: (track.height - height) / 2
            width: track.width
            height: 12
            Repeater {
                model: bar.windPieces
                Rectangle {
                    required property var modelData
                    // Moved with the trip while its leave time is dragged, as the route points are.
                    x: bar.xOf(modelData.t0 + bar.tripShift)
                    width: (modelData.t1 - modelData.t0) / 3600 * bar.pixelsPerHour + 0.5
                    visible: x + width > 0 && x < track.width
                    height: windBand.height
                    color: modelData.c
                }
            }
            Repeater {
                model: bar.windArrows
                Item {
                    required property var modelData
                    readonly property var w: modelData.w
                    x: bar.xOf(modelData.t + bar.tripShift) - 8
                    y: -2
                    width: 16; height: 16
                    visible: w.heading !== null && w.heading !== undefined && x > -16 && x < track.width
                    rotation: w.from - (w.heading || 0) + 270
                    Shape {
                        anchors.fill: parent
                        ShapePath {
                            strokeColor: bar.c("#ffffff")
                            strokeWidth: 4
                            fillColor: "transparent"
                            capStyle: ShapePath.RoundCap
                            PathPolyline { path: [Qt.point(8, 14), Qt.point(8, 5)] }
                        }
                        ShapePath {
                            strokeColor: bar.c("#1b1f24")
                            strokeWidth: 1.8
                            fillColor: "transparent"
                            capStyle: ShapePath.RoundCap
                            PathPolyline { path: [Qt.point(8, 14), Qt.point(8, 5)] }
                        }
                        ShapePath {
                            strokeColor: bar.c("#ffffff")
                            strokeWidth: 1
                            fillColor: bar.c("#1b1f24")
                            PathPolyline { path: [Qt.point(8, 1), Qt.point(12, 7), Qt.point(4, 7), Qt.point(8, 1)] }
                        }
                    }
                }
            }
        }
        // Where now is, until the strip has moved it away.
        Rectangle {
            x: bar.xOf(app.clockNow / 1000)
            visible: x > -2 && x < track.width
            width: 2
            height: track.height
            color: bar.keep("#e0201b")
        }

        DragHandler {
            id: scrub
            target: null
            yAxis.enabled: false
            property real lastX: 0
            property real lastMs: 0
            property real speed: 0
            onActiveChanged: {
                if (active) {
                    scrubFling.stop()
                    bar.raw = app.timeOffset
                    lastX = centroid.position.x
                    lastMs = Date.now()
                    speed = 0
                } else if (Date.now() - lastMs < 80 && Math.abs(speed) > 300) {
                    scrubFling.speed = speed
                    scrubFling.start()
                }
            }
            onCentroidChanged: {
                if (!active) return
                const now = Date.now()
                const dx = centroid.position.x - lastX
                speed = dx / Math.max(1, now - lastMs) * 1000
                bar.moveStrip(dx)
                lastX = centroid.position.x
                lastMs = now
            }
        }
        Timer {
            id: scrubFling
            property real speed: 0
            interval: 30
            repeat: true
            onTriggered: {
                bar.moveStrip(speed * 0.03)
                speed *= 0.94
                if (Math.abs(speed) < 40) stop()
            }
        }

        // Joining the grip to its route point.
        Rectangle {
            visible: grip.visible
            x: grip.x + grip.width
            y: (track.height - height) / 2
            width: 14
            height: 4
            color: app.routeColour
        }

        // The route points, at the times the boat arrives. A tap: that place at that time.
        Repeater {
            model: bar.arrivals.length
            Item {
                id: arrivalMark
                required property int index
                readonly property var arrival: bar.arrivals[index]
                readonly property bool known: arrival !== null && arrival !== undefined
                visible: known && !!bar.drawn[index]
                x: known ? bar.xOf(arrival + bar.tripShift) - width / 2 : 0
                y: (track.height - height) / 2
                width: 44; height: 44
                Rectangle {
                    anchors.centerIn: parent
                    width: 28; height: 28; radius: 14
                    color: app.routeColour
                    border.color: app.selectedWp === arrivalMark.index ? bar.keep("#1b1f24") : bar.keep("#ffffff")
                    border.width: app.selectedWp === arrivalMark.index ? 3 : 2.5
                    Text {
                        anchors.centerIn: parent
                        text: arrivalMark.index + 1
                        font.pixelSize: 14
                        font.bold: true
                        color: bar.keep("#ffffff")
                    }
                }
                TapHandler { onTapped: app.timelinePick(parent.index) }
            }
        }

        // The close passes: a small ship mark above a line across the strip. A tap: that time,
        // and the ship's card, so both ghosts show how close it comes.
        Repeater {
            model: bar.passes
            Item {
                required property var modelData
                x: bar.xOf(modelData.at) - width / 2
                width: 44
                height: track.height
                readonly property color ink: modelData.alarm ? bar.keep("#d92d20") : bar.keep("#138a3d")
                Rectangle { anchors.horizontalCenter: parent.horizontalCenter; width: 2; height: parent.height; color: parent.ink; opacity: 0.6 }
                Text {
                    anchors.horizontalCenter: parent.horizontalCenter
                    y: 2
                    text: "▲"
                    font.pixelSize: 16
                    color: parent.ink
                    style: Text.Outline
                    styleColor: bar.c("#ffffff")
                }
                TapHandler {
                    gesturePolicy: TapHandler.ReleaseWithinBounds
                    onTapped: {
                        // Read first: moving the time rebuilds the marks, this one with them.
                        const pass = parent.modelData
                        scrubFling.stop()
                        app.showShip(pass.mmsi)
                        app.setTimeOffset(Math.max(0, pass.at - app.clockNow / 1000))
                    }
                }
            }
        }

        // The grip on route point 1, where the trip starts. No words: the route
        // bar says what it does as it moves.
        // Held near an end of the strip, the strip goes on, so a trip can go days ahead in one drag.
        Item {
            id: grip
            readonly property bool dragging: gripDrag.active
            visible: bar.firstPoint >= 0 && !!bar.plan.movable
            readonly property real pointX: visible ? bar.xOf(bar.arrivals[bar.firstPoint] + bar.tripShift) : 0
            x: pointX - 14 - width
            y: (track.height - height) / 2
            // Generous: touch on the F10R lands well away from where the finger is aimed.
            width: 52; height: 60
            Rectangle {
                id: gripBody
                anchors { right: parent.right; verticalCenter: parent.verticalCenter }
                width: 14; height: 28; radius: 5
                color: app.routeColour
                border.color: bar.keep("#ffffff")
                border.width: 2
                Row {
                    anchors.centerIn: parent
                    spacing: 2
                    Repeater {
                        model: 2
                        Rectangle { width: 1.5; height: 12; color: bar.keep("#ffffff") }
                    }
                }
            }
            property real fingerAt: 0
            property real fingerFrom: 0
            property real stripFrom: 0
            function place() {
                const leave = bar.plan.leave_unix
                const moved = (fingerAt - fingerFrom) / bar.pixelsPerHour * 3600 + bar.raw - stripFrom
                // Not before now.
                bar.tripShift = Math.max(app.clockNow / 1000 - leave, moved)
                app.planShift = bar.tripShift
            }
            DragHandler {
                id: gripDrag
                target: null
                yAxis.enabled: false
                // Takes the finger from the strip behind it.
                grabPermissions: PointerHandler.CanTakeOverFromAnything
                onActiveChanged: {
                    if (active) {
                        scrubFling.stop()
                        bar.raw = app.timeOffset
                        grip.stripFrom = bar.raw
                        grip.fingerFrom = track.mapFromItem(grip, centroid.position).x
                        grip.fingerAt = grip.fingerFrom
                    } else {
                        const leave = Math.round((bar.plan.leave_unix + bar.tripShift) / 300) * 300
                        app.core.routeLeave(leave)
                        // Kept until the core's answer has the trip there, so it doesn't jump back.
                        settle.start()
                    }
                }
                onCentroidChanged: {
                    if (!active) return
                    grip.fingerAt = track.mapFromItem(grip, centroid.position).x
                    grip.place()
                }
            }
            Timer {
                running: gripDrag.active
                interval: 30
                repeat: true
                onTriggered: {
                    const push = grip.fingerAt > track.width - 50 ? 1 : grip.fingerAt < 50 ? -1 : 0
                    if (push === 0) return
                    bar.raw = Math.max(app.earliestOffset, Math.min(app.latestOffset, bar.raw + push * 300))
                    app.scrubTo(bar.raw)
                    grip.place()
                }
            }
            Timer {
                id: settle
                interval: 300
                onTriggered: {
                    bar.tripShift = 0
                    app.planShift = 0
                }
            }
        }

        // The line the selected time sits on.
        Rectangle { x: bar.pinX - 2; width: 3; height: track.height; color: bar.c("#1b1f24") }

        // Its buttons, on the strip, on a dashboard as everywhere: Fine,
        // Now, and Play. Playing: faster (or slower) and stop beside it. Left of the Chart page's ✕.
        Row {
            anchors { right: parent.right; rightMargin: bar.closable ? 46 : 2; verticalCenter: parent.verticalCenter }
            // Fine: seconds at a time; filled while on.
            StripButton {
                glyph: "Fine"
                filled: app.timeFine
                onClicked: app.timeFine = !app.timeFine
            }
            StripButton {
                visible: app.timeShifted && !bar.playing
                glyph: "Now"
                onClicked: {
                    scrubFling.stop()
                    bar.playing = false
                    app.setTimeOffset(0)
                }
            }
            StripButton {
                visible: !bar.playing
                glyph: "▶"
                accessibleName: "Play"
                onClicked: bar.play(false)
            }
            // Playing: twice as fast, or back to the usual speed.
            StripButton {
                visible: bar.playing
                glyph: bar.fast ? "▶" : "▶▶"
                accessibleName: bar.fast ? "Slower" : "Faster"
                onClicked: bar.play(!bar.fast)
            }
            StripButton {
                visible: bar.playing
                glyph: "■"
                accessibleName: "Stop"
                filled: true
                onClicked: bar.playing = false
            }
        }
        component StripButton: Item {
            id: stripButton
            property string glyph: ""
            // What a screen reader says for the glyph.
            property string accessibleName: glyph
            property bool filled: false
            signal clicked()
            width: Math.max(44, stripText.implicitWidth + 28); height: 44
            activeFocusOnTab: true
            Accessible.role: Accessible.Button
            Accessible.name: accessibleName
            Accessible.onPressAction: stripButton.clicked()
            Keys.onSpacePressed: stripButton.clicked()
            Keys.onReturnPressed: stripButton.clicked()
            Keys.onEnterPressed: stripButton.clicked()
            Rectangle {
                anchors { fill: parent; margins: -4 }
                radius: 20
                visible: stripButton.activeFocus
                color: "transparent"
                border.width: 2
                border.color: Theme.keep("#2563eb")
            }
            Rectangle {
                anchors.centerIn: parent
                width: Math.max(32, stripText.implicitWidth + 20); height: 32; radius: 16
                color: stripButton.filled ? bar.c("#1e2a33") : stripTap.pressed ? bar.c("#e3e8ec") : bar.c("#ffffff")
                border.color: bar.c("#5b6670")
                border.width: stripButton.filled ? 0 : 1.5
                Text {
                    id: stripText
                    anchors.centerIn: parent
                    anchors.horizontalCenterOffset: stripButton.glyph === "▶" ? 1 : 0
                    font.letterSpacing: stripButton.glyph === "▶▶" ? -3 : 0
                    text: stripButton.glyph
                    font.pixelSize: stripButton.glyph === "■" ? 13 : stripButton.glyph.length > 2 ? 14 : 16
                    font.bold: stripButton.glyph.length > 2
                    color: stripButton.filled ? bar.c("#ffffff") : bar.c("#1b1f24")
                }
            }
            TapHandler { id: stripTap; gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: stripButton.clicked() }
        }

        // Close: small to look at, the size of a finger to hit.
        Item {
            visible: bar.closable
            anchors { right: parent.right; rightMargin: 2; verticalCenter: parent.verticalCenter }
            width: 44; height: 44
            Rectangle {
                anchors.centerIn: parent
                width: 26; height: 26; radius: 13
                color: bar.c("#ffffff")
                border.color: bar.c("#5b6670")
                border.width: 1.5
                Text { anchors.centerIn: parent; text: "✕"; font.pixelSize: 13; color: bar.c("#1b1f24") }
            }
            TapHandler {
                gesturePolicy: TapHandler.ReleaseWithinBounds
                onTapped: {
                    scrubFling.stop()
                    app.closeTimeBar()
                }
            }
        }
    }
}
