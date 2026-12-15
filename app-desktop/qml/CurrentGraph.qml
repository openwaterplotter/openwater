// The current around the time shown (FR-ENV-002), laid out as the tide's diagram: a day's width
// under a red line pinned in its middle, drag it and the timeline opens and follows. Flood is
// above the zero line and ebb below; the band along the line is slack. A place with offsets
// only has times and strengths from NOAA (the circles) and a curve drawn between, dashed.
// Shown in the current card of the chart's tap panel (Main.qml).
import QtQuick

Canvas {
    id: cg
    // Main.qml: the clock, the timeline (offset, scrubbing) and the units.
    required property var app
    // Not `data`: that's an Item's list of children, and the drag handler below is one.
    property var reading: null
    readonly property real centre: cg.app.clockNow / 1000 + cg.app.timeOffset
    readonly property string look: Theme.palette + cg.app.clock12
    renderTarget: Canvas.Image
    onReadingChanged: requestPaint()
    onCentreChanged: requestPaint()
    onLookChanged: requestPaint()
    onWidthChanged: requestPaint()
    onVisibleChanged: if (visible) requestPaint()
    DragHandler {
        target: null
        // Only where there's a timeline to come back to now with.
        enabled: cg.app.timeMovable
        yAxis.enabled: false
        property real lastX: 0
        property real raw: 0
        onActiveChanged: {
            cg.app.graphScrubbing = active
            if (!active) return
            cg.app.openTimeBar()
            raw = cg.app.timeOffset
            lastX = centroid.position.x
        }
        onCentroidChanged: {
            if (!active) return
            raw = Math.max(cg.app.earliestOffset, Math.min(cg.app.latestOffset,
                                       raw - (centroid.position.x - lastX) / cg.width * 86400))
            lastX = centroid.position.x
            cg.app.scrubTo(raw)
        }
    }
    onPaint: {
        const ctx = getContext("2d")
        ctx.reset()
        const c = reading
        if (!c || !c.curve || c.curve.length < 2 || width <= 0) return
        const ink = Theme.c("#1b1f24"), soft = Theme.c("#5b6670"), red = Theme.keep("#e0201b")
        const flood = cg.app.currentInk, ebb = cg.app.currentInk
        const peak = Math.max(1, ...c.curve.map(p => Math.abs(p[1])))
        // Room above for the time and a strongest flood's label, below for a strongest ebb's and
        // the hours.
        const top = 70, bottom = height - 70
        const zero = (top + bottom) / 2, half = (bottom - top) / 2
        const xOf = u => width / 2 + (u - centre) / 86400 * width
        const yOf = k => zero - k / peak * half
        const first = c.curve[0], last = c.curve[c.curve.length - 1]

        // Slack: the band along the zero line.
        ctx.fillStyle = Theme.c("#295c6670")
        ctx.fillRect(0, yOf(c.slack_kn), width, yOf(-c.slack_kn) - yOf(c.slack_kn))

        // Flood above the line, ebb below: the same curve, clipped to each side.
        const area = () => {
            ctx.beginPath()
            ctx.moveTo(xOf(first[0]), zero)
            for (const p of c.curve) ctx.lineTo(xOf(p[0]), yOf(p[1]))
            ctx.lineTo(xOf(last[0]), zero)
            ctx.closePath()
        }
        ctx.save()
        ctx.beginPath(); ctx.rect(0, 0, width, zero); ctx.clip()
        area(); ctx.fillStyle = Qt.rgba(flood.r, flood.g, flood.b, 0.38); ctx.fill() // bare color: currentInk's, see-through
        ctx.restore()
        ctx.save()
        ctx.beginPath(); ctx.rect(0, zero, width, height - zero); ctx.clip()
        area(); ctx.fillStyle = Qt.rgba(ebb.r, ebb.g, ebb.b, 0.38); ctx.fill() // bare color: currentInk's, see-through
        ctx.restore()

        ctx.beginPath()
        ctx.moveTo(0, zero); ctx.lineTo(width, zero)
        ctx.strokeStyle = soft
        ctx.lineWidth = 1
        ctx.stroke()

        ctx.beginPath()
        c.curve.forEach((p, i) => i === 0 ? ctx.moveTo(xOf(p[0]), yOf(p[1])) : ctx.lineTo(xOf(p[0]), yOf(p[1])))
        ctx.strokeStyle = ink
        ctx.lineWidth = 2
        if (c.estimated) ctx.setLineDash([6, 5])
        ctx.stroke()
        ctx.setLineDash([])

        ctx.font = "12px sans-serif"
        ctx.textBaseline = "alphabetic"
        ctx.textAlign = "left"
        // Which way the water runs on each side of the line: an arrow at the compass heading (up
        // is north) and the heading. The words flood and ebb are not used.
        const way = (x, y, deg, label) => {
            const a = deg * Math.PI / 180, dx = Math.sin(a), dy = -Math.cos(a)
            const tipX = x + dx * 11, tipY = y + dy * 11, tailX = x - dx * 11, tailY = y - dy * 11
            ctx.beginPath()
            ctx.moveTo(tailX, tailY)
            ctx.lineTo(tipX - dx * 5, tipY - dy * 5)
            ctx.strokeStyle = ink
            ctx.lineWidth = 2.5
            ctx.stroke()
            ctx.beginPath()
            ctx.moveTo(tipX, tipY)
            ctx.lineTo(tipX - dx * 9 - dy * 5, tipY - dy * 9 + dx * 5)
            ctx.lineTo(tipX - dx * 9 + dy * 5, tipY - dy * 9 - dx * 5)
            ctx.closePath()
            ctx.fillStyle = ink
            ctx.fill()
            ctx.textAlign = "left"
            ctx.font = "bold 12px sans-serif"
            ctx.fillText(label + " " + Math.round(deg) + "\u00b0 T", x + 18, y + 4)
        }
        way(16, 26, c.flood_deg, "Toward")
        way(16, height - 24, c.ebb_deg, "Toward")
        ctx.font = "12px sans-serif"

        // The hours, by the clock, every six; midnight says the day. From the start of the day
        // the diagram starts in, so up to two days of them.
        ctx.fillStyle = soft
        ctx.textAlign = "center"
        const from = new Date((centre - 43200) * 1000)
        for (let h = 0; h <= 48; h += 6) {
            const at = new Date(from.getFullYear(), from.getMonth(), from.getDate(), h)
            const x = xOf(at.getTime() / 1000)
            if (x < 16 || x > width - 16) continue
            ctx.fillText(h % 24 === 0 ? Qt.formatDateTime(at, "ddd") : cg.app.hourMark(at), x, height - 3)
        }

        // Each strongest flow with its speed and time, kept on the graph; a circle on each
        // known time where the curve between them is a guess. Slacks: their time on the line.
        const lastX = { "up": -1000, "down": -1000, "slack": -1000 }
        for (const e of c.events) {
            const x = xOf(e.unix)
            if (x < -20 || x > width + 20) continue
            const lx = Math.max(24, Math.min(width - 24, x))
            if (c.estimated) {
                ctx.beginPath()
                ctx.arc(x, yOf(e.kn), 4.5, 0, 2 * Math.PI)
                ctx.fillStyle = Theme.c("#ffffff")
                ctx.fill()
                ctx.strokeStyle = e.kind === "slack" ? ink : flood
                ctx.lineWidth = 2
                ctx.stroke()
            }
            if (e.kind === "slack") {
                if (x - lastX.slack < 44) continue
                lastX.slack = x
                // With a halo in the card's color, so the curve crossing it doesn't spoil it.
                ctx.font = "12px sans-serif"
                ctx.lineJoin = "round"
                ctx.lineWidth = 4
                ctx.strokeStyle = Theme.c("#eef3f8")
                ctx.strokeText(cg.app.timeOfDay(e.unix), lx, zero - 5)
                ctx.fillStyle = soft
                ctx.fillText(cg.app.timeOfDay(e.unix), lx, zero - 5)
                continue
            }
            const side = e.kn > 0 ? "up" : "down"
            if (x - lastX[side] < 56) continue
            lastX[side] = x
            const y = yOf(e.kn)
            ctx.fillStyle = ink
            ctx.font = "bold 12px sans-serif"
            ctx.fillText(cg.app.speedText(Math.abs(e.kn)), lx, e.kn > 0 ? y - 19 : y + 16)
            ctx.fillStyle = soft
            ctx.font = "12px sans-serif"
            ctx.fillText(cg.app.timeOfDay(e.unix), lx, e.kn > 0 ? y - 6 : y + 30)
        }

        // The time shown: the line, the dot on the curve, and what time that is.
        const x = width / 2
        ctx.beginPath()
        ctx.moveTo(x, 16)
        ctx.lineTo(x, height - 18)
        ctx.strokeStyle = red
        ctx.lineWidth = 1.5
        ctx.stroke()
        const next = c.curve.findIndex(p => p[0] >= centre)
        if (next > 0) {
            const a = c.curve[next - 1], b = c.curve[next]
            const dot = a[1] + (b[1] - a[1]) * (centre - a[0]) / (b[0] - a[0])
            ctx.beginPath()
            ctx.arc(x, yOf(dot), 5, 0, 2 * Math.PI)
            ctx.fillStyle = red
            ctx.fill()
        }
        ctx.fillStyle = red
        ctx.font = "bold 13px sans-serif"
        ctx.textAlign = "center"
        ctx.fillText(cg.app.dayAndTime(centre), x, 12)
    }
}
