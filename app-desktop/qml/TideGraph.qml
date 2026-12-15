// The tide around the time shown (FR-ENV-001): a day's width of the curve under
// a red line pinned in its middle, labelled with that time. Drag it and the curve moves under
// the line: that opens the timeline, and the two show one time, as both read the Clock. Each
// high and low has its height and time, heights above chart datum, which a very low tide goes
// below, so the zero line is drawn when it's in view.
// Shown in the tide card of the chart's tap panel (Main.qml).
import QtQuick

Canvas {
    id: graph
    // Main.qml: the clock, the timeline (offset, scrubbing) and the units.
    required property var app
    property var tide: null
    // The time shown, unix seconds: live, ahead of the answer that follows it.
    readonly property real centre: graph.app.clockNow / 1000 + graph.app.timeOffset
    // Repainted when the unit or the palette changes too: both are read in the paint.
    readonly property string look: graph.app.heightU.symbol + Theme.palette + graph.app.clock12
    renderTarget: Canvas.Image
    onTideChanged: requestPaint()
    onCentreChanged: requestPaint()
    onLookChanged: requestPaint()
    onWidthChanged: requestPaint()
    onVisibleChanged: if (visible) requestPaint()
    DragHandler {
        target: null
        // Only where there's a timeline to come back to now with.
        enabled: graph.app.timeMovable
        yAxis.enabled: false
        property real lastX: 0
        property real raw: 0
        onActiveChanged: {
            graph.app.graphScrubbing = active
            if (!active) return
            graph.app.openTimeBar()
            raw = graph.app.timeOffset
            lastX = centroid.position.x
        }
        onCentroidChanged: {
            if (!active) return
            // The curve follows the finger: right is earlier.
            raw = Math.max(graph.app.earliestOffset, Math.min(graph.app.latestOffset,
                                       raw - (centroid.position.x - lastX) / graph.width * 86400))
            lastX = centroid.position.x
            graph.app.scrubTo(raw)
        }
    }
    onPaint: {
        const ctx = getContext("2d")
        ctx.reset()
        const t = tide
        if (!t || !t.curve || t.curve.length < 2 || width <= 0) return
        const ink = Theme.c("#1b1f24"), soft = Theme.c("#5b6670"), red = Theme.keep("#e0201b")
        const heights = t.curve.map(p => p[1])
        const low = Math.min(...heights), high = Math.max(...heights)
        // Room for the time at the top, a label above the highs and below the lows, the hours.
        const top = 50, bottom = height - 50
        const span = Math.max(high - low, 0.1)
        const xOf = u => width / 2 + (u - centre) / 86400 * width
        const yOf = h => bottom - (h - low) / span * (bottom - top)

        ctx.beginPath()
        ctx.moveTo(xOf(t.curve[0][0]), height - 18)
        for (const p of t.curve) ctx.lineTo(xOf(p[0]), yOf(p[1]))
        ctx.lineTo(xOf(t.curve[t.curve.length - 1][0]), height - 18)
        ctx.closePath()
        ctx.fillStyle = Theme.c("#bcd7ef")
        ctx.fill()
        ctx.beginPath()
        t.curve.forEach((p, i) => i === 0 ? ctx.moveTo(xOf(p[0]), yOf(p[1])) : ctx.lineTo(xOf(p[0]), yOf(p[1])))
        ctx.strokeStyle = Theme.c("#1f5f99")
        ctx.lineWidth = 2
        ctx.stroke()

        if (low < 0 && high > 0) {
            ctx.beginPath()
            ctx.moveTo(0, yOf(0))
            ctx.lineTo(width, yOf(0))
            ctx.strokeStyle = soft
            ctx.lineWidth = 1
            ctx.setLineDash([3, 3])
            ctx.stroke()
            ctx.setLineDash([])
        }

        // The hours, by the clock, every six; midnight says the day. From the start of the day
        // the diagram starts in, so up to two days of them.
        ctx.font = "12px sans-serif"
        ctx.fillStyle = soft
        ctx.textBaseline = "alphabetic"
        ctx.textAlign = "center"
        const from = new Date((centre - 43200) * 1000)
        for (let h = 0; h <= 48; h += 6) {
            const at = new Date(from.getFullYear(), from.getMonth(), from.getDate(), h)
            const x = xOf(at.getTime() / 1000)
            if (x < 16 || x > width - 16) continue
            ctx.fillText(h % 24 === 0 ? Qt.formatDateTime(at, "ddd") : graph.app.hourMark(at), x, height - 3)
        }

        // Each high above the curve and each low below it, kept on the graph; where two
        // crowd (a nearly flat diurnal tide), the first only.
        const lastX = { "high": -1000, "low": -1000 }
        for (const turn of t.turns) {
            const x = xOf(turn.unix)
            if (x < -20 || x > width + 20) continue
            const side = turn.high ? "high" : "low"
            if (x - lastX[side] < 56) continue
            lastX[side] = x
            const lx = Math.max(24, Math.min(width - 24, x))
            const y = yOf(turn.height_m)
            ctx.fillStyle = ink
            ctx.font = "bold 12px sans-serif"
            ctx.fillText(graph.app.tideHeightText(turn.height_m), lx, turn.high ? y - 19 : y + 16)
            ctx.fillStyle = soft
            ctx.font = "12px sans-serif"
            ctx.fillText(graph.app.timeOfDay(turn.unix), lx, turn.high ? y - 6 : y + 30)
        }

        // The time shown: the line, the dot on the curve, and what time that is.
        const x = width / 2
        ctx.beginPath()
        ctx.moveTo(x, 16)
        ctx.lineTo(x, height - 18)
        ctx.strokeStyle = red
        ctx.lineWidth = 1.5
        ctx.stroke()
        const next = t.curve.findIndex(p => p[0] >= centre)
        if (next > 0) {
            const a = t.curve[next - 1], b = t.curve[next]
            const dot = a[1] + (b[1] - a[1]) * (centre - a[0]) / (b[0] - a[0])
            ctx.beginPath()
            ctx.arc(x, yOf(dot), 5, 0, 2 * Math.PI)
            ctx.fillStyle = red
            ctx.fill()
        }
        ctx.fillStyle = red
        ctx.font = "bold 13px sans-serif"
        ctx.fillText(graph.app.dayAndTime(centre), x, 12)
    }
}
