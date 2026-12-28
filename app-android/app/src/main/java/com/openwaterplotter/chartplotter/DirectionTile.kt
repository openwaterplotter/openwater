package com.openwaterplotter.chartplotter

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.TextMeasurer
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlin.math.atan2
import kotlin.math.ceil
import kotlin.math.cos
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import kotlin.math.sin
import kotlin.math.sqrt

// A direction tile (docs/10 §10.12), as the desktop's
// DirectionTile.qml and DirArt.js: any value that is a direction (heading, course over ground, the
// wind's direction, the current's set) as a turning card, a north-up rose, one big number or a
// tape, with a second direction marked on it if chosen (course over ground with the heading).
// Drawn in the mockups' own coordinates and scaled to fit. A value the boat doesn't send reads
// "--"; one that stopped updating is grayed.

/**
 * What a direction tile draws: degrees clockwise from north (NaN: not sent), magnetic or true,
 * a second direction (NaN: none) with its short name, and the colors.
 */
internal class DirData(
    val dir: Double, val mag: Boolean, val also: Double, val alsoMag: Boolean, val alsoLabel: String,
    val stale: Boolean, val ink: Color, val muted: Color, val line: Color, val accent: Color, val water: Color, val tile: Color,
) {
    val inkNow get() = if (stale) muted else ink
    val accentNow get() = if (stale) muted else accent
    val blueNow get() = if (stale) muted else water
}

/** "017°", "017°M" (magnetic), "--" when not sent: three figures, as sailors say a heading. */
internal fun dirText(deg: Double, mag: Boolean = false): String {
    if (deg.isNaN()) return "--"
    val n = (((deg % 360) + 360) % 360).roundToInt() % 360
    return n.toString().padStart(3, '0') + "°" + if (mag) "M" else ""
}

private val Points = listOf("N", "NNE", "NE", "ENE", "E", "ESE", "SE", "SSE", "S", "SSW", "SW", "WSW", "W", "WNW", "NW", "NNW")

/** The compass point nearest a direction ("NNE"); "" when not sent. */
internal fun cardinal(deg: Double): String =
    if (deg.isNaN()) "" else Points[(((deg % 360) + 360) % 360 / 22.5).roundToInt() % 16]

/** How far `to` is clockwise from `from`, -180 to 180. */
private fun turn(from: Double, to: Double): Double {
    val t = ((to - from) % 360 + 540) % 360 - 180
    return if (t == -180.0) 180.0 else t
}

private fun alsoText(d: DirData): String =
    if (d.also.isNaN() && d.alsoLabel.isEmpty()) "" else (if (d.alsoLabel.isNotEmpty()) d.alsoLabel + " " else "") + dirText(d.also, d.alsoMag)

@Composable
internal fun DirectionTile(name: String, shape: String, d: DirData, palette: String, far: Boolean, labelAlign: String, height: Float, border: Float) {
    val measurer = rememberTextMeasurer()
    val density = LocalDensity.current
    Column(Modifier.fillMaxSize().padding((8 + border).dp)) {
        Text(
            name, Modifier.fillMaxWidth(), maxLines = 1, overflow = TextOverflow.Ellipsis,
            fontSize = with(density) { (if (far) (height * 0.14f).coerceIn(16f, 40f) else (height * 0.1f).coerceIn(13f, 20f)).dp.toSp() },
            fontWeight = if (far) FontWeight.Bold else FontWeight.Normal,
            color = if (far) tcIn(0xFF1B1F24, palette) else tcIn(0xFF5B6670, palette),
            textAlign = when (labelAlign) { "left" -> TextAlign.Left; "right" -> TextAlign.Right; else -> TextAlign.Center },
        )
        val markRoom = LocalMarkRoom.current
        Canvas(Modifier.fillMaxSize().padding(top = 2.dp)) { Art(this, measurer, d, markRoom.dp.toPx()).paint(shape) }
    }
}

/**
 * The drawings, in the mockups' coordinates (the desktop's DirArt.js and its WindArt.js helpers).
 */
private class Art(val g: DrawScope, val measurer: TextMeasurer, val d: DirData, val markRoom: Float) {
    fun paint(shape: String) {
        val sizes = mapOf("card" to (260f to 260f), "rose" to (260f to 260f), "big" to (260f to 240f), "tape" to (520f to 110f), "mini" to (130f to 130f))
        // Where each look comes nearest its bottom right corner (artPlace); a rose's second
        // direction is written in it.
        val ends = mapOf(
            "card" to listOf(208f to 212f), "rose" to listOf(if (alsoText(d).isEmpty()) 175f to 256f else 230f to 255f),
            "big" to listOf(215f to 219f), "tape" to listOf(500f to 40f, 520f to 102f), "mini" to listOf(105f to 125f),
        )
        var s = if (shape in sizes) shape else "rose"
        // A card or rose in a small area (under about 2.5 cm) is the mini.
        if ((s == "card" || s == "rose") && min(g.size.width, g.size.height) / g.density < 90) s = "mini"
        val at = artPlace(sizes.getValue(s), ends.getValue(s), g.size.width, g.size.height, markRoom)
        if (at.k <= 0f) return
        g.withTransform({
            translate(at.x, at.y)
            scale(at.k, at.k, Offset.Zero)
        }) {
            when (s) {
                "card" -> card()
                "big" -> big()
                "tape" -> tape()
                "mini" -> mini()
                else -> rose()
            }
        }
    }

    fun pt(cx: Float, cy: Float, r: Float, deg: Double) =
        Offset((cx + r * sin(Math.toRadians(deg))).toFloat(), (cy - r * cos(Math.toRadians(deg))).toFloat())

    fun DrawScope.line(a: Offset, b: Offset, width: Float, color: Color) = drawLine(color, a, b, width)

    fun DrawScope.dot(at: Offset, r: Float, fill: Color, stroke: Color, strokeWidth: Float) {
        drawCircle(fill, r, at)
        drawCircle(stroke, r, at, style = Stroke(strokeWidth))
    }

    fun DrawScope.poly(points: List<Offset>, color: Color) {
        val p = Path().apply { moveTo(points[0].x, points[0].y); points.drop(1).forEach { lineTo(it.x, it.y) }; close() }
        drawPath(p, color)
    }

    /**
     * Text with its baseline at y, centered on x or starting ("left") or ending ("right") there;
     * `size` in the mockup's units (the canvas is scaled, so in pixels before the scale).
     */
    fun DrawScope.text(s: String, x: Float, y: Float, size: Float, bold: Boolean, color: Color, align: String = "center") {
        if (s.isEmpty()) return
        val layout = measurer.measure(s, TextStyle(fontSize = size.toSp(), fontWeight = if (bold) FontWeight.Bold else FontWeight.Normal, color = color))
        val left = when (align) { "left" -> x; "right" -> x - layout.size.width; else -> x - layout.size.width / 2f }
        drawText(layout, topLeft = Offset(left, y - layout.firstBaseline))
    }

    fun DrawScope.width(s: String, size: Float, bold: Boolean): Float =
        measurer.measure(s, TextStyle(fontSize = size.toSp(), fontWeight = if (bold) FontWeight.Bold else FontWeight.Normal)).size.width.toFloat()

    /** A ring of ticks: every 5 degrees, longer every 30, the card turned by `spin`. */
    fun DrawScope.ticks(cx: Float, cy: Float, r: Float, spin: Double = 0.0) {
        for (i in 0 until 72) {
            val big = i % 6 == 0
            val l = if (big) 7f else 3.5f
            line(pt(cx, cy, r + l, i * 5 + spin), pt(cx, cy, r - l, i * 5 + spin), if (big) 3f else 1.5f, d.ink)
        }
    }

    /** N, E, S and W at `r`, turned with the card by `spin`, upright to it. */
    fun DrawScope.letters(cx: Float, cy: Float, r: Float, size: Float, spin: Double) {
        val names = listOf("N", "E", "S", "W")
        for (i in 0 until 4) {
            rotate((i * 90 + spin).toFloat(), Offset(cx, cy)) {
                text(names[i], cx, cy - r, if (i == 0) size + 2 else size, true, if (i == 0) d.accentNow else d.ink)
            }
        }
    }

    /**
     * A compass card that turns so the direction is under the mark at the top, as a steering
     * compass does; the second direction is a ring on the card's edge.
     */
    fun DrawScope.card() {
        val spin = if (d.dir.isNaN()) 0.0 else -d.dir
        ticks(130f, 130f, 100f, spin)
        letters(130f, 130f, 68f, 22f, spin)
        if (!d.also.isNaN()) dot(pt(130f, 130f, 108f, d.also + spin), 6f, d.tile, d.blueNow, 3f)
        poly(listOf(Offset(130f, 28f), Offset(120f, 8f), Offset(140f, 8f)), d.accentNow)
        // The digits in the very middle of the dial; the degree sign hangs after them. A magnetic
        // value's M is small, and the number a little smaller and moved left by half the M, so
        // "017°M" neither crowds the letters nor leans right.
        val all = dirText(d.dir, d.mag)
        val digits = all.replace(Regex("°M?$"), "")
        val magnetic = all.endsWith("M")
        val size = if (magnetic) 42f else 48f
        val mSize = size * 0.5f
        val shift = if (magnetic) width("M", mSize, true) / 2 else 0f
        val cx = 130 - shift
        val half = width(digits, size, true) / 2
        val base = 130 + size * 0.35f
        text(digits, cx, base, size, true, d.inkNow)
        if (all != digits) {
            text("°", cx + half, base, size, true, d.inkNow, "left")
            if (magnetic) text("M", cx + half + width("°", size, true), base, mSize, true, d.inkNow, "left")
        }
        alsoText(d).takeIf { it.isNotEmpty() }?.let { text(it, 130f, base + 30, 16f, false, d.muted) }
    }

    /**
     * North at the top and a needle pointing the direction; the second direction a dashed line.
     */
    fun DrawScope.rose() {
        ticks(130f, 112f, 86f)
        letters(130f, 112f, 60f, 18f, 0.0)
        if (!d.also.isNaN()) {
            drawLine(d.blueNow, Offset(130f, 112f), pt(130f, 112f, 80f, d.also), 2.5f, pathEffect = PathEffect.dashPathEffect(floatArrayOf(4f, 4f)))
        }
        if (!d.dir.isNaN()) poly(needle(130f, 112f, d.dir, listOf(0f to -54f, 12f to 8f, 0f to 0f, -12f to 8f)), d.accentNow)
        if (alsoText(d).isNotEmpty()) {
            text(dirText(d.dir, d.mag), 30f, 250f, 26f, true, d.inkNow, "left")
            text(d.alsoLabel, 230f, 228f, 12f, true, d.muted, "right")
            text(dirText(d.also, d.alsoMag), 230f, 250f, 20f, true, d.blueNow, "right")
        } else {
            text(dirText(d.dir, d.mag), 130f, 250f, 28f, true, d.inkNow)
        }
    }

    /** A needle's points, given pointing up from (cx, cy), turned to `deg`. */
    fun needle(cx: Float, cy: Float, deg: Double, points: List<Pair<Float, Float>>) = points.map { (dx, dy) ->
        val r = sqrt(dx * dx + dy * dy)
        pt(cx, cy, r, Math.toDegrees(atan2(dx.toDouble(), -dy.toDouble())) + deg)
    }

    /** The direction as one big number and the compass point, to read from across the boat. */
    fun DrawScope.big() {
        text(dirText(d.dir, d.mag), 130f, 112f, 92f, true, d.inkNow)
        text(cardinal(d.dir), 130f, 172f, 44f, true, d.accentNow)
        val second = alsoText(d)
        if (second.isNotEmpty()) text(second + if (d.also.isNaN()) "" else " " + cardinal(d.also), 130f, 214f, 18f, false, d.muted)
    }

    /** A strip of the compass that slides under a fixed mark, as on an autopilot. */
    fun DrawScope.tape() {
        val at = if (d.dir.isNaN()) 0.0 else d.dir
        val px = 6.5f
        clipRect(0f, 0f, 520f, 110f) {
            var t = ceil((at - 42) / 5) * 5
            while (t <= at + 42) {
                val x = (260 + (t - at) * px).toFloat()
                val major = (t % 10 + 10) % 10 == 0.0
                line(Offset(x, 62f), Offset(x, if (major) 78f else 70f), 2f, d.ink)
                if (major && x >= 16 && x <= 504) {
                    val n = ((t % 360 + 360) % 360).roundToInt()
                    val name = if (n % 90 == 0) listOf("N", "E", "S", "W")[n / 90] else dirText(n.toDouble()).replace("°", "")
                    text(name, x, 98f, if (n % 90 == 0) 15f else 12f, n % 90 == 0, if (n == 0) d.accentNow else d.muted)
                }
                t += 5
            }
            if (!d.also.isNaN()) {
                val off = turn(at, d.also)
                dot(Offset((260 + max(-40.0, min(40.0, off)) * px).toFloat(), 62f), 5f, d.tile, d.blueNow, 3f)
            }
        }
        poly(listOf(Offset(260f, 58f), Offset(251f, 42f), Offset(269f, 42f)), d.accentNow)
        text(dirText(d.dir, d.mag), 20f, 34f, 28f, true, d.inkNow, "left")
        alsoText(d).takeIf { it.isNotEmpty() }?.let { text(it, 500f, 34f, 16f, false, d.muted, "right") }
    }

    /** A small rose: north and a needle, the direction under it. */
    fun DrawScope.mini() {
        drawCircle(d.line, 40f, Offset(65f, 56f), style = Stroke(2f))
        text("N", 65f, 30f, 12f, true, d.accentNow)
        if (!d.dir.isNaN()) poly(needle(65f, 56f, d.dir, listOf(0f to -32f, 7f to 8f, 0f to 3f, -7f to 8f)), d.accentNow)
        text(dirText(d.dir, d.mag), 65f, 120f, 24f, true, d.inkNow)
    }
}
