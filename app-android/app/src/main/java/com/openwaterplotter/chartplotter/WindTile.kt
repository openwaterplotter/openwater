package com.openwaterplotter.chartplotter

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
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
import org.json.JSONObject
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import kotlin.math.sin

// A wind tile (docs/10 §10.12), as the desktop's WindTile.qml
// and WindArt.js: the wind's angle off the bow and its speed, as a dial, a boat view, a half dial,
// a strip or one big number, apparent, true or both at once; and the compass look (CompassTile.qml):
// both winds on a card turned by the heading, with the course and the route
// point headed for. Angles are degrees off the bow, port negative (Signal K's); NaN: not sent.

/**
 * What a wind tile draws. `a` and `speed` are the wind shown (with `both`, the apparent wind,
 * orange "A"; `t` and `tspeed` the true wind, blue "T"); `oa` and `other` the other wind's marker
 * and line of text when only one is shown.
 */
internal class WindData(
    val a: Double, val speed: String, val both: Boolean, val t: Double, val tspeed: String,
    val oa: Double, val other: String, val stale: Boolean,
    val ink: Color, val muted: Color, val line: Color, val track: Color, val accent: Color,
    val port: Color, val stbd: Color, val water: Color, val tile: Color,
) {
    val inkNow get() = if (stale) muted else ink
    val needle get() = if (stale) muted else accent
    val aColor get() = if (stale) muted else accent
    val tColor get() = if (stale) muted else water
}

private fun sideText(a: Double) =
    if (a.isNaN()) "--" else abs(a).roundToInt().toString() + "°" + if (a < -0.5) " port" else if (a > 0.5) " starboard" else ""

private fun sideShort(a: Double) =
    if (a.isNaN()) "--" else abs(a).roundToInt().toString() + "°" + if (a < -0.5) " P" else if (a > 0.5) " S" else ""

private fun sideWord(a: Double) = if (a.isNaN()) "" else if (a < -0.5) "PORT" else if (a > 0.5) "STARBOARD" else ""

private fun degrees(a: Double) = if (a.isNaN()) "--" else abs(a).roundToInt().toString() + "°"

/** The wind tile as the dashboard draws it: the boat's wind values, the tile's look and source. */
@Composable
internal fun WindTileFor(
    t: JSONObject, values: Map<String, JSONObject>, units: DashUnits, feed: DashFeed, palette: String, far: Boolean,
    shortLabels: Boolean, labelAlign: String, border: Float, h: Float,
) {
    fun deg(x: JSONObject?) = (x?.opt("value") as? Number)?.toDouble()?.let { Math.toDegrees(it) } ?: Double.NaN
    fun speed(x: JSONObject?): String { val s = units.shown(x); return if (s.text == "--") "--" else s.text + " " + s.unit }
    fun stale(vararg xs: JSONObject?) = xs.any { it?.optBoolean("stale") == true }
    // The winds alone are averaged: a compass card turns with the boat.
    fun wind(path: String) = averaged(values["environment.wind.$path"], t.averageSeconds())
    val apparentAngle = wind("angleApparent")
    val real = trueWind(values)
    val trueAngle = averaged(real.angle, t.averageSeconds())
    val apparentSpeed = wind("speedApparent")
    val trueSpeed = averaged(real.speed, t.averageSeconds())
    val shape = t.optString("shape").ifEmpty { "dial" }
    if (shape == "compass") {
        val heading = values["navigation.headingTrue"]
        val course = values["navigation.courseOverGroundTrue"]
        // Following a route: the point headed for (none at another time on the timeline).
        val toNext = if (feed.route.following && feed.timeOffset == 0.0) feed.route.json.optJSONObject("to_next") else null
        val headingDeg = deg(heading).takeIf { !it.isNaN() } ?: deg(course)
        CompassTile(
            name = t.optString("label").ifEmpty { "Wind" },
            heading = headingDeg, headingIsCourse = deg(heading).isNaN() && !deg(course).isNaN(), course = deg(course),
            apparent = deg(apparentAngle), apparentSpeed = speed(apparentSpeed), trueWind = deg(trueAngle), trueSpeed = speed(trueSpeed),
            routeBearing = toNext?.optDouble("bearing_deg", Double.NaN) ?: Double.NaN,
            routeNumber = if (toNext != null && feed.route.next != null) feed.route.next + 1 else 0,
            overGround = real.ground, stale = stale(heading, apparentAngle, apparentSpeed, trueAngle, trueSpeed), palette = palette, far = far, labelAlign = labelAlign, border = border, h = h,
        )
        return
    }
    val source = t.optString("source").ifEmpty { "apparent" }
    val useTrue = source == "true"
    val useBoth = source == "both"
    val mainAngle = if (useTrue) trueAngle else apparentAngle
    val mainSpeed = if (useTrue) trueSpeed else apparentSpeed
    val otherAngleValue = if (useTrue) apparentAngle else trueAngle
    val otherSpeed = if (useTrue) apparentSpeed else trueSpeed
    val otherAngle = if (useBoth) Double.NaN else deg(otherAngleValue)
    val otherText = if (useBoth || (otherSpeed == null && otherAngle.isNaN())) "" else
        (if (useTrue) "apparent " else "true ") + speed(otherSpeed) + if (otherAngle.isNaN()) "" else " · " + degrees(otherAngle)
    val name = t.optString("label").ifEmpty {
        when {
            useBoth -> "Wind"
            shortLabels -> if (useTrue) "TWA" else "AWA"
            else -> if (useTrue) "True wind" else "Apparent wind"
        }
    }
    val d = WindData(
        deg(mainAngle), speed(mainSpeed), useBoth, deg(trueAngle), speed(trueSpeed), otherAngle, otherText,
        stale(mainAngle, mainSpeed) || (useBoth && stale(trueAngle, trueSpeed)),
        tcIn(0xFF1B1F24, palette), tcIn(0xFF5B6670, palette), tcIn(0xFFD5DBE0, palette), tcIn(0xFFD5DBE0, palette),
        tcIn(0xFFEA580C, palette, keep = true), tcIn(0xFFD92D20, palette), tcIn(0xFF16A34A, palette),
        tcIn(0xFF0B6FA4, palette), tcIn(0xFFFFFFFF, palette),
    )
    // Which true wind it is, where that's over the ground.
    val note = if (!real.ground) "" else if (useBoth) "true wind over ground" else if (useTrue) "over ground" else ""
    WindTile(name, shape, d, palette, far, labelAlign, h, border, note)
}

@Composable
internal fun WindTile(name: String, shape: String, d: WindData, palette: String, far: Boolean, labelAlign: String, height: Float, border: Float, note: String = "") {
    val measurer = rememberTextMeasurer()
    val density = LocalDensity.current
    val align = when (labelAlign) { "left" -> TextAlign.Left; "right" -> TextAlign.Right; else -> TextAlign.Center }
    val nameSize = if (far) (height * 0.14f).coerceIn(16f, 40f) else (height * 0.1f).coerceIn(13f, 20f)
    Column(Modifier.fillMaxSize().padding((8 + border).dp)) {
        Text(
            name, Modifier.fillMaxWidth(), maxLines = 1, overflow = TextOverflow.Ellipsis,
            fontSize = with(density) { nameSize.dp.toSp() },
            fontWeight = if (far) FontWeight.Bold else FontWeight.Normal,
            color = if (far) tcIn(0xFF1B1F24, palette) else tcIn(0xFF5B6670, palette),
            textAlign = align,
        )
        if (note.isNotEmpty()) Text(
            note, Modifier.fillMaxWidth(), maxLines = 1, overflow = TextOverflow.Ellipsis, textAlign = align,
            fontSize = with(density) { (nameSize * 0.75f).coerceAtLeast(12f).dp.toSp() }, color = tcIn(0xFF5B6670, palette),
        )
        val markRoom = LocalMarkRoom.current
        Canvas(Modifier.fillMaxSize().padding(top = 2.dp)) { WindArt(this, measurer, d, markRoom.dp.toPx()).paint(shape) }
    }
}

/** The drawings, in the mockups' coordinates (the desktop's WindArt.js), scaled to fit. */
private class WindArt(val g: DrawScope, val measurer: TextMeasurer, val d: WindData, val markRoom: Float) {
    fun paint(shape: String) {
        val sizes = mapOf(
            "dial" to (260f to 260f), "boat" to (260f to 270f), "half" to (400f to 210f), "strip" to (520f to 130f),
            "big" to (260f to 260f), "mini" to (130f to 130f),
        )
        // Where each look comes nearest its bottom right corner: the right and bottom ends of its
        // texts and rings (artPlace).
        val ends = mapOf(
            "dial" to listOf(208f to 208f), "boat" to listOf(244f to 256f, 190f to 267f),
            "half" to listOf(380f to 66f, 342f to 207f), "strip" to listOf(490f to 56f, 470f to 130f),
            "big" to listOf(212f to 212f), "mini" to listOf(122f to 120f),
        )
        var s = if (shape in sizes) shape else "dial"
        // A dial in a small area is the mini.
        if (s == "dial" && min(g.size.width, g.size.height) / g.density < 120) s = "mini"
        val at = artPlace(sizes.getValue(s), ends.getValue(s), g.size.width, g.size.height, markRoom)
        if (at.k <= 0f) return
        g.withTransform({
            translate(at.x, at.y)
            scale(at.k, at.k, Offset.Zero)
        }) {
            when (s) {
                "boat" -> boat()
                "half" -> half()
                "strip" -> strip()
                "big" -> big()
                "mini" -> mini()
                else -> dial()
            }
        }
    }

    fun pt(cx: Float, cy: Float, r: Float, deg: Double) =
        Offset((cx + r * sin(Math.toRadians(deg))).toFloat(), (cy - r * cos(Math.toRadians(deg))).toFloat())

    /** An arc of a circle, `from` and `to` in degrees clockwise from straight up. */
    fun DrawScope.arc(cx: Float, cy: Float, r: Float, from: Float, to: Float, width: Float, color: Color, round: Boolean = false) =
        drawArc(
            color, from - 90, to - from, false, Offset(cx - r, cy - r), Size(2 * r, 2 * r),
            style = Stroke(width, cap = if (round) StrokeCap.Round else StrokeCap.Butt),
        )

    fun DrawScope.line(a: Offset, b: Offset, width: Float, color: Color, round: Boolean = false) =
        drawLine(color, a, b, width, cap = if (round) StrokeCap.Round else StrokeCap.Butt)

    fun DrawScope.dot(at: Offset, r: Float, fill: Color, stroke: Color? = null, strokeWidth: Float = 0f) {
        drawCircle(fill, r, at)
        if (stroke != null) drawCircle(stroke, r, at, style = Stroke(strokeWidth))
    }

    fun DrawScope.poly(points: List<Offset>, color: Color) {
        val p = Path().apply { moveTo(points[0].x, points[0].y); points.drop(1).forEach { lineTo(it.x, it.y) }; close() }
        drawPath(p, color)
    }

    fun style(size: Float, bold: Boolean, color: Color = Color.Unspecified) =
        TextStyle(fontSize = with(g) { size.toSp() }, fontWeight = if (bold) FontWeight.Bold else FontWeight.Normal, color = color)

    /**
     * Text with its baseline at y, centered on x or starting ("left") or ending ("right") there.
     */
    fun DrawScope.text(s: String, x: Float, y: Float, size: Float, bold: Boolean, color: Color, align: String = "center") {
        if (s.isEmpty()) return
        val layout = measurer.measure(s, style(size, bold, color))
        val left = when (align) { "left" -> x; "right" -> x - layout.size.width; else -> x - layout.size.width / 2f }
        drawText(layout, topLeft = Offset(left, y - layout.firstBaseline))
    }

    fun width(s: String, size: Float, bold: Boolean) = measurer.measure(s, style(size, bold)).size.width.toFloat()

    /** A round marker with a letter in it ("A", "T"): which wind a needle or an arrow is. */
    fun DrawScope.chip(at: Offset, r: Float, letter: String, color: Color) {
        dot(at, r, color)
        text(letter, at.x, at.y + r * 0.38f, r * 1.15f, true, d.tile)
    }

    /** A needle from the center of a dial out to `len`, `width` wide at its base; its tip. */
    fun DrawScope.needle(cx: Float, cy: Float, deg: Double, len: Float, width: Float, color: Color): Offset {
        val tip = pt(cx, cy, len, deg)
        val px = cos(Math.toRadians(deg)).toFloat()
        val py = sin(Math.toRadians(deg)).toFloat()
        poly(listOf(tip, Offset(cx + width * px, cy + width * py), Offset(cx - width * px, cy - width * py)), color)
        return tip
    }

    /** A line of text with the wind's letter first, in its color. */
    fun DrawScope.windLine(letter: String, s: String, x: Float, y: Float, size: Float, color: Color, align: String = "left") {
        when (align) {
            "center" -> {
                val total = size * 1.05f + width(s, size, true)
                text(letter, x - total / 2, y, size, true, color, "left")
                text(s, x - total / 2 + size * 1.05f, y, size, true, d.inkNow, "left")
            }
            "right" -> {
                text(s, x, y, size, true, d.inkNow, "right")
                text(letter, x - width(s, size, true) - size * 0.35f, y, size, true, color, "right")
            }
            else -> {
                text(letter, x, y, size, true, color, "left")
                text(s, x + size * 1.05f, y, size, true, d.inkNow, "left")
            }
        }
    }

    /**
     * A dial with the bow at the top: port red and starboard green sectors, a needle for the
     * wind, a ring marker for the other wind, the angle and speed in it.
     */
    fun DrawScope.dial() {
        arc(130f, 130f, 108f, 0f, 360f, 2f, d.line)
        arc(130f, 130f, 96f, 25f, 110f, 12f, d.stbd)
        arc(130f, 130f, 96f, -110f, -25f, 12f, d.port)
        // Ticks every 30 degrees, but not near the bottom, where the numbers are.
        for (i in 0 until 12) {
            if (i in 4..8) continue
            line(pt(130f, 130f, 84f, i * 30.0), pt(130f, 130f, 74f, i * 30.0), 2f, d.ink, round = true)
        }
        if (d.both) {
            // True first (shorter), apparent over it; each tipped with its letter.
            if (!d.t.isNaN()) chip(needle(130f, 130f, d.t, 70f, 5f, d.tColor), 9f, "T", d.tColor)
            if (!d.a.isNaN()) chip(needle(130f, 130f, d.a, 82f, 6f, d.aColor), 9f, "A", d.aColor)
            dot(Offset(130f, 130f), 7f, d.ink)
            windLine("A", sideShort(d.a) + " · " + d.speed, 130f, 170f, 16f, d.aColor, "center")
            windLine("T", sideShort(d.t) + " · " + d.tspeed, 130f, 196f, 16f, d.tColor, "center")
            return
        }
        if (!d.a.isNaN()) needle(130f, 130f, d.a, 84f, 6f, d.needle)
        dot(Offset(130f, 130f), 7f, d.ink)
        if (!d.oa.isNaN()) dot(pt(130f, 130f, 108f, d.oa), 7f, d.tile, d.water, 3f)
        text(sideText(d.a), 130f, 168f, 22f, true, d.inkNow)
        text(d.speed, 130f, 200f, 30f, true, d.inkNow)
        if (d.other.isNotEmpty()) text(d.other, 130f, 224f, 12f, false, d.muted)
    }

    /** One arrow coming at the boat from where the wind blows. */
    fun DrawScope.arrow(deg: Double, color: Color, letter: String) {
        val tail = pt(130f, 100f, 96f, deg)
        val base = pt(130f, 100f, 64f, deg)
        val tip = pt(130f, 100f, 50f, deg)
        line(tail, base, 6f, color, round = true)
        val px = cos(Math.toRadians(deg)).toFloat()
        val py = sin(Math.toRadians(deg)).toFloat()
        poly(listOf(tip, Offset(base.x + 7 * px, base.y + 7 * py), Offset(base.x - 7 * px, base.y - 7 * py)), color)
        if (letter.isNotEmpty()) chip(tail, 9f, letter, color)
    }

    /** The boat from above and the wind as an arrow coming at it from where it blows from. */
    fun DrawScope.boat() {
        val hull = Path().apply {
            moveTo(130f, 52f)
            cubicTo(146f, 70f, 150f, 98f, 148f, 140f)
            lineTo(112f, 140f)
            cubicTo(110f, 98f, 114f, 70f, 130f, 52f)
            close()
        }
        drawPath(hull, d.ink, style = Stroke(3f, join = StrokeJoin.Round))
        drawPath(Path().apply { moveTo(130f, 52f); cubicTo(114f, 70f, 110f, 98f, 112f, 140f) }, d.port, style = Stroke(5f))
        drawPath(Path().apply { moveTo(130f, 52f); cubicTo(146f, 70f, 150f, 98f, 148f, 140f) }, d.stbd, style = Stroke(5f))
        dot(Offset(130f, 100f), 4f, d.ink)
        if (d.both) {
            if (!d.t.isNaN()) arrow(d.t, d.tColor, "T")
            if (!d.a.isNaN()) arrow(d.a, d.aColor, "A")
            windLine("A", sideText(d.a), 16f, 228f, 18f, d.aColor)
            text(d.speed, 244f, 228f, 18f, true, d.inkNow, "right")
            windLine("T", sideText(d.t), 16f, 252f, 18f, d.tColor)
            text(d.tspeed, 244f, 252f, 18f, true, d.inkNow, "right")
            return
        }
        if (!d.a.isNaN()) arrow(d.a, d.needle, "")
        text(sideText(d.a), 16f, 240f, 20f, true, d.inkNow, "left")
        text(d.speed, 244f, 240f, 20f, true, d.inkNow, "right")
        if (d.other.isNotEmpty()) text(d.other, 130f, 264f, 12f, false, d.muted)
    }

    /** The half of the dial the bow faces (wind from astern is held at the edge). */
    fun DrawScope.half() {
        arc(200f, 160f, 120f, -100f, 100f, 14f, d.track, round = true)
        arc(200f, 160f, 120f, -100f, -30f, 14f, d.port, round = true)
        arc(200f, 160f, 120f, 30f, 100f, 14f, d.stbd, round = true)
        fun held(deg: Double) = max(-100.0, min(100.0, deg))
        val c = Offset(200f, 160f)
        if (d.both) {
            if (!d.t.isNaN()) {
                val tt = pt(200f, 160f, 84f, held(d.t))
                line(c, tt, 4f, d.tColor, round = true)
                chip(tt, 9f, "T", d.tColor)
            }
            if (!d.a.isNaN()) {
                val ta = pt(200f, 160f, 92f, held(d.a))
                line(c, ta, 6f, d.aColor, round = true)
                chip(ta, 9f, "A", d.aColor)
            }
            dot(c, 10f, d.ink)
            text("P", 64f, 204f, 13f, true, d.port)
            text("S", 336f, 204f, 13f, true, d.stbd)
            windLine("A", sideShort(d.a), 20f, 36f, 20f, d.aColor)
            text(d.speed, 380f, 36f, 20f, true, d.inkNow, "right")
            windLine("T", sideShort(d.t), 20f, 60f, 20f, d.tColor)
            text(d.tspeed, 380f, 60f, 20f, true, d.inkNow, "right")
            return
        }
        if (!d.a.isNaN()) line(c, pt(200f, 160f, 104f, held(d.a)), 6f, d.needle, round = true)
        dot(c, 10f, d.ink)
        text("P", 64f, 204f, 13f, true, d.port)
        text("S", 336f, 204f, 13f, true, d.stbd)
        text(sideShort(d.a), 20f, 44f, 26f, true, d.inkNow, "left")
        text(d.speed, 380f, 44f, 26f, true, d.inkNow, "right")
        if (d.other.isNotEmpty()) text(d.other, 200f, 200f, 13f, false, d.muted)
    }

    /** A scale from 180 on the port side to 180 on the starboard side, with a pointer. */
    fun DrawScope.strip() {
        fun x(deg: Double) = (260 + 1.2778 * max(-180.0, min(180.0, deg))).toFloat()
        drawRect(d.port.copy(alpha = 0.35f), Offset(30f, 79f), Size(230f, 10f))
        drawRect(d.stbd.copy(alpha = 0.35f), Offset(260f, 79f), Size(230f, 10f))
        // With both winds the scale's numbers sit lower, for the true pointer below the bar.
        val labelY = if (d.both) 126f else 116f
        for (v in -150..150 step 30) {
            line(Offset(x(v.toDouble()), if (v == 0) 72f else 92f), Offset(x(v.toDouble()), 99f), 2f, d.ink)
            text(abs(v).toString(), x(v.toDouble()), labelY, 11f, false, d.muted)
        }
        if (d.both) {
            if (!d.a.isNaN()) {
                poly(listOf(Offset(x(d.a), 76f), Offset(x(d.a) - 8.8f, 60f), Offset(x(d.a) + 8.8f, 60f)), d.aColor)
                text("A", x(d.a) + 12, 74f, 12f, true, d.aColor, "left")
            }
            if (!d.t.isNaN()) {
                poly(listOf(Offset(x(d.t), 92f), Offset(x(d.t) - 8.8f, 108f), Offset(x(d.t) + 8.8f, 108f)), d.tColor)
                text("T", x(d.t) + 12, 108f, 12f, true, d.tColor, "left")
            }
            windLine("A", sideShort(d.a), 30f, 50f, 20f, d.aColor)
            windLine("T", sideShort(d.t), 140f, 50f, 20f, d.tColor)
            windLine("A", d.speed, 360f, 50f, 20f, d.aColor, "right")
            windLine("T", d.tspeed, 490f, 50f, 20f, d.tColor, "right")
            return
        }
        if (!d.a.isNaN()) poly(listOf(Offset(x(d.a), 76f), Offset(x(d.a) - 8.8f, 60f), Offset(x(d.a) + 8.8f, 60f)), d.needle)
        if (!d.oa.isNaN()) drawCircle(d.water, 5f, Offset(x(d.oa), 84f), style = Stroke(3f))
        text(sideText(d.a), 30f, 50f, 24f, true, d.inkNow, "left")
        text(d.speed, 490f, 50f, 24f, true, d.inkNow, "right")
    }

    /**
     * One big number, for reading from a distance: the angle, and which side, in a ring of the colors.
     */
    fun DrawScope.big() {
        arc(130f, 130f, 108f, 180f, 360f, 10f, d.port.copy(alpha = 0.4f))
        arc(130f, 130f, 108f, 0f, 180f, 10f, d.stbd.copy(alpha = 0.4f))
        if (d.both) {
            if (!d.t.isNaN()) chip(pt(130f, 130f, 108f, d.t), 12f, "T", d.tColor)
            if (!d.a.isNaN()) chip(pt(130f, 130f, 108f, d.a), 12f, "A", d.aColor)
            text("A", 52f, 128f, 34f, true, d.aColor, "left")
            text(degrees(d.a), 92f, 128f, 56f, true, d.inkNow, "left")
            text("T", 52f, 190f, 34f, true, d.tColor, "left")
            text(degrees(d.t), 92f, 190f, 56f, true, d.inkNow, "left")
            return
        }
        if (!d.a.isNaN()) dot(pt(130f, 130f, 108f, d.a), 12f, d.needle)
        text(degrees(d.a), 130f, 166f, 96f, true, d.inkNow)
        val word = sideWord(d.a)
        text(word, 130f, 204f, if (word == "STARBOARD") 22f else 24f, true, if (d.a < 0) d.port else d.stbd)
    }

    /**
     * The dial on the smallest tiles: a ring, a needle and the angle (both winds: two needles and
     * two numbers, in their colors).
     */
    fun DrawScope.mini() {
        val c = Offset(65f, 56f)
        arc(65f, 56f, 40f, 0f, 360f, 2f, d.line)
        if (d.both) {
            if (!d.t.isNaN()) line(c, pt(65f, 56f, 30f, d.t), 3f, d.tColor, round = true)
            if (!d.a.isNaN()) line(c, pt(65f, 56f, 36f, d.a), 4f, d.aColor, round = true)
            dot(c, 4f, d.ink)
            text(degrees(d.a), 32f, 116f, 20f, true, d.aColor)
            text(degrees(d.t), 98f, 116f, 20f, true, d.tColor)
            return
        }
        if (!d.a.isNaN()) line(c, pt(65f, 56f, 34f, d.a), 4f, d.needle, round = true)
        dot(c, 4f, d.ink)
        text(sideShort(d.a), 65f, 116f, 22f, true, d.inkNow)
    }
}

/**
 * The wind on a compass (the desktop's CompassTile.qml): a card turned so the
 * bow is up, the heading in a box over it, the apparent (orange, A) and true (blue, T) winds on
 * the ring where they come from, red and green arcs for the angles too close to the wind to sail,
 * the route point headed for and the course over ground; both wind speeds below. With no heading,
 * the course over ground turns the card (and says so); with neither, north is up.
 */
@Composable
internal fun CompassTile(
    name: String, heading: Double, headingIsCourse: Boolean, course: Double,
    apparent: Double, apparentSpeed: String, trueWind: Double, trueSpeed: String,
    routeBearing: Double, routeNumber: Int, overGround: Boolean, stale: Boolean,
    palette: String, far: Boolean, labelAlign: String, border: Float, h: Float,
) {
    val measurer = rememberTextMeasurer()
    val density = LocalDensity.current
    val gray = tcIn(0xFF9AA3AB, palette)
    val ink = if (stale) gray else tcIn(0xFF1B1F24, palette)
    val orange = if (stale) gray else tcIn(0xFFEA580C, palette, keep = true)
    val blue = if (stale) gray else ttIn(0xFF1D4ED8, palette)
    val white = tcIn(0xFFFFFFFF, palette)
    val muted = tcIn(0xFF5B6670, palette)
    val face = tcIn(0xFFF6F8FA, palette)
    val edge = tcIn(0xFFD5DBE0, palette)
    val red = tcIn(0xFFDC2626, palette, keep = true)
    val green = tcIn(0xFF16A34A, palette, keep = true)
    val north = tcIn(0xFFB42318, palette, keep = true)
    val hasHeading = !heading.isNaN()
    val markRoom = LocalMarkRoom.current
    // Turned by the heading: anything in degrees true, drawn relative to the bow.
    fun rel(deg: Double) = if (hasHeading) deg - heading else deg
    Column(Modifier.fillMaxSize().padding((8 + border).dp)) {
        Text(
            name, Modifier.fillMaxWidth(), maxLines = 1, overflow = TextOverflow.Ellipsis,
            fontSize = with(density) { (if (far) (h * 0.08f).coerceIn(16f, 40f) else (h * 0.06f).coerceIn(13f, 20f)).dp.toSp() },
            fontWeight = FontWeight.Bold, color = tcIn(0xFF1B1F24, palette),
            textAlign = when (labelAlign) { "left" -> TextAlign.Left; "right" -> TextAlign.Right; else -> TextAlign.Center },
        )
        Canvas(Modifier.fillMaxSize().padding(top = 4.dp)) {
            fun style(px: Float, bold: Boolean, color: Color) =
                TextStyle(fontSize = px.toSp(), fontWeight = if (bold) FontWeight.Bold else FontWeight.Normal, color = color)
            fun pt(cx: Float, cy: Float, r: Float, deg: Double) =
                Offset((cx + r * sin(Math.toRadians(deg))).toFloat(), (cy - r * cos(Math.toRadians(deg))).toFloat())
            // The heading, in a dark box over the lubber line.
            val boxH = (h * 0.1f).coerceIn(24f, 56f).dp.toPx()
            val headText = if (hasHeading) ((heading % 360 + 360) % 360).roundToInt().rem(360).toString().padStart(3, '0') + "°" else "--"
            val headLayout = measurer.measure(headText, style(boxH * 0.62f, true, white))
            val cogLayout = if (headingIsCourse && hasHeading) measurer.measure("COG", style(boxH * 0.62f * 0.45f, false, white)) else null
            val gapPx = 6.dp.toPx()
            val rowW = headLayout.size.width + (cogLayout?.let { it.size.width + gapPx } ?: 0f)
            val boxW = rowW + boxH * 0.6f
            val boxLeft = (size.width - boxW) / 2
            drawRoundRect(if (stale) gray else tcIn(0xFF1B1F24, palette), Offset(boxLeft, 0f), Size(boxW, boxH), CornerRadius(6.dp.toPx()))
            val baseY = boxH / 2 + (headLayout.firstBaseline - headLayout.size.height / 2f)
            var tx = boxLeft + (boxW - rowW) / 2
            cogLayout?.let { drawText(it, topLeft = Offset(tx, baseY - it.firstBaseline)); tx += it.size.width + gapPx }
            drawText(headLayout, topLeft = Offset(tx, baseY - headLayout.firstBaseline))
            // Both wind speeds under the dial: apparent left, true right.
            val speedsH = (h * 0.09f).coerceIn(22f, 48f).dp.toPx()
            val wide = size.width / density.density > 260
            val speedBase = size.height - speedsH * 0.22f
            fun speedLine(speed: String, word: String, color: Color, right: Boolean) {
                val px = speedsH * 0.62f
                val a = measurer.measure(speed, style(px, true, color))
                val b = measurer.measure(" $word", style(px, false, color))
                val left = if (right) size.width - markRoom.dp.toPx() - a.size.width - b.size.width else 0f
                drawText(a, topLeft = Offset(left, speedBase - a.firstBaseline))
                drawText(b, topLeft = Offset(left + a.size.width, speedBase - b.firstBaseline))
            }
            speedLine(apparentSpeed, if (wide) "apparent" else "A", orange, false)
            speedLine(trueSpeed, if (wide) (if (overGround) "over ground" else "true") else if (overGround) "T ground" else "T", blue, true)
            // The dial, in what's left; the wind marks reach a little outside its ring.
            val top = boxH
            val roomH = size.height - speedsH - 2 - top
            val r = max(20.dp.toPx(), min(size.width, roomH) / 2 / 1.08f)
            val cx = size.width / 2
            val cy = top + roomH / 2
            val c = Offset(cx, cy)
            drawCircle(face, r, c)
            drawCircle(edge, r, c, style = Stroke(1.dp.toPx()))
            // The angles too close to the wind to sail: red to port, green to starboard; they stay
            // with the bow.
            val sr = r * 0.84f
            for ((from, col) in listOf(-60f to red, 25f to green)) {
                drawArc(col, from - 90, 35f, false, Offset(cx - sr, cy - sr), Size(2 * sr, 2 * sr), style = Stroke(r * 0.07f))
            }
            // The card: ticks every 5° (long every 30°), N E S W and the degrees between, written
            // in full, turned so the heading is at the top.
            val spin = if (hasHeading) -heading else 0.0
            for (i in 0 until 72) {
                val major = i % 6 == 0
                val deg = i * 5 + spin
                val l = if (major) r * 0.11f else r * 0.06f
                drawLine(
                    if (major) ink else muted, pt(cx, cy, r * 0.97f, deg), pt(cx, cy, r * 0.97f - l, deg),
                    if (major) max(2f, r * 0.018f) else max(1f, r * 0.009f),
                )
            }
            val marks = listOf("N", "30", "60", "E", "120", "150", "S", "210", "240", "W", "300", "330")
            for ((i, m) in marks.withIndex()) {
                val main = i % 3 == 0
                val lay = measurer.measure(m, style(max(8.dp.toPx(), r * if (main) 0.12f else 0.085f), main, if (i == 0) north else ink))
                rotate((i * 30 + spin).toFloat(), c) {
                    drawText(lay, topLeft = Offset(cx - lay.size.width / 2f, cy - r * 0.76f - lay.size.height / 2f))
                }
            }
            // The lubber line: where the bow points.
            drawPath(Path().apply {
                moveTo(cx - r * 0.06f, cy - r * 0.99f); lineTo(cx + r * 0.06f, cy - r * 0.99f); lineTo(cx, cy - r * 0.87f); close()
            }, ink)
            // The course over ground: dashed, from the boat (not when it stands in for the heading).
            if (!course.isNaN() && !headingIsCourse) {
                val a = rel(course)
                for (i in 0 until 6) {
                    val from = r * (0.12f + i * 0.1f)
                    drawLine(ink, pt(cx, cy, from, a), pt(cx, cy, from + r * 0.06f, a), 2f)
                }
            }
            // The route point headed for: a line to its numbered circle, as on the chart.
            if (!routeBearing.isNaN() && routeNumber > 0) {
                val a = rel(routeBearing)
                drawLine(blue, c, pt(cx, cy, r * 0.55f, a), max(2f, r * 0.02f))
                val at = pt(cx, cy, r * 0.6f, a)
                drawCircle(blue, r * 0.08f, at)
                val lay = measurer.measure(routeNumber.toString(), style(r * 0.16f * 0.6f, true, white))
                drawText(lay, topLeft = Offset(at.x - lay.size.width / 2f, at.y - lay.size.height / 2f))
            }
            // The boat, bow up.
            val hull = Path().apply {
                moveTo(cx, cy - r * 0.33f)
                cubicTo(cx + r * 0.11f, cy - r * 0.21f, cx + r * 0.13f, cy + r * 0.05f, cx + r * 0.09f, cy + r * 0.31f)
                lineTo(cx - r * 0.09f, cy + r * 0.31f)
                cubicTo(cx - r * 0.13f, cy + r * 0.05f, cx - r * 0.11f, cy - r * 0.21f, cx, cy - r * 0.33f)
                close()
            }
            drawPath(hull, white)
            drawPath(hull, ink, style = Stroke(max(1.5f, r * 0.015f)))
            // The winds, on the ring where they come from: true under apparent.
            for ((a, col, letter) in listOf(Triple(trueWind, blue, "T"), Triple(apparent, orange, "A"))) {
                if (a.isNaN()) continue
                rotate(a.toFloat(), c) {
                    val p = Path().apply {
                        moveTo(cx, cy - r * 0.88f); lineTo(cx - r * 0.09f, cy - r * 1.07f); lineTo(cx + r * 0.09f, cy - r * 1.07f); close()
                    }
                    drawPath(p, col)
                    drawPath(p, white, style = Stroke(1f))
                    val lay = measurer.measure(letter, style(max(8.dp.toPx(), r * 0.08f), true, white))
                    drawText(lay, topLeft = Offset(cx - lay.size.width / 2f, cy - r * 1.02f - lay.size.height / 2f))
                }
            }
        }
    }
}
