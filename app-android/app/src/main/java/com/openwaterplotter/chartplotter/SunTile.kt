package com.openwaterplotter.chartplotter

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import org.json.JSONObject
import java.time.Instant
import java.time.ZoneId
import java.time.ZoneOffset
import kotlin.math.abs
import kotlin.math.floor
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

// A sunrise and sunset tile (docs/10 §10.12; the desktop's SunTile.qml): the day's sunrise and
// sunset where the boat is, the hours of daylight and how long until the next one; with first and
// last light (civil or nautical twilight) if set up so. The times come from the core's sky
// (sky.rs), which carries every sun event for a day and a bit either side of now; the tile picks
// "today's" in its time zone, the boat's unless set otherwise.

/**
 * A tile's time zone: "boat" (the core's sky.zone, where the boat is), "" (this device's), "utc",
 * or a zone's name. Null: the boat's with no position yet (this device's is used).
 */
internal fun zoneOf(zone: String, sky: JSONObject?): ZoneId? = runCatching {
    when (zone) {
        "" -> ZoneId.systemDefault()
        "utc" -> ZoneOffset.UTC
        "boat" -> sky?.optString("zone")?.takeIf { it.isNotEmpty() }?.let { ZoneId.of(it) }
        else -> ZoneId.of(zone)
    }
}.getOrNull()

/** "UTC−8", "UTC+5:30", "UTC" for an offset in seconds. */
internal fun utcText(offsetS: Int): String {
    if (offsetS == 0) return "UTC"
    val m = abs(offsetS) / 60
    return "UTC" + (if (offsetS < 0) "−" else "+") + (m / 60) + if (m % 60 != 0) ":" + (m % 60).toString().padStart(2, '0') else ""
}

/** "9 h 12 min", "40 min". */
internal fun hoursText(seconds: Double): String {
    val m = max(0, (seconds / 60).roundToInt())
    return if (m >= 60) "${m / 60} h ${m % 60} min" else "$m min"
}

@Composable
internal fun SunTile(tile: JSONObject, feed: DashFeed, palette: String, far: Boolean, labelAlign: String, border: Float, height: Float) {
    val context = LocalContext.current
    val density = LocalDensity.current
    fun c(day: Long) = tcIn(day, palette)
    val units = remember(feed.settings) { Units(feed.settings, context) }
    val sky = feed.sky
    val zoneName = if (tile.has("zone")) tile.optString("zone") else "boat"
    val zone = zoneOf(zoneName, sky)
    val shownZone = zone ?: ZoneId.systemDefault()
    val at = sky?.optDouble("at") ?: Double.NaN
    val events = sky?.optJSONArray("events")?.let { a -> (0 until a.length()).mapNotNull { a.optJSONObject(it) } } ?: emptyList()

    // "Today" in the tile's zone, and its events.
    val dayStart = if (at.isNaN()) 0.0 else Instant.ofEpochSecond(at.toLong()).atZone(shownZone).toLocalDate().atStartOfDay(shownZone).toEpochSecond().toDouble()
    val dayEnd = if (at.isNaN()) 0.0 else Instant.ofEpochSecond(at.toLong()).atZone(shownZone).toLocalDate().plusDays(1).atStartOfDay(shownZone).toEpochSecond().toDouble()
    fun eventToday(kind: String) = events.firstOrNull { it.optString("kind") == kind && it.optDouble("unix") >= dayStart && it.optDouble("unix") < dayEnd }
        ?.optDouble("unix") ?: Double.NaN
    fun timeText(unix: Double) = if (unix.isNaN()) "--" else units.clockIn(unix, shownZone)
    val rise = eventToday("sunrise")
    val set = eventToday("sunset")
    val twilight = tile.optString("shape").takeIf { it == "civil" || it == "nautical" } ?: ""

    val note = when {
        sky == null -> "Waiting for the boat's position"
        rise.isNaN() && set.isNaN() ->
            if (sky.optDouble("sun_altitude_deg") > 0) "The sun is up all day" else "The sun stays below the horizon all day"
        else -> ""
    }
    val next = events.firstOrNull { (it.optString("kind") == "sunrise" || it.optString("kind") == "sunset") && it.optDouble("unix") > at }
    val nextText = next?.let { (if (it.optString("kind") == "sunrise") "Sunrise" else "Sunset") + " in " + hoursText(it.optDouble("unix") - at) } ?: ""
    val daylightText = if (!rise.isNaN() && !set.isNaN() && set > rise) "Daylight " + hoursText(set - rise) else ""
    val lightText = if (twilight.isNotEmpty())
        "First light " + timeText(eventToday(twilight + "_dawn")) + "  ·  Last light " + timeText(eventToday(twilight + "_dusk")) else ""
    val zoneText = when {
        sky == null -> ""
        zoneName == "" -> ""
        zoneName == "utc" -> "Times in UTC"
        zone == null -> if (zoneName == "boat") "This device's time (no GPS)" else ""
        else -> (if (zoneName == "boat") "Boat" else zoneName.substringAfterLast('/').replace('_', ' ')) + " time " +
            utcText(zone.rules.getOffset(Instant.ofEpochSecond(at.toLong())).totalSeconds)
    }

    fun sp(dp: Float) = with(density) { dp.dp.toSp() }
    Column(Modifier.fillMaxSize().padding((8 + border).dp)) {
        Text(
            tile.optString("label").ifEmpty { "Sun" }, Modifier.fillMaxWidth(), maxLines = 1, overflow = TextOverflow.Ellipsis,
            fontSize = sp(if (far) (height * 0.14f).coerceIn(16f, 40f) else (height * 0.1f).coerceIn(13f, 20f)),
            fontWeight = if (far) FontWeight.Bold else FontWeight.Normal,
            color = if (far) c(0xFF1B1F24) else c(0xFF5B6670),
            textAlign = when (labelAlign) { "left" -> TextAlign.Left; "right" -> TextAlign.Right; else -> TextAlign.Center },
        )
        Spacer(Modifier.height(2.dp))
        if (note.isNotEmpty()) {
            Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                Text(note, fontSize = sp((height * 0.1f).coerceIn(13f, 20f)), color = c(0xFF5B6670), textAlign = TextAlign.Center)
            }
            return@Column
        }
        BoxWithConstraints(Modifier.fillMaxSize()) {
            val areaH = maxHeight.value
            val timesH = areaH * (if (lightText.isNotEmpty()) 0.6f else 0.72f)
            // The time's size: no larger than suits the tile's height.
            val timeSize = (height * 0.2f).coerceIn(14f, 48f)
            Column(Modifier.fillMaxSize()) {
                // Sunrise and sunset side by side, each a small sun on the horizon over its time.
                Row(Modifier.fillMaxWidth().height(timesH.dp)) {
                    for (up in listOf(true, false)) {
                        BoxWithConstraints(Modifier.weight(1f).fillMaxHeight(), contentAlignment = Alignment.Center) {
                            val s = minOf(maxHeight.value * 0.32f, 34f, timeSize * 0.75f)
                            val halfW = maxWidth.value
                            Column(horizontalAlignment = Alignment.CenterHorizontally) {
                                SunIcon(up, s, c(0xFF5B6670), tcIn(0xFFF59E0B, palette, keep = true))
                                Text(
                                    timeText(if (up) rise else set),
                                    Modifier.fillMaxWidth().padding(horizontal = max(6f, halfW * 0.1f).dp),
                                    fontSize = sp(min(timeSize, halfW * 0.8f / 4.2f).coerceAtLeast(12f)), fontWeight = FontWeight.Bold,
                                    color = c(0xFF1B1F24), textAlign = TextAlign.Center, maxLines = 1, softWrap = false,
                                )
                            }
                        }
                    }
                }
                // What's next, the daylight, twilight if wanted and the zone: a line each, as large as
                // the space allows, only those that fit whole.
                val texts = listOf(nextText, daylightText, lightText, zoneText).filter { it.isNotEmpty() }
                val linesH = areaH - timesH
                val fits = max(0, min(texts.size, floor(linesH / (10 * 1.35f)).toInt()))
                val lineSize = (linesH / (max(1, fits) * 1.35f)).coerceIn(10f, 17f)
                Column(Modifier.fillMaxWidth()) {
                    texts.take(fits).forEachIndexed { i, s ->
                        Text(
                            s, Modifier.fillMaxWidth(), fontSize = sp(lineSize), maxLines = 1, overflow = TextOverflow.Ellipsis,
                            color = if (i < 2 && s != zoneText) c(0xFF3D4650) else c(0xFF5B6670), textAlign = TextAlign.Center,
                        )
                    }
                }
            }
        }
    }
}

/** The sun half over the horizon, an arrow up (sunrise) or down (sunset) beside it. */
@Composable
private fun SunIcon(up: Boolean, s: Float, line: androidx.compose.ui.graphics.Color, sun: androidx.compose.ui.graphics.Color) {
    Canvas(Modifier.size((s * 1.6f).dp, s.dp)) {
        val w = size.width
        val h = size.height
        val r = h * 0.42f
        val cx = w / 2 - r * 0.25f
        val base = h * 0.8f
        drawArc(sun, 180f, 180f, true, topLeft = Offset(cx - r, base - r), size = Size(2 * r, 2 * r))
        val px = 1.5f * density
        drawLine(line, Offset(0f, base), Offset(w, base), px)
        val ax = w - r * 0.55f
        val top = h * 0.12f
        val bottom = base - 3 * density
        val a = 4 * density
        drawLine(line, Offset(ax, top), Offset(ax, bottom), px, StrokeCap.Round)
        if (up) {
            drawLine(line, Offset(ax - a, top + a), Offset(ax, top), px, StrokeCap.Round)
            drawLine(line, Offset(ax + a, top + a), Offset(ax, top), px, StrokeCap.Round)
        } else {
            drawLine(line, Offset(ax - a, bottom - a), Offset(ax, bottom), px, StrokeCap.Round)
            drawLine(line, Offset(ax + a, bottom - a), Offset(ax, bottom), px, StrokeCap.Round)
        }
    }
}
