package com.openwaterplotter.chartplotter

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import org.json.JSONObject
import java.time.Instant
import java.time.ZoneId
import kotlin.math.ceil
import kotlin.math.floor
import kotlin.math.max
import kotlin.math.min

// The time tiles, as the desktop's: Sun path (the sun's height across the
// day), Day and night (the day's light along a bar), Arrival time (FR-NAV-013), Follow route
// (the route bar's Follow / Stop button) and Timer (timer.rs: one countdown for the boat).

@Composable
private fun TileLabel(text: String, palette: String, far: Boolean, labelAlign: String, size: Float, color: Color? = null, bold: Boolean = far) {
    val density = LocalDensity.current
    Text(
        text, Modifier.fillMaxWidth(), maxLines = 1, overflow = TextOverflow.Ellipsis,
        fontSize = with(density) { size.dp.toSp() }, fontWeight = if (bold) FontWeight.Bold else FontWeight.Normal,
        color = color ?: if (far) tcIn(0xFF1B1F24, palette) else tcIn(0xFF5B6670, palette),
        textAlign = when (labelAlign) { "left" -> TextAlign.Left; "right" -> TextAlign.Right; else -> TextAlign.Center },
    )
}

@Composable
private fun CenterNote(text: String, palette: String, h: Float) {
    val density = LocalDensity.current
    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
        Text(text, fontSize = with(density) { (h * 0.1f).coerceIn(13f, 20f).dp.toSp() }, color = tcIn(0xFF5B6670, palette), textAlign = TextAlign.Center)
    }
}

/**
 * The sun's day in a tile's zone: the day's start and end (midnight to midnight), its heights
 * [(unix, degrees)] from the sky's sun_path (its ends interpolated), today's events by kind, and
 * the line saying which time.
 */
internal class SunDay(feed: DashFeed, zoneName: String) {
    val sky = feed.sky
    val zone: ZoneId? = zoneOf(zoneName, sky)
    val shownZone: ZoneId = zone ?: ZoneId.systemDefault()
    val at = sky?.optDouble("at") ?: Double.NaN
    val start: Double
    val end: Double
    val samples: List<Pair<Double, Double>>
    init {
        if (at.isNaN()) { start = Double.NaN; end = Double.NaN; samples = emptyList() } else {
            val d = Instant.ofEpochSecond(at.toLong()).atZone(shownZone).toLocalDate()
            start = d.atStartOfDay(shownZone).toEpochSecond().toDouble()
            end = d.plusDays(1).atStartOfDay(shownZone).toEpochSecond().toDouble()
            samples = sunPathIn(sky)
        }
    }
    private fun sunPathIn(sky: JSONObject?): List<Pair<Double, Double>> {
        val path = sky?.optJSONArray("sun_path") ?: return emptyList()
        val from = sky.optDouble("sun_path_from")
        val step = sky.optDouble("sun_path_step_s")
        if (!from.isFinite() || !(step > 0)) return emptyList()
        fun heightAt(t: Double): Double {
            val x = (t - from) / step
            val i = floor(x).toInt()
            if (i < 0 || i + 1 >= path.length()) return Double.NaN
            return path.optDouble(i) + (path.optDouble(i + 1) - path.optDouble(i)) * (x - i)
        }
        if (heightAt(start).isNaN() || heightAt(end).isNaN()) return emptyList()
        val out = mutableListOf(start to heightAt(start))
        var k = ceil((start - from) / step).toInt()
        while (from + k * step < end) {
            val t = from + k * step
            if (t > start) out.add(t to path.optDouble(k))
            k++
        }
        out.add(end to heightAt(end))
        return out
    }
    fun event(kind: String): Double = sky?.optJSONArray("events").objects()
        .firstOrNull { it.optString("kind") == kind && it.optDouble("unix") >= start && it.optDouble("unix") < end }?.optDouble("unix") ?: Double.NaN
    val zoneText: String = when {
        sky == null || zoneName == "" -> ""
        zoneName == "utc" -> "Times in UTC"
        zone == null -> if (zoneName == "boat") "This device's time (no GPS)" else ""
        else -> (if (zoneName == "boat") "Boat" else zoneName.substringAfterLast('/').replace('_', ' ')) + " time " +
            utcText(zone.rules.getOffset(Instant.ofEpochSecond(at.toLong())).totalSeconds)
    }
}

/**
 * How light it is with the sun this high: "day" (any of it up, as sunrise counts it), "civil"
 * and "nautical" twilight, or "night".
 */
private fun lightAt(alt: Double) = if (alt > -0.833) "day" else if (alt > -6) "civil" else if (alt > -12) "nautical" else "night"

/**
 * The day as stretches of the same light: (light, from, to), each change put where the sun
 * crosses that height, between two samples in proportion.
 */
private fun lightStretches(samples: List<Pair<Double, Double>>): List<Triple<String, Double, Double>> {
    val edges = listOf(-0.833, -6.0, -12.0)
    val out = mutableListOf<Triple<String, Double, Double>>()
    for ((i, s) in samples.withIndex()) {
        if (out.isEmpty()) { out.add(Triple(lightAt(s.second), s.first, s.first)); continue }
        val p = samples[i - 1]
        val crossings = edges.filter { h -> (p.second - h) * (s.second - h) < 0 || (s.second == h && p.second != h) }
            .map { h -> p.first + (s.first - p.first) * (h - p.second) / (s.second - p.second) }.sorted()
        for ((c, t) in crossings.withIndex()) {
            // The light just after this crossing: the sun's height a moment later.
            val after = if (c + 1 < crossings.size) (t + crossings[c + 1]) / 2 else s.first
            val light = lightAt(p.second + (s.second - p.second) * (after - p.first) / (s.first - p.first))
            val last = out.last()
            if (light == last.first) continue
            out[out.size - 1] = last.copy(third = t)
            out.add(Triple(light, t, t))
        }
        out[out.size - 1] = out.last().copy(third = s.first)
    }
    return out
}

/** Lines of text under a picture, as many as fit whole, the first bold. */
@Composable
private fun Lines(texts: List<String>, maxH: Float, palette: String, maxSize: Float, firstBold: Boolean) {
    val density = LocalDensity.current
    val fits = max(0, min(texts.size, floor(maxH / (10 * 1.35f)).toInt()))
    val size = (maxH / (max(1, fits) * 1.35f)).coerceIn(10f, maxSize)
    Column(Modifier.fillMaxWidth()) {
        for ((i, s) in texts.take(fits).withIndex()) {
            Text(
                s, Modifier.fillMaxWidth(), maxLines = 1, overflow = TextOverflow.Ellipsis, textAlign = TextAlign.Center,
                fontSize = with(density) { size.dp.toSp() }, fontWeight = if (i == 0 && firstBold) FontWeight.Bold else FontWeight.Normal,
                color = if (i == 0) tcIn(0xFF1B1F24, palette) else tcIn(0xFF5B6670, palette),
            )
        }
    }
}

/**
 * The sun's path across the sky today: its height from midnight to midnight where the boat is,
 * the part above the horizon shaded, and where it is at the timeline's time.
 */
@Composable
internal fun SunPathTile(t: JSONObject, feed: DashFeed, palette: String, far: Boolean, labelAlign: String, border: Float, h: Float) {
    val context = LocalContext.current
    val units = remember(feed.settings) { Units(feed.settings, context) }
    val zoneName = if (t.has("zone")) t.optString("zone") else "boat"
    val day = SunDay(feed, zoneName)
    val s = day.samples
    fun time(unix: Double) = if (unix.isNaN()) "--" else units.clockIn(unix, day.shownZone)
    val high = s.maxByOrNull { it.second }
    val alt = day.sky?.optDouble("sun_altitude_deg") ?: Double.NaN
    val texts = listOf(
        "Sunrise " + time(day.event("sunrise")) + "  ·  Sunset " + time(day.event("sunset")),
        if (day.sky == null) "" else if (alt > 0) "Sun ${alt.toInt()}° up" else "Sun below the horizon",
        if (high != null && high.second > 0) "Highest ${Math.round(high.second)}° at " + time(high.first) else "",
        day.zoneText,
    ).filter { it.isNotEmpty() }
    val amber = tcIn(0xFFF59E0B, palette, keep = true)
    val shade = tcIn(0xFFFDE68A, palette, keep = true)
    val gray = tcIn(0xFF9AA5AE, palette)
    val horizonInk = tcIn(0xFF5B6670, palette)
    val white = tcIn(0xFFFFFFFF, palette)
    val sunEdge = tcIn(0xFFB45309, palette, keep = true)
    Column(Modifier.fillMaxSize().padding((8 + border).dp)) {
        TileLabel(t.optString("label").ifEmpty { "Sun path" }, palette, far, labelAlign,
            if (far) (h * 0.14f).coerceIn(16f, 40f) else (h * 0.1f).coerceIn(13f, 20f))
        if (day.sky == null || s.size < 2) {
            CenterNote(if (day.sky == null) "Waiting for the boat's position" else "Working out the sun's path…", palette, h)
            return@Column
        }
        BoxWithConstraints(Modifier.fillMaxSize().padding(top = 4.dp)) {
            val roomH = maxHeight.value
            val arcH = roomH * 0.66f
            Column {
                Canvas(Modifier.fillMaxWidth().height(arcH.dp)) {
                    val w = size.width
                    val hh = size.height
                    val t0 = s.first().first
                    val t1 = s.last().first
                    // The horizon two thirds of the way down: the arc above it, up to the day's
                    // highest, gets that room; the night below, down to its lowest, the rest.
                    val hi = max(10.0, s.maxOf { it.second })
                    val lo = min(-10.0, s.minOf { it.second })
                    val pad = 6.dp.toPx()
                    val horizon = pad + (hh - 2 * pad) * 0.68f
                    fun x(tt: Double) = ((tt - t0) / (t1 - t0) * w).toFloat()
                    fun y(a: Double) = if (a >= 0) horizon - (a / hi).toFloat() * (horizon - pad) else horizon + (a / lo).toFloat() * (hh - pad - horizon)
                    drawPath(Path().apply {
                        moveTo(0f, horizon); s.forEach { lineTo(x(it.first), min(horizon, y(it.second))) }; lineTo(w, horizon); close()
                    }, shade)
                    for (i in 1 until s.size) {
                        val a = s[i - 1]
                        val b = s[i]
                        drawLine(if ((a.second + b.second) / 2 > 0) amber else gray, Offset(x(a.first), y(a.second)), Offset(x(b.first), y(b.second)), 2.dp.toPx())
                    }
                    drawLine(horizonInk, Offset(0f, horizon), Offset(w, horizon), 1.5f.dp.toPx())
                    // The sun now, on the curve: filled while up, an outline while below.
                    val now = day.at
                    if (now in t0..t1) {
                        var a = s[0].second
                        for (i in 1 until s.size) if (s[i].first >= now) {
                            val p = s[i - 1]
                            val q = s[i]
                            a = p.second + (q.second - p.second) * (now - p.first) / max(1.0, q.first - p.first)
                            break
                        }
                        val r = (hh * 0.08f).coerceIn(5.dp.toPx(), 11.dp.toPx())
                        drawCircle(if (a > 0) amber else white, r, Offset(x(now), y(a)))
                        drawCircle(if (a > 0) sunEdge else horizonInk, r, Offset(x(now), y(a)), style = Stroke(2.dp.toPx()))
                    }
                }
                Lines(texts, roomH - arcH - 2, palette, 17f, true)
            }
        }
    }
}

/**
 * Day and night along a bar: today from midnight to midnight, shaded by how light it is, with
 * the hours, a mark at the timeline's time, and what comes next.
 */
@Composable
internal fun DayNightTile(t: JSONObject, feed: DashFeed, palette: String, far: Boolean, labelAlign: String, border: Float, h: Float) {
    val context = LocalContext.current
    val density = LocalDensity.current
    val units = remember(feed.settings) { Units(feed.settings, context) }
    val zoneName = if (t.has("zone")) t.optString("zone") else "boat"
    val day = SunDay(feed, zoneName)
    val stretches = lightStretches(day.samples)
    fun time(unix: Double) = if (unix.isNaN()) "--" else units.clockIn(unix, day.shownZone)
    val next = day.sky?.optJSONArray("events").objects()
        .firstOrNull { (it.optString("kind") == "sunrise" || it.optString("kind") == "sunset") && it.optDouble("unix") > day.at }
    val nextText = next?.let { (if (it.optString("kind") == "sunrise") "Sunrise" else "Sunset") + " in " + hoursText(it.optDouble("unix") - day.at) } ?: ""
    val clock12 = units.clock(day.start.takeIf { it.isFinite() } ?: 0.0).let { it.contains("AM") || it.contains("PM") }
    val hourTexts = if (clock12) listOf("12 AM", "6 AM", "noon", "6 PM", "12 AM") else listOf("00", "06", "12", "18", "24")
    val lights = mapOf(
        "day" to tcIn(0xFF8FD0F8, palette, keep = true), "civil" to tcIn(0xFF3F86C6, palette, keep = true),
        "nautical" to tcIn(0xFF1F4B85, palette, keep = true), "night" to tcIn(0xFF0F2140, palette, keep = true),
    )
    val amber = tcIn(0xFFF59E0B, palette, keep = true)
    val ink = tcIn(0xFF1B1F24, palette)
    val muted = tcIn(0xFF5B6670, palette)
    val measurer = rememberTextMeasurer()
    Column(Modifier.fillMaxSize().padding((8 + border).dp)) {
        TileLabel(t.optString("label").ifEmpty { "Day and night" }, palette, far, labelAlign,
            if (far) (h * 0.14f).coerceIn(16f, 40f) else (h * 0.1f).coerceIn(13f, 20f))
        if (day.sky == null || stretches.isEmpty() || !(day.end > day.start)) {
            CenterNote(if (day.sky == null) "Waiting for the boat's position" else "Working out the day…", palette, h)
            return@Column
        }
        BoxWithConstraints(Modifier.fillMaxSize().padding(top = 2.dp)) {
            val nextH = if (nextText.isNotEmpty()) (h * 0.18f).coerceIn(16f, 34f) else 0f
            val barH = ((maxHeight.value - nextH - 6) * 0.42f).coerceIn(12f, 44f)
            val hoursH = (h * 0.09f).coerceIn(12f, 18f)
            val areaW = maxWidth.value
            val roomH = maxHeight.value
            Column {
                if (nextText.isNotEmpty()) Text(
                    nextText, Modifier.fillMaxWidth().height(nextH.dp), maxLines = 1, textAlign = TextAlign.Center, fontWeight = FontWeight.Bold, color = ink,
                    fontSize = with(density) { min(nextH * 0.8f, areaW / max(1f, nextText.length * 0.55f)).coerceAtLeast(11f).dp.toSp() },
                )
                Canvas(Modifier.fillMaxWidth().padding(top = 6.dp).height((barH + hoursH + 2).dp)) {
                    val w = size.width
                    val bh = barH.dp.toPx()
                    fun xAt(tt: Double) = ((tt - day.start) / (day.end - day.start) * w).toFloat()
                    val r = min(6.dp.toPx(), bh / 3)
                    // The bar's night, the stretches over it (clipped to its rounded ends).
                    val clip = Path().apply { addRoundRect(androidx.compose.ui.geometry.RoundRect(0f, 0f, w, bh, androidx.compose.ui.geometry.CornerRadius(r))) }
                    clipPath(clip) {
                        drawRect(lights.getValue("night"), Offset.Zero, Size(w, bh))
                        for ((light, from, to) in stretches) {
                            drawRect(lights[light] ?: lights.getValue("night"), Offset(xAt(from), 0f), Size(max(0f, xAt(to) - xAt(from)), bh))
                        }
                    }
                    // Now: a line across the bar.
                    if (day.at in day.start..day.end) {
                        val x = xAt(day.at)
                        drawLine(ink, Offset(x, -4.dp.toPx()), Offset(x, bh + 4.dp.toPx()), 4.dp.toPx(), cap = StrokeCap.Round)
                        drawLine(amber, Offset(x, -4.dp.toPx()), Offset(x, bh + 4.dp.toPx()), 3.dp.toPx(), cap = StrokeCap.Round)
                    }
                    // The hours under it; on a narrow bar, only 06, noon and 18.
                    val narrow = w / density.density < 70 * hourTexts.size
                    for ((i, s) in hourTexts.withIndex()) {
                        if (narrow && (i == 0 || i == 4)) continue
                        val lay = measurer.measure(s, TextStyle(fontSize = (hoursH * 0.85f).dp.toSp(), color = muted))
                        val at = i / 4f * w
                        val left = if (i == 0) 0f else if (i == 4) w - lay.size.width else at - lay.size.width / 2f
                        drawText(lay, topLeft = Offset(left, bh + 2.dp.toPx()))
                    }
                }
                Lines(
                    listOf("Sunrise " + time(day.event("sunrise")) + "  ·  Sunset " + time(day.event("sunset")), day.zoneText).filter { it.isNotEmpty() },
                    roomH - nextH - 6 - barH - hoursH - 4, palette, 16f, false,
                )
            }
        }
    }
}

/**
 * When the boat will be at the next route point, or at the end of the route (the tile's
 * choice): the time of day large, how long and how far under it. While following, at the boat's
 * speed; before setting off, the whole route at the cruising speed.
 */
@Composable
internal fun EtaTile(t: JSONObject, feed: DashFeed, palette: String, far: Boolean, labelAlign: String, valueAlign: String, border: Float, h: Float) {
    val context = LocalContext.current
    val density = LocalDensity.current
    val units = remember(feed.settings) { Units(feed.settings, context) }
    val r = feed.route
    val toEnd = t.optString("shape") != "next"
    val hasRoute = r.points.size >= 2
    val etaS = if (toEnd) r.num("final_eta_s") else r.num("next_eta_s")
    val distM = if (toEnd) r.num("remaining_m") else r.json.optJSONObject("to_next")?.optDouble("distance_m")?.takeIf { it.isFinite() }
    // Ticks so the time of day stays right between states.
    var nowS by remember { mutableLongStateOf(System.currentTimeMillis() / 1000) }
    LaunchedEffect(Unit) { while (true) { delay(10_000); nowS = System.currentTimeMillis() / 1000 } }
    val planS = r.num("plan_s")
    val planning = !r.following && toEnd && planS != null
    val has = hasRoute && ((r.following && etaS != null) || planning)
    val note = when {
        !hasRoute -> "No route on the chart"
        !r.following -> if (toEnd) "No cruising speed set" else "Follow the route to see when you'll be there"
        else -> "Waiting for the boat to move"
    }
    val timeText = when {
        planning -> units.duration(planS)
        has -> units.clock(nowS + etaS!!)
        else -> "--"
    }
    val lineText = when {
        planning -> "whole route, cruising speed"
        has -> "in " + units.duration(etaS) + (distM?.let { " · " + units.distance(it) } ?: "")
        else -> ""
    }
    val name = t.optString("label").ifEmpty { if (toEnd) "Arrival" else "Next route point" + if (r.following && r.next != null) " (${r.next + 1})" else "" }
    Column(Modifier.fillMaxSize().padding((8 + border).dp)) {
        TileLabel(name, palette, far, labelAlign, if (far) (h * 0.14f).coerceIn(16f, 40f) else (h * 0.1f).coerceIn(13f, 20f))
        if (!has) { CenterNote(note, palette, h); return@Column }
        BoxWithConstraints(Modifier.fillMaxSize()) {
            val lineSize = (h * 0.1f).coerceIn(12f, if (far) 26f else 18f)
            val bigH = maxHeight.value - lineSize * 2.6f
            val size = min(bigH / 1.2f, maxWidth.value / max(1f, timeText.length * 0.6f)).coerceAtLeast(10f)
            Column(Modifier.fillMaxSize()) {
                Box(Modifier.fillMaxWidth().weight(1f), contentAlignment = Alignment.Center) {
                    Text(
                        timeText, Modifier.fillMaxWidth(), maxLines = 1, fontWeight = FontWeight.Bold, color = tcIn(0xFF1B1F24, palette),
                        textAlign = when (valueAlign) { "left" -> TextAlign.Left; "right" -> TextAlign.Right; else -> TextAlign.Center },
                        fontSize = with(density) { size.dp.toSp() },
                    )
                }
                Text(
                    lineText, Modifier.fillMaxWidth(), maxLines = 2, overflow = TextOverflow.Ellipsis, textAlign = TextAlign.Center,
                    fontSize = with(density) { lineSize.dp.toSp() }, color = tcIn(0xFF5B6670, palette),
                )
            }
        }
    }
}

/** The route bar's Follow / Stop button as a tile of its own; grayed while there's no route. */
@Composable
internal fun FollowTile(feed: DashFeed, palette: String, editing: Boolean, border: Float, h: Float, onFollow: (Boolean) -> Unit) {
    val density = LocalDensity.current
    val hasRoute = feed.route.points.size >= 2
    val following = feed.route.following
    val color = when {
        !hasRoute -> tcIn(0xFFE3E8EC, palette)
        following -> tcIn(0xFFB42318, palette, keep = true)
        else -> tcIn(0xFF2563EB, palette, keep = true)
    }
    val text = if (!hasRoute) "No route" else if (following) "Stop" else "Follow route"
    BoxWithConstraints(Modifier.fillMaxSize().padding(((h * 0.12f).coerceIn(4f, 16f) + border).dp)) {
        val size = min(maxHeight.value * 0.42f, (maxWidth.value - 12) / max(1f, text.length * 0.6f)).coerceIn(12f, 40f)
        Box(
            Modifier.fillMaxSize().background(color, RoundedCornerShape(8.dp))
                .clickable(enabled = hasRoute && !editing) { onFollow(!following) },
            contentAlignment = Alignment.Center,
        ) {
            Text(
                text, maxLines = 1, fontWeight = FontWeight.Bold, fontSize = with(density) { size.dp.toSp() },
                color = if (hasRoute) tcIn(0xFFFFFFFF, palette, keep = true) else tcIn(0xFF8C96A0, palette),
            )
        }
    }
}

/**
 * The countdown timer: the time left large, a ring emptying, Start/Pause and Reset. One timer
 * for the boat (the core's state.timer): every timer tile and screen shows the same. At zero it
 * sounds with the alarms and the tile flashes red: "Time's up", with Silence.
 */
@Composable
internal fun TimerTile(
    t: JSONObject, timer: JSONObject?, palette: String, far: Boolean, labelAlign: String, editing: Boolean, border: Float, h: Float,
    send: (JSONObject) -> Unit,
) {
    val density = LocalDensity.current
    val running = timer?.optBoolean("running") == true
    val done = timer?.optBoolean("done") == true
    val silenced = timer?.optBoolean("silenced") == true
    val lengthS = timer?.optDouble("length_s")?.takeIf { it > 0 } ?: 300.0
    // Counted here between the core's states, from when it ends.
    var nowMs by remember { mutableLongStateOf(System.currentTimeMillis()) }
    LaunchedEffect(running) { while (running) { nowMs = System.currentTimeMillis(); delay(200) } }
    val endsUnix = timer?.optDouble("ends_unix") ?: Double.NaN
    val leftS = if (running && endsUnix.isFinite()) max(0.0, endsUnix - nowMs / 1000.0) else timer?.optDouble("left_s")?.takeIf { it.isFinite() } ?: lengthS
    // At zero, the tile flashes red until silenced.
    var flash by remember { mutableStateOf(false) }
    LaunchedEffect(done, silenced) { flash = false; while (done && !silenced) { delay(500); flash = !flash } }
    // The core keeps the timer in memory: after a restart, the tile's length again (while it's at
    // rest; a timer counting down isn't touched).
    val saved = t.optInt("seconds", 0)
    LaunchedEffect(saved, timer != null) {
        if (timer != null && saved > 0 && !running && !done && timer.optDouble("left_s") == timer.optDouble("length_s") && saved.toDouble() != timer.optDouble("length_s"))
            send(JSONObject().put("cmd", "timer_set").put("seconds", saved))
    }
    fun clockText(s: Double): String {
        val n = ceil(s).toInt()
        val hh = n / 3600
        val m = n % 3600 / 60
        val sec = n % 60
        return if (hh > 0) "$hh:${m.toString().padStart(2, '0')}:${sec.toString().padStart(2, '0')}" else "$m:${sec.toString().padStart(2, '0')}"
    }
    val red = tcIn(0xFFB42318, palette, keep = true)
    val orange = tcIn(0xFFEA580C, palette, keep = true)
    val ink = if (done && !silenced && flash) tcIn(0xFFFFFFFF, palette, keep = true) else tcIn(0xFF1B1F24, palette)
    val track = tcIn(0xFFD5DBE0, palette)
    val urgent = tcIn(0xFFD92D20, palette, keep = true)
    Box(Modifier.fillMaxSize().background(if (done && !silenced && flash) red else Color.Transparent)) {
        Column(Modifier.fillMaxSize().padding((8 + border).dp)) {
            TileLabel(
                if (done) "Time's up" else t.optString("label").ifEmpty { "Timer" }, palette, far, labelAlign,
                if (far) (h * 0.12f).coerceIn(16f, 40f) else (h * 0.09f).coerceIn(13f, 20f),
                color = if (done) (if (flash) tcIn(0xFFFFFFFF, palette, keep = true) else red) else null, bold = far || done,
            )
            val buttonH = (h * 0.18f).coerceIn(36f, 56f)
            BoxWithConstraints(Modifier.fillMaxWidth().weight(1f).padding(vertical = 4.dp), contentAlignment = Alignment.Center) {
                val d = max(10f, min(maxWidth.value, maxHeight.value))
                Box(Modifier.size(d.dp), contentAlignment = Alignment.Center) {
                    Canvas(Modifier.fillMaxSize()) {
                        val w = max(4.dp.toPx(), size.width * 0.06f)
                        val r = size.width / 2 - w / 2 - 1
                        val tl = Offset(size.width / 2 - r, size.height / 2 - r)
                        drawArc(track, 0f, 360f, false, tl, Size(2 * r, 2 * r), style = Stroke(w))
                        val f = (leftS / lengthS).coerceIn(0.0, 1.0).toFloat()
                        if (f > 0) drawArc(if (leftS <= 10) urgent else orange, -90f, 360f * min(0.999f, f), false, tl, Size(2 * r, 2 * r), style = Stroke(w, cap = StrokeCap.Round))
                    }
                    val text = clockText(leftS)
                    Text(
                        text, maxLines = 1, fontWeight = FontWeight.Bold, fontFamily = FontFamily.Monospace, color = ink,
                        fontSize = with(density) { min(d * 0.42f / 1.2f, d * 0.72f / max(1f, text.length * 0.62f)).coerceAtLeast(10f).dp.toSp() },
                    )
                }
            }
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally)) {
                @Composable
                fun Btn(text: String, filled: Boolean, cmd: String) {
                    Box(
                        Modifier.heightIn(min = buttonH.dp).widthIn(min = (buttonH * 2).dp)
                            .background(if (filled) orange else tcIn(0xFFFFFFFF, palette), RoundedCornerShape(8.dp))
                            .border(1.5.dp, if (filled) Color.Transparent else tcIn(0xFF1E2A33, palette), RoundedCornerShape(8.dp))
                            .clickable(enabled = !editing) { send(JSONObject().put("cmd", cmd)) }.padding(horizontal = 14.dp),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(
                            text, fontWeight = FontWeight.Bold, fontSize = with(density) { max(14f, buttonH * 0.4f).dp.toSp() },
                            color = if (filled) tcIn(0xFFFFFFFF, palette, keep = true) else tcIn(0xFF1B1F24, palette),
                        )
                    }
                }
                if (!(done && !silenced)) Btn(if (done) "Again" else if (running) "Pause" else "Start", true,
                    if (done) "timer_reset" else if (running) "timer_pause" else "timer_start")
                if (!running && !done && leftS < lengthS) Btn("Reset", false, "timer_reset")
                if (done && !silenced) Btn("Silence", true, "alarms_silence")
            }
        }
    }
}
