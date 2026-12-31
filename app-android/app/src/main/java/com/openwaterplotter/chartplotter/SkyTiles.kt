package com.openwaterplotter.chartplotter

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.delay
import org.json.JSONObject
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.util.Locale
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min

// The clock, position and moon tiles (docs/10 §10.12; the desktop's ClockTile, PositionTile and
// MoonTile.qml): text, mostly, from the core's state.

/** A tile's name along its top, as every tile has it. */
@Composable
private fun TileName(text: String, palette: String, far: Boolean, labelAlign: String, height: Float, bigger: Boolean = false) {
    val density = LocalDensity.current
    Text(
        text, Modifier.fillMaxWidth(), maxLines = 1, overflow = TextOverflow.Ellipsis,
        fontSize = with(density) {
            (if (far) (height * (if (bigger) 0.14f else 0.12f)).coerceIn(16f, 40f) else (height * 0.1f).coerceIn(13f, 20f)).dp.toSp()
        },
        fontWeight = if (far) FontWeight.Bold else FontWeight.Normal,
        color = if (far) tcIn(0xFF1B1F24, palette) else tcIn(0xFF5B6670, palette),
        textAlign = when (labelAlign) { "left" -> TextAlign.Left; "right" -> TextAlign.Right; else -> TextAlign.Center },
    )
}

/** The smallest a line on a tile is written, dp. */
private const val LEAST_LINE = 10f

/**
 * One line as large as fits its box, bold (the desktop's Text.Fit), from `maxDp` down to
 * [LEAST_LINE]. `shorter`: what to write where it wouldn't fit even then, longest first.
 */
@Composable
private fun FitLine(
    text: String, modifier: Modifier, color: Color, align: TextAlign, maxDp: Float, bold: Boolean = true, shorter: List<String> = emptyList(),
) {
    val density = LocalDensity.current
    val measurer = rememberTextMeasurer()
    BoxWithConstraints(modifier, contentAlignment = Alignment.Center) {
        val style = TextStyle(fontSize = with(density) { 100.dp.toSp() }, fontWeight = if (bold) FontWeight.Bold else FontWeight.Normal)
        val (wide, high) = with(density) { maxWidth.toPx() to maxHeight.toPx() }
        fun sizeOf(line: String): Pair<Float, Float> {
            val m = measurer.measure(line, style, maxLines = 1, softWrap = false)
            return 95f * wide / max(1, m.size.width) to 95f * high / max(1, m.size.height)
        }
        val shown = (listOf(text) + shorter).let { lines -> lines.firstOrNull { sizeOf(it).first >= LEAST_LINE } ?: lines.last() }
        val size = sizeOf(shown).let { (w, h) -> min(w, h) }.coerceIn(LEAST_LINE, maxDp)
        Text(
            // (No letter spacing: the theme's isn't in what was measured, and doesn't shrink with the text.)
            shown, Modifier.fillMaxWidth(), fontSize = with(density) { size.dp.toSp() }, fontWeight = if (bold) FontWeight.Bold else FontWeight.Normal,
            letterSpacing = 0.sp, color = color, textAlign = align, maxLines = 1, softWrap = false,
        )
    }
}

private fun alignOf(valueAlign: String) = when (valueAlign) { "left" -> TextAlign.Left; "right" -> TextAlign.Right; else -> TextAlign.Center }

/**
 * A latitude or longitude as the tile is set: "dm" 47°41.107′ N, "dms" 47°41′06.4″ N, "dd" 47.68512° N
 * (the desktop's positionText).
 */
internal fun positionText(v: Double, isLat: Boolean, fmt: String): String {
    if (!v.isFinite()) return "--"
    val side = if (isLat) (if (v < 0) "S" else "N") else (if (v < 0) "W" else "E")
    val a = abs(v)
    val width = if (isLat) 2 else 3
    if (fmt == "dd") return "%.5f".format(Locale.US, a) + "° " + side
    var deg = a.toInt()
    if (fmt == "dms") {
        var secs = Math.round((a - deg) * 36000) / 10.0
        if (secs >= 3600) { deg += 1; secs -= 3600 }
        val m = (secs / 60).toInt()
        val s = secs - m * 60
        return deg.toString().padStart(width, '0') + "°" + m.toString().padStart(2, '0') + "′" + "%04.1f".format(Locale.US, s) + "″ " + side
    }
    return coordText(v, isLat)
}

/** The boat's position, its latitude over its longitude, as large as fits. */
@Composable
internal fun PositionTile(tile: JSONObject, feed: DashFeed, palette: String, far: Boolean, shortLabels: Boolean, labelAlign: String, valueAlign: String, border: Float, height: Float) {
    val pos = feed.vessel?.optJSONObject("position")
    val at = pos?.optJSONObject("value")
    // At another time on the timeline: no position (it's the boat's now).
    val has = at != null && feed.timeOffset == 0.0
    val fmt = tile.optString("shape").ifEmpty { "dm" }
    val color = if (pos?.optBoolean("stale") == true) tcIn(0xFF9AA3AB, palette) else tcIn(0xFF1B1F24, palette)
    Column(Modifier.fillMaxSize().padding((8 + border).dp)) {
        TileName(tile.optString("label").ifEmpty { if (shortLabels) "POS" else "Position" }, palette, far, labelAlign, height, bigger = true)
        Spacer(Modifier.height(2.dp))
        for (isLat in listOf(true, false)) {
            FitLine(
                if (has) positionText(if (isLat) at!!.optDouble("lat") else at!!.optDouble("lon"), isLat, fmt) else "--",
                Modifier.fillMaxWidth().weight(1f), color, alignOf(valueAlign), 72f,
            )
        }
    }
}

/**
 * The time, in this device's zone, the boat's or UTC; the date and zone under it. Amber while the
 * timeline is away from now (the time shown).
 */
@Composable
internal fun ClockTile(tile: JSONObject, feed: DashFeed, palette: String, far: Boolean, labelAlign: String, valueAlign: String, border: Float, height: Float) {
    val context = LocalContext.current
    val units = remember(feed.settings) { Units(feed.settings, context) }
    // The minute turns over on time: checked each second.
    var nowMs by remember { mutableLongStateOf(System.currentTimeMillis()) }
    LaunchedEffect(Unit) { while (true) { delay(1000); nowMs = System.currentTimeMillis() } }
    val at = nowMs / 1000.0 + feed.timeOffset
    val zone = tile.optString("shape")
    val boatUnknown = zone == "boat" && zoneOf("boat", feed.sky) == null
    val shownZone = zoneOf(zone, feed.sky) ?: ZoneId.systemDefault()
    val d = Instant.ofEpochSecond(at.toLong()).atZone(shownZone)
    val zoneName = when {
        zone == "boat" -> if (boatUnknown) "No GPS: this device's" else "Boat"
        zone == "" || zone == "utc" -> ""
        else -> zoneCity(zone)
    }
    val shifted = feed.timeOffset != 0.0
    val amber = tk(0xFFB7791F)
    val date = d.format(DateTimeFormatter.ofPattern("EEE MMM d", Locale.US))
    val shift = if (shifted) "  ·  " + units.offset(feed.timeOffset) else ""
    val under = date + "  " + (if (zoneName.isNotEmpty()) "$zoneName " else "") + utcText(d.offset.totalSeconds) + shift
    // On a small tile, the place before its offset from UTC, and before the date.
    val shorter = if (zoneName.isEmpty()) listOf(date + shift) else listOf("$date  $zoneName$shift", zoneName + shift)
    Column(Modifier.fillMaxSize().padding((8 + border).dp)) {
        TileName(tile.optString("label").ifEmpty { "Time" }, palette, far, labelAlign, height, bigger = true)
        FitLine(units.clockIn(at, shownZone), Modifier.fillMaxWidth().weight(0.68f), if (shifted) amber else tcIn(0xFF1B1F24, palette), alignOf(valueAlign), 120f)
        FitLine(under, Modifier.fillMaxWidth().weight(0.32f), if (shifted) amber else tcIn(0xFF5B6670, palette), alignOf(valueAlign), 22f, bold = false, shorter = shorter)
    }
}

/**
 * The moon's phase in words, from where it is in its month (0 new, 0.5 full): the four main
 * phases for about a day either side, the in-between ones otherwise.
 */
internal fun moonName(age: Double): String {
    val a = ((age % 1) + 1) % 1
    fun near(x: Double) = abs(a - x) < 0.034 || abs(a - x - 1) < 0.034
    return when {
        near(0.0) -> "New moon"
        near(0.25) -> "First quarter"
        near(0.5) -> "Full moon"
        near(0.75) -> "Last quarter"
        a < 0.25 -> "Waxing crescent"
        a < 0.5 -> "Waxing gibbous"
        a < 0.75 -> "Waning gibbous"
        else -> "Waning crescent"
    }
}

/**
 * The moon as it looks (lit on the right while waxing, in the north), its phase, how much is lit,
 * its rise and set today, and the next full or new moon.
 */
@Composable
internal fun MoonTile(tile: JSONObject, feed: DashFeed, palette: String, far: Boolean, labelAlign: String, border: Float, width: Float, height: Float) {
    val context = LocalContext.current
    val density = LocalDensity.current
    val units = remember(feed.settings) { Units(feed.settings, context) }
    val sky = feed.sky
    val m = sky?.optJSONObject("moon")
    val zoneName = if (tile.has("zone")) tile.optString("zone") else "boat"
    val zone = zoneOf(zoneName, sky)
    val shownZone = zone ?: ZoneId.systemDefault()
    val at = sky?.optDouble("at") ?: Double.NaN
    Column(Modifier.fillMaxSize().padding((8 + border).dp)) {
        TileName(tile.optString("label").ifEmpty { "Moon" }, palette, far, labelAlign, height, bigger = true)
        Spacer(Modifier.height(4.dp))
        if (m == null || at.isNaN()) {
            Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                Text(
                    "Waiting for the boat's position", fontSize = with(density) { (height * 0.1f).coerceIn(13f, 20f).dp.toSp() },
                    color = tcIn(0xFF5B6670, palette), textAlign = TextAlign.Center,
                )
            }
            return@Column
        }
        val events = sky.optJSONArray("events")?.let { a -> (0 until a.length()).mapNotNull { a.optJSONObject(it) } } ?: emptyList()
        val day = Instant.ofEpochSecond(at.toLong()).atZone(shownZone).toLocalDate()
        val dayStart = day.atStartOfDay(shownZone).toEpochSecond().toDouble()
        val dayEnd = day.plusDays(1).atStartOfDay(shownZone).toEpochSecond().toDouble()
        fun today(kind: String) = events.firstOrNull { it.optString("kind") == kind && it.optDouble("unix") >= dayStart && it.optDouble("unix") < dayEnd }
            ?.let { units.clockIn(it.optDouble("unix"), shownZone) } ?: "--"
        val full = if (m.isNull("next_full")) Double.POSITIVE_INFINITY else m.optDouble("next_full", Double.POSITIVE_INFINITY)
        val new = if (m.isNull("next_new")) Double.POSITIVE_INFINITY else m.optDouble("next_new", Double.POSITIVE_INFINITY)
        val nextText = if (full.isInfinite() && new.isInfinite()) "" else
            (if (full <= new) "Full moon " else "New moon ") + Instant.ofEpochSecond(min(full, new).toLong()).atZone(shownZone)
                .format(DateTimeFormatter.ofPattern("EEE d", Locale.US))
        val zoneText = when {
            zoneName == "" -> ""
            zoneName == "utc" -> "Times in UTC"
            zone == null -> if (zoneName == "boat") "This device's time (no GPS)" else ""
            else -> (if (zoneName == "boat") "Boat" else zoneName.substringAfterLast('/').replace('_', ' ')) + " time " +
                utcText(zone.rules.getOffset(Instant.ofEpochSecond(at.toLong())).totalSeconds)
        }
        val age = m.optDouble("age")
        val lit = m.optDouble("illumination")
        val lines = listOf("${Math.round(lit * 100)}% lit", "Rises " + today("moonrise"), "Sets " + today("moonset"), nextText) +
            if (zoneText.isNotEmpty()) listOf(zoneText) else emptyList()
        val south = sky.optDouble("lat") < 0
        val tall = height > width * 1.1f
        BoxWithConstraints(Modifier.fillMaxSize()) {
            val w = maxWidth.value
            val h = maxHeight.value
            val moonSize = max(10f, if (tall) min(w, h * 0.4f) else min(h, w * 0.42f))
            val textH = if (tall) h - moonSize - 6 else h
            val small = (textH / (lines.size * 1.4f + 2.1f)).coerceIn(9f, 17f)
            val big = (small * 1.45f).coerceIn(12f, 26f)
            val align = if (tall) TextAlign.Center else TextAlign.Left
            val texts: @Composable (Modifier) -> Unit = { mod ->
                Column(mod) {
                    Text(
                        moonName(age), Modifier.fillMaxWidth(), fontSize = with(density) { big.dp.toSp() }, fontWeight = FontWeight.Bold,
                        color = tcIn(0xFF1B1F24, palette), textAlign = align, maxLines = 1, overflow = TextOverflow.Ellipsis,
                    )
                    lines.filter { it.isNotEmpty() }.forEachIndexed { i, s ->
                        Text(
                            s, Modifier.fillMaxWidth(), fontSize = with(density) { small.dp.toSp() },
                            color = if (i >= 3) tcIn(0xFF5B6670, palette) else tcIn(0xFF3D4650, palette),
                            textAlign = align, maxLines = 1, overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
            }
            if (tall) {
                Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally) {
                    MoonFace(age, lit, south, moonSize, palette)
                    Spacer(Modifier.height(6.dp))
                    texts(Modifier.fillMaxWidth())
                }
            } else {
                Row(Modifier.fillMaxSize(), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    MoonFace(age, lit, south, moonSize, palette)
                    texts(Modifier.weight(1f))
                }
            }
        }
    }
}

/**
 * The moon's face: the dark disc, the lit half, and the lit or dark ellipse that makes the phase.
 */
@Composable
private fun MoonFace(age: Double, illumination: Double, south: Boolean, sizeDp: Float, palette: String) {
    val dark = tk(0xFF3D4650)
    val lit = tk(0xFFF5E7A1)
    val rim = tcIn(0xFF8C96A0, palette)
    Canvas(Modifier.size(sizeDp.dp)) {
        val r = size.width / 2 - 1 * density
        val c = center
        drawCircle(dark, r, c)
        // Lit on the right while waxing in the north (on the left in the south).
        val rightLit = (age < 0.5) != south
        drawArc(lit, if (rightLit) -90f else 90f, 180f, true, topLeft = Offset(c.x - r, c.y - r), size = Size(2 * r, 2 * r))
        val rx = (abs(1 - 2 * illumination) * r).toFloat()
        drawOval(if (illumination < 0.5) dark else lit, topLeft = Offset(c.x - rx, c.y - r), size = Size(2 * rx, 2 * r))
        drawCircle(rim, r, c, style = Stroke(1 * density))
    }
}
