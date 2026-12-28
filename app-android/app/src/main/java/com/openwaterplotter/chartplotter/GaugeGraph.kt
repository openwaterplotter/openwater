package com.openwaterplotter.chartplotter

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.TextMeasurer
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import org.json.JSONArray
import org.json.JSONObject
import kotlin.math.abs
import kotlin.math.ceil
import kotlin.math.cos
import kotlin.math.floor
import kotlin.math.ln
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.roundToInt
import kotlin.math.sin
import uniffi.chartcore_uniffi.Core

// A number as a needle on a scale, or as a line over time: the desktop's
// GaugeTile.qml and GraphTile.qml, and the samples the graphs draw (DashboardPage.qml's history).

/** A colored band on a needle's scale: "green", "yellow" or "red", from `lo` to `hi`. */
internal data class Band(val c: String, val lo: Double, val hi: Double)

/** A needle's scale: its ends and bands, in SI units or in the user's (as the caller says). */
internal data class GaugeScale(val lo: Double, val hi: Double, val bands: List<Band>)

internal fun bandsOf(a: JSONArray?): List<Band> =
    a.objects().map { Band(it.optString("c").ifEmpty { "green" }, it.optDouble("lo", 0.0), it.optDouble("hi", 0.0)) }

internal fun bandsJson(bands: List<Band>): JSONArray =
    JSONArray().apply { bands.forEach { put(JSONObject().put("c", it.c).put("lo", it.lo).put("hi", it.hi)) } }

/**
 * A needle's scale before it's set up (SI): what suits the kind, with the usual bands for a
 * battery's voltage and an engine's red line; widened for a value already beyond it (the core's).
 */
internal fun gaugeStart(path: String, kind: String, now: Double): GaugeScale {
    val g = dashRule("gauge_start", JSONObject().put("path", path).put("kind", kind).put("now", if (now.isFinite()) now else JSONObject.NULL)) as? JSONObject
        ?: return GaugeScale(0.0, 100.0, emptyList())
    return GaugeScale(g.optDouble("lo", 0.0), g.optDouble("hi", 100.0), bandsOf(g.optJSONArray("bands")))
}

/**
 * The values graphed: the core samples them each second while it runs, the screen off too, and
 * keeps them in memory (chartcore graphs.rs, as for the desktop): for each path, a ring per
 * spacing (1, 10, 30 or 60 s) of 720 points, each the average over its spacing (NaN when nothing
 * came). 720 is 12 minutes at a second up to 12 hours at a minute. One for the app screen, its
 * CoreFeed's.
 */
internal class GraphHistory(private val core: Core) {
    companion object {
        val EVERY = listOf(1, 10, 30, 60)
        const val POINTS = 720
    }

    /**
     * Goes up with the core's samples (its state's graph_tick), so the graphs draw again
     * (Compose state).
     */
    var tick by mutableLongStateOf(0L)
        private set

    /** The core's state was read: `graphTick` from it. */
    fun seen(graphTick: Long) {
        if (graphTick != tick) tick = graphTick
    }

    /**
     * How far back the timeline may go, seconds: as far as the dashboard shown's graphs' lines
     * go back (none without a graph; the Dashboard page sets it, 0 elsewhere).
     */
    var back by mutableStateOf(0.0)

    /**
     * The samples of a value at a spacing, oldest first (SI; NaN: a gap). It reads `tick`, so a
     * composable that draws them is drawn again when the core has new samples (tick counts up
     * from 0: never below).
     */
    fun ring(path: String, every: Int): List<Double> {
        if (tick < 0) return emptyList()
        return runCatching { core.graphPoints(path, every.toUInt()) }.getOrDefault(emptyList())
    }
}

private fun alignOf(a: String) = when (a) { "left" -> TextAlign.Left; "right" -> TextAlign.Right; else -> TextAlign.Center }

private fun DrawScope.textAt(measurer: TextMeasurer, s: String, px: Float, bold: Boolean, color: Color) =
    measurer.measure(s, TextStyle(fontSize = px.toSp(), fontWeight = if (bold) FontWeight.Bold else FontWeight.Normal, color = color))

/**
 * A number as a needle on a scale (the desktop's GaugeTile.qml): a half circle ("half") or most
 * of a circle ("dial", 270°, open at the bottom where the number sits). The scale, bands, value
 * and lowest and highest in the user's units; the needle stops at the ends for a value beyond them.
 */
@Composable
internal fun GaugeTile(
    name: String, dial: Boolean, scale: GaugeScale, value: Double, shown: Shown, low: Double, high: Double,
    rangeTexts: List<String>, stale: Boolean, palette: String, labelAlign: String, labelSize: Float, border: Float, h: Float,
) {
    val measurer = rememberTextMeasurer()
    val density = LocalDensity.current
    val gray = tcIn(0xFF9AA3AB, palette)
    val ink = if (stale) gray else tcIn(0xFF1B1F24, palette)
    val muted = tcIn(0xFF5B6670, palette)
    val track = tcIn(0xFFD5DBE0, palette)
    val orange = tcIn(0xFFEA580C, palette, keep = true)
    val hub = tcIn(0xFF1E2A33, palette)
    val bandColors = mapOf(
        "green" to tcIn(0xFF16A34A, palette, keep = true), "yellow" to tcIn(0xFFEAB308, palette, keep = true),
        "red" to tcIn(0xFFDC2626, palette, keep = true),
    )
    val lo = scale.lo
    val hi = scale.hi
    val span = max(1e-9, hi - lo)
    // The scale's sweep, in degrees clockwise from east. A dial leaves a quarter open at the bottom
    // for the number.
    val startDeg = if (dial) 135f else 180f
    val sweepDeg = if (dial) 270f else 180f
    fun degOf(v: Double) = startDeg + sweepDeg * ((v - lo) / span).coerceIn(0.0, 1.0).toFloat()
    val needleDeg by animateFloatAsState(degOf(if (value.isNaN()) lo else value), tween(250), label = "needle")
    // About five labeled steps across the scale: 1, 2 or 5 times a power of ten.
    val step = run {
        val raw = span / 5
        val p = 10.0.pow(floor(ln(raw) / ln(10.0)))
        val m = raw / p
        (if (m < 1.5) 1.0 else if (m < 3.5) 2.0 else if (m < 7.5) 5.0 else 10.0) * p
    }
    val majors = buildList {
        var v = ceil(lo / step - 1e-9) * step
        while (v <= hi + step * 1e-6 && size < 12) { add((v / step).roundToInt() * step); v += step }
    }
    val minors = buildList {
        val s = step / 2
        var v = ceil(lo / s - 1e-9) * s
        while (v <= hi + s * 1e-6 && size < 24) { if (abs(v / step - (v / step).roundToInt()) > 0.01) add(v); v += s }
    }
    fun label(v: Double): String {
        if (abs(v) >= 10000) return (v / 1000).roundToInt().toString() + "k"
        val r = (v * 1000).roundToInt() / 1000.0
        return if (r == floor(r)) r.toLong().toString() else r.toString()
    }
    val bottomLine = if (stale) "Not updating" else rangeTexts.firstOrNull() ?: ""
    val markRoom = LocalMarkRoom.current
    Column(Modifier.fillMaxSize().padding((8 + border).dp)) {
        Text(
            name, Modifier.fillMaxWidth(), maxLines = 1, overflow = TextOverflow.Ellipsis,
            fontSize = with(density) { labelSize.dp.toSp() }, fontWeight = FontWeight.Bold,
            color = tcIn(0xFF1B1F24, palette), textAlign = alignOf(labelAlign),
        )
        Canvas(Modifier.fillMaxWidth().weight(1f).padding(top = 2.dp)) {
            val w = size.width
            val hh = size.height
            val numberH = if (dial) 0f else max(18.dp.toPx(), hh * 0.24f)
            val r = max(12.dp.toPx(), if (dial) min(w / 2, hh / 1.9f) - 2 else min(w / 2, hh - numberH) - 2)
            val cx = w / 2
            val cy = if (dial) (hh - 1.9f * r) / 2 + r else (hh - r - numberH) / 2 + r
            val stroke = max(4.dp.toPx(), r * 0.1f)
            val fontPx = (r * 0.14f).coerceIn(9.dp.toPx(), 18.dp.toPx())
            val ar = r - stroke / 2
            fun arc(from: Float, sweep: Float, color: Color) =
                drawArc(color, from, sweep, false, Offset(cx - ar, cy - ar), Size(2 * ar, 2 * ar), style = Stroke(stroke))
            fun at(deg: Float, rad: Float) =
                Offset(cx + rad * cos(Math.toRadians(deg.toDouble())).toFloat(), cy + rad * sin(Math.toRadians(deg.toDouble())).toFloat())
            arc(startDeg, sweepDeg, track)
            for (b in scale.bands) {
                val a = degOf(min(b.lo, b.hi))
                val z = degOf(max(b.lo, b.hi))
                if (z > a) arc(a, z - a, bandColors[b.c] ?: muted)
            }
            // Ticks: long at each labeled step, short between, inside the track.
            for ((i, v) in (majors + minors).withIndex()) {
                val major = i < majors.size
                val outer = r - stroke - 2.dp.toPx()
                val len = if (major) stroke * 1.4f else stroke * 0.8f
                drawLine(muted, at(degOf(v), outer - len), at(degOf(v), outer), (if (major) 2f else 1.5f).dp.toPx())
            }
            for (v in majors) {
                val lay = textAt(measurer, label(v), fontPx, false, muted)
                val p = at(degOf(v), r - stroke * 2.6f - 4.dp.toPx() - fontPx * 0.6f)
                drawText(lay, topLeft = Offset(p.x - lay.size.width / 2f, p.y - lay.size.height / 2f))
            }
            // The lowest and highest: small triangles outside the track, pointing in.
            for (m in listOf(low, high)) {
                if (m.isNaN()) continue
                val d = degOf(m)
                val tip = at(d, r - 1)
                val back = at(d, r - 1 + stroke * 1.1f)
                val px = -sin(Math.toRadians(d.toDouble())).toFloat() * stroke * 0.7f
                val py = cos(Math.toRadians(d.toDouble())).toFloat() * stroke * 0.7f
                drawPath(Path().apply {
                    moveTo(tip.x, tip.y); lineTo(back.x + px, back.y + py); lineTo(back.x - px, back.y - py); close()
                }, orange)
            }
            // The needle, from just behind the centre to the track, and its hub.
            if (!value.isNaN()) {
                drawLine(
                    if (stale) gray else orange, at(needleDeg, -r * 0.12f), at(needleDeg, r - stroke * 0.5f),
                    max(3.dp.toPx(), r * 0.04f), cap = StrokeCap.Round,
                )
                drawCircle(hub, max(4.dp.toPx(), r * 0.06f), Offset(cx, cy))
            }
            // The number: below the centre of a half circle, in the open bottom of a dial; made
            // smaller to fit across.
            val size0 = max(12.dp.toPx(), if (dial) r * 0.3f else numberH * 0.72f)
            val roomW = if (dial) r * 1.3f else r * 1.7f
            val gap = 4.dp.toPx()
            fun widthAt(px: Float): Float {
                val n = textAt(measurer, shown.text, px, true, ink).size.width
                val u = if (shown.unit.isEmpty()) 0 else textAt(measurer, shown.unit, max(10.dp.toPx(), px * 0.4f), false, muted).size.width
                return n + if (u > 0) gap + u else 0f
            }
            val px = size0 * min(1f, roomW / max(1f, widthAt(size0)))
            val n = textAt(measurer, shown.text, px, true, ink)
            val u = if (shown.unit.isEmpty()) null else textAt(measurer, shown.unit, max(10.dp.toPx(), px * 0.4f), false, muted)
            val total = n.size.width + (u?.let { gap + it.size.width } ?: 0f)
            val top = if (dial) cy + r * 0.74f - n.size.height / 2f else cy + stroke * 0.2f
            val left = cx - total / 2
            drawText(n, topLeft = Offset(left, top))
            u?.let { drawText(it, topLeft = Offset(left + n.size.width + gap, top + n.firstBaseline - it.firstBaseline)) }
        }
        if (bottomLine.isNotEmpty()) {
            Text(
                bottomLine, Modifier.fillMaxWidth().padding(horizontal = markRoom.dp), maxLines = 1, overflow = TextOverflow.Ellipsis, textAlign = TextAlign.Center,
                fontSize = with(density) { (h * 0.07f).coerceIn(11f, 16f).dp.toSp() },
                color = if (stale) tcIn(0xFF9A3412, palette) else muted,
            )
        }
    }
}

/**
 * A number as a line over time (the desktop's GraphTile.qml): the name, the value now above the
 * line (or large in front of it, or none), and the line of the last samples, now at the right
 * edge; how long ago its left end is under it. A gap where the value didn't come.
 */
@Composable
internal fun GraphTile(
    name: String, path: String, kind: String, every: Int, shownPoints: Int, numberAt: String, shiftS: Double,
    units: DashUnits, nowShown: Shown, stale: Boolean, palette: String, far: Boolean, labelAlign: String, valueAlign: String,
    labelSize: Float, border: Float, h: Float, graphs: GraphHistory,
) {
    val measurer = rememberTextMeasurer()
    val density = LocalDensity.current
    val points = graphs.ring(path, every)
    val markRoom = LocalMarkRoom.current
    val gray = tcIn(0xFF9AA3AB, palette)
    val muted = tcIn(0xFF5B6670, palette)
    val ink = if (stale) gray else tcIn(0xFF1B1F24, palette)
    val lineInk = if (stale) gray else tcIn(0xFF0B6FA4, palette, keep = true)
    val faint = tcIn(0xFFE3E8EC, palette)
    // Back in time: the value then, from the line; ahead: none.
    val endIndex = points.size - 1 + (shiftS / every).roundToInt()
    val shown = if (shiftS < 0) {
        points.getOrNull(endIndex)?.takeIf { it.isFinite() }?.let { units.shownAs(kind, path, it) } ?: Shown("--", "")
    } else nowShown
    fun whenText(ago: Double): String {
        if (abs(ago) < every) return "now"
        val s = abs(ago)
        val d = when {
            s < 120 -> "${s.roundToInt()} seconds"
            s < 7200 -> "${(s / 60).roundToInt()} minutes"
            else -> (s / 3600).let { if (it % 1 == 0.0) it.toInt().toString() else "%.1f".format(java.util.Locale.US, it) } + " hours"
        }
        return if (ago > 0) "$d ago" else "in $d"
    }
    val nameSize = labelSize
    val smallSize = (nameSize * 0.6f).coerceIn(11f, 16f)
    Column(Modifier.fillMaxSize().padding((8 + border).dp)) {
        Text(
            name, Modifier.fillMaxWidth(), maxLines = 1, overflow = TextOverflow.Ellipsis,
            fontSize = with(density) { nameSize.dp.toSp() }, fontWeight = FontWeight.Bold,
            color = tcIn(0xFF1B1F24, palette), textAlign = alignOf(labelAlign),
        )
        Canvas(Modifier.fillMaxWidth().weight(1f)) {
            val w = size.width
            val hh = size.height
            val small = smallSize.dp.toPx()
            val sideColor = when (shown.side) {
                "port" -> tcIn(0xFFC81E1E, palette, keep = true)
                "starboard" -> tcIn(0xFF15803D, palette, keep = true)
                else -> muted
            }
            fun numberRow(px: Float): Pair<androidx.compose.ui.text.TextLayoutResult, androidx.compose.ui.text.TextLayoutResult?> {
                val n = textAt(measurer, shown.text, px, true, ink)
                val u = if (shown.unit.isEmpty()) null
                else textAt(measurer, shown.unit, max(11.dp.toPx(), px * (if (shown.side.isNotEmpty()) 0.45f else 0.38f)), shown.side.isNotEmpty(), sideColor)
                return n to u
            }
            val gap = 6.dp.toPx()
            // The value now: a third of the room under the name, at most.
            var top = 0f
            if (numberAt == "above") {
                val px = (hh * 0.3f / 1.2f).coerceIn(14.dp.toPx(), (if (far) 120 else 90).dp.toPx())
                val (n, u) = numberRow(px)
                val total = n.size.width + (u?.let { gap + it.size.width } ?: 0f)
                val left = when (valueAlign) { "left" -> 0f; "right" -> w - total; else -> (w - total) / 2 }
                drawText(n, topLeft = Offset(left, 0f))
                u?.let { drawText(it, topLeft = Offset(left + n.size.width + gap, n.firstBaseline - it.firstBaseline)) }
                top = n.size.height.toFloat()
            }
            val plotTop = top + 4.dp.toPx()
            val labelH = textAt(measurer, "0", small, false, muted).size.height.toFloat()
            val plotH = max(20.dp.toPx(), hh - plotTop - labelH - 2.dp.toPx())
            // How many are drawn across: a number, or about one for every 4 dp.
            val capacity = if (shownPoints > 0) shownPoints else (w / density.density / 4).roundToInt().coerceIn(30, 720)
            val startIndex = max(0, endIndex - capacity + 1)
            val (f, o) = units.conv(kind)
            val drawn = if (startIndex >= points.size) emptyList()
            else points.subList(startIndex, max(startIndex, min(points.size, endIndex + 1))).map { if (it.isFinite()) it * f + o else Double.NaN }
            // The line's scale: the lowest to the highest shown, a little apart.
            val finite = drawn.filter { it.isFinite() }
            val lineRange = if (finite.isEmpty()) null else {
                val mn = finite.min()
                val mx = finite.max()
                val pad = if (mx > mn) (mx - mn) * 0.1 else max(abs(mx) * 0.05, 0.5)
                doubleArrayOf(mn - pad, mx + pad, mn, mx)
            }
            fun yOf(v: Double) = plotTop + (plotH * (1 - (v - lineRange!![0]) / (lineRange[1] - lineRange[0]))).toFloat()
            val runs = mutableListOf<List<Offset>>()
            if (lineRange != null && drawn.isNotEmpty()) {
                val stepX = w / max(1, capacity - 1)
                val x0 = w - (endIndex - startIndex) * stepX
                var run = mutableListOf<Offset>()
                for ((i, v) in drawn.withIndex()) {
                    if (!v.isFinite()) { if (run.size > 1) runs.add(run); run = mutableListOf(); continue }
                    run.add(Offset(x0 + i * stepX, yOf(v)))
                }
                if (run.size > 1) runs.add(run)
            }
            val over = numberAt == "over"
            // Under the number: the line filled down to the bottom, faint, so the number stays clear.
            if (over) for (run in runs) {
                drawPath(Path().apply {
                    moveTo(run[0].x, run[0].y); run.drop(1).forEach { lineTo(it.x, it.y) }
                    lineTo(run.last().x, plotTop + plotH); lineTo(run[0].x, plotTop + plotH); close()
                }, lineInk.copy(alpha = 0.16f))
            }
            // The highest and lowest shown: a faint line each, with its value.
            if (lineRange != null) {
                val spanV = lineRange[3] - lineRange[2]
                val dec = if (spanV >= 10) 0 else if (spanV >= 1) 1 else if (spanV >= 0.1) 2 else 3
                for (v in listOf(lineRange[3], lineRange[2])) {
                    val y = yOf(v)
                    drawLine(faint, Offset(0f, y), Offset(w, y), 1.dp.toPx())
                    val lay = textAt(measurer, "%.${if (abs(v) >= 1000) 0 else dec}f".format(java.util.Locale.US, v), small, false, muted)
                    drawText(lay, topLeft = Offset(0f, y - lay.size.height - 1))
                }
            }
            for (run in runs) {
                drawPath(
                    Path().apply { moveTo(run[0].x, run[0].y); run.drop(1).forEach { lineTo(it.x, it.y) } },
                    if (over) lineInk.copy(alpha = 0.45f) else lineInk,
                    style = Stroke((plotH / density.density / 60).coerceIn(2f, 4f).dp.toPx(), cap = StrokeCap.Round, join = StrokeJoin.Round),
                )
            }
            // The number in front of the filled line, as large as fits.
            if (over) {
                val px = max(14.dp.toPx(), minOf(plotH * 0.62f, (if (far) 260 else 180).dp.toPx(),
                    (w - 12.dp.toPx()) / max(1f, shown.text.length * 0.62f + shown.unit.length * 0.25f)))
                val (n, u) = numberRow(px)
                val total = n.size.width + (u?.let { gap + it.size.width } ?: 0f)
                val left = (w - total) / 2
                val t = plotTop + (plotH - n.size.height) / 2
                drawText(n, topLeft = Offset(left, t))
                u?.let { drawText(it, topLeft = Offset(left + n.size.width + gap, t + n.firstBaseline - it.firstBaseline)) }
            }
            // (Moved ahead past the line: nothing to wait for.)
            if (lineRange == null && !over && shiftS <= 0) {
                val lay = textAt(measurer, "Waiting for values", small, false, muted)
                drawText(lay, topLeft = Offset((w - lay.size.width) / 2, plotTop + (plotH - lay.size.height) / 2))
            }
            // Under the line: how long ago its left end is, and its right end (now).
            val ago = textAt(measurer, whenText((capacity - 1) * every - shiftS), small, false, muted)
            drawText(ago, topLeft = Offset(0f, hh - ago.size.height))
            val end = if (stale) textAt(measurer, "Not updating", small, false, tcIn(0xFF9A3412, palette))
            else textAt(measurer, whenText(-shiftS), small, false, muted)
            drawText(end, topLeft = Offset(w - markRoom.dp.toPx() - end.size.width, hh - end.size.height))
        }
    }
}
