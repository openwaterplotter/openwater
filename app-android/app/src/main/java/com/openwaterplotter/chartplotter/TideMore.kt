package com.openwaterplotter.chartplotter

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableDoubleStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import org.json.JSONObject
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.util.Locale
import kotlin.math.abs
import kotlin.math.floor
import kotlin.math.max
import kotlin.math.min
import uniffi.chartcore_uniffi.geoBetween

// The other tide tiles, as the desktop's: Tide times (the next highs and lows,
// FR-ENV-001), Current (the tidal current at the place nearest the boat, FR-ENV-002) and Tide
// depth (the depth sounder's, moved by the tide when the timeline moves). Each asks the core as a
// view of its own; the answers come back in the state's chart_tide and current_views.

/**
 * Asks the core for a view's answer: at first, every minute, at once after a half-kilometre
 * move or when the timeline moves; closes the view when the tile goes. `ask` makes the command
 * for the boat and the timeline's offset. Its value: whether the core has had a few seconds to
 * answer (until then, no answer isn't "none near").
 */
@Composable
internal fun rememberViewAsk(view: String, feed: DashFeed, send: (JSONObject) -> Unit, ask: (Boat, Double) -> JSONObject): Boolean {
    val boat by rememberUpdatedState(feed.boat)
    val timeOffset by rememberUpdatedState(feed.timeOffset)
    val make by rememberUpdatedState(ask)
    var waited by remember { mutableStateOf(false) }
    LaunchedEffect(view, feed.boat != null) {
        delay(300)
        var askedAt: Boat? = null
        var askedMs = 0L
        var askedOffset = 0.0
        var firstMs = 0L
        while (true) {
            val b = boat
            val now = System.currentTimeMillis()
            if (b != null && (askedAt == null || now - askedMs >= 60_000 || geoBetween(askedAt.lat, askedAt.lon, b.lat, b.lon).metres > 500 || timeOffset != askedOffset)) {
                send(make(b, timeOffset).put("view", view))
                if (firstMs == 0L) firstMs = now
                askedAt = b
                askedMs = now
                askedOffset = timeOffset
            }
            if (firstMs > 0 && !waited && now - firstMs > 5_000) waited = true
            delay(250)
        }
    }
    DisposableEffect(view) { onDispose { send(JSONObject().put("cmd", "view_close").put("view", view)) } }
    return waited
}

@Composable
private fun TileName(text: String, palette: String, far: Boolean, labelAlign: String, size: Float) {
    val density = LocalDensity.current
    Text(
        text, Modifier.fillMaxWidth(), maxLines = 1, overflow = TextOverflow.Ellipsis,
        fontSize = with(density) { size.dp.toSp() }, fontWeight = if (far) FontWeight.Bold else FontWeight.Normal,
        color = if (far) tcIn(0xFF1B1F24, palette) else tcIn(0xFF5B6670, palette),
        textAlign = when (labelAlign) { "left" -> TextAlign.Left; "right" -> TextAlign.Right; else -> TextAlign.Center },
    )
}

@Composable
private fun Note(text: String, palette: String, h: Float) {
    val density = LocalDensity.current
    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
        Text(text, fontSize = with(density) { (h * 0.1f).coerceIn(13f, 20f).dp.toSp() }, color = tcIn(0xFF5B6670, palette), textAlign = TextAlign.Center)
    }
}

/**
 * The next highs and lows at the station nearest the boat, as many as fit, each with its day,
 * time and height; the next one in bold. From the timeline's time.
 */
@Composable
internal fun TideTimesTile(
    dashId: String, t: JSONObject, feed: DashFeed, send: (JSONObject) -> Unit, palette: String, far: Boolean, labelAlign: String,
    border: Float, h: Float,
) {
    val context = LocalContext.current
    val density = LocalDensity.current
    val units = remember(feed.settings) { Units(feed.settings, context) }
    val view = "tidetimes_${dashId}_${t.optString("id")}"
    val waited = rememberViewAsk(view, feed, send) { b, _ ->
        JSONObject().put("cmd", "tide_chart").put("lat", b.lat).put("lon", b.lon).put("detail", true).put("before_h", 0).put("after_h", 48)
    }
    val answer = feed.tides?.optJSONObject(view)
    val at = answer?.optDouble("at", 0.0) ?: 0.0
    val turns = answer?.optJSONArray("turns").objects().filter { it.optDouble("unix") >= at }
    fun c(day: Long) = tcIn(day, palette)
    Column(Modifier.fillMaxSize().padding((8 + border).dp)) {
        TileName(t.optString("label").ifEmpty { "Tide times" }, palette, far, labelAlign,
            if (far) (h * 0.12f).coerceIn(16f, 40f) else (h * 0.09f).coerceIn(13f, 20f))
        if (turns.isEmpty()) {
            Note(
                when {
                    feed.boat == null -> "Waiting for the boat's position"
                    answer == null -> if (waited) "No tide station near the boat" else ""
                    else -> "No highs or lows ahead"
                }, palette, h,
            )
            return@Column
        }
        BoxWithConstraints(Modifier.weight(1f).fillMaxWidth().padding(top = 4.dp)) {
            val areaW = maxWidth.value
            // A row's height: about 1 cm, at least 22 dp, as many as fit.
            val rowH = (maxHeight.value / max(1, min(turns.size, 6))).coerceIn(22f, if (far) 64f else 46f)
            val shown = max(1, floor(maxHeight.value / rowH).toInt())
            val size = max(12f, rowH * 0.5f)
            fun sp(x: Float) = with(density) { x.dp.toSp() }
            val day = DateTimeFormatter.ofPattern("EEE", Locale.US)
            Column {
                for ((i, turn) in turns.take(shown).withIndex()) {
                    val high = turn.optBoolean("high")
                    val ink = if (i == 0) c(0xFF1B1F24) else c(0xFF3D4650)
                    val bold = if (i == 0) FontWeight.Bold else FontWeight.Normal
                    Row(Modifier.fillMaxWidth().height(rowH.dp), verticalAlignment = Alignment.CenterVertically) {
                        Text(
                            if (high) "▲ High" else "▼ Low", Modifier.width((areaW * 0.22f).dp), maxLines = 1, overflow = TextOverflow.Ellipsis,
                            fontSize = sp(size * 0.8f), fontWeight = bold, color = if (high) ttIn(0xFF1D4ED8, palette) else c(0xFF5B6670),
                        )
                        val unix = turn.optDouble("unix")
                        Text(
                            day.format(Instant.ofEpochSecond(unix.toLong()).atZone(ZoneId.systemDefault())) + "  " + units.clock(unix),
                            Modifier.weight(1f).padding(end = 6.dp), maxLines = 1, overflow = TextOverflow.Ellipsis,
                            fontSize = sp(size), fontWeight = bold, color = ink,
                        )
                        Text(units.height(turn.optDouble("height_m")), fontSize = sp(size), fontWeight = bold, color = ink, maxLines = 1)
                    }
                }
            }
        }
        Text(
            answer!!.optString("station") + " · " + units.distance(answer.optDouble("distance_m")), Modifier.fillMaxWidth(),
            maxLines = 1, overflow = TextOverflow.Ellipsis, textAlign = TextAlign.Center,
            fontSize = with(density) { (h * 0.07f).coerceIn(11f, 15f).dp.toSp() }, color = c(0xFF5B6670),
        )
    }
}

/**
 * The tidal current at the place nearest the boat (within 10 nm): which way it runs (an arrow,
 * north up, and degrees), how fast, and what it does next. No flood or ebb words: the arrows
 * say it.
 */
@Composable
internal fun CurrentTile(
    dashId: String, t: JSONObject, feed: DashFeed, send: (JSONObject) -> Unit, palette: String, far: Boolean, labelAlign: String,
    border: Float, h: Float,
) {
    val context = LocalContext.current
    val density = LocalDensity.current
    val units = remember(feed.settings) { Units(feed.settings, context) }
    val view = "current_${dashId}_${t.optString("id")}"
    val waited = rememberViewAsk(view, feed, send) { b, offset ->
        // Its day around the timeline's time.
        val at = System.currentTimeMillis() / 1000.0 + offset
        JSONObject().put("cmd", "current_view").put("lat", b.lat).put("lon", b.lon).put("reach_m", 18520.0)
            .put("from", at - 3600).put("to", at + 26 * 3600)
    }
    val answer = feed.currents?.optJSONObject(view)
    val kn = answer?.optDouble("kn", Double.NaN) ?: Double.NaN
    fun c(day: Long) = tcIn(day, palette)
    Column(Modifier.fillMaxSize().padding((8 + border).dp)) {
        TileName(t.optString("label").ifEmpty { "Current" }, palette, far, labelAlign,
            if (far) (h * 0.14f).coerceIn(16f, 40f) else (h * 0.1f).coerceIn(13f, 20f))
        if (answer == null || kn.isNaN()) {
            Note(if (feed.boat == null) "Waiting for the boat's position" else if (waited) "No current station near the boat" else "", palette, h)
            return@Column
        }
        val slack = abs(kn) < answer.optDouble("slack_kn", 0.2).let { if (it.isNaN()) 0.2 else it }
        val toward = if (slack) Double.NaN else if (kn >= 0) answer.optDouble("flood_deg") else answer.optDouble("ebb_deg")
        val next = answer.optJSONObject("next")
        val nextText = when {
            next == null -> ""
            next.optString("kind") == "slack" -> "Slack at " + units.clock(next.optDouble("unix"))
            else -> "Strongest " + units.speed(abs(next.optDouble("kn"))) + " at " + units.clock(next.optDouble("unix"))
        }
        val place = answer.optString("name") + if (answer.optBoolean("estimated")) " · estimated" else ""
        BoxWithConstraints(Modifier.fillMaxSize().padding(top = 4.dp)) {
            val areaW = maxWidth.value
            val areaH = maxHeight.value
            val small = minOf(if (far) 24f else 17f, areaH * 0.12f).coerceAtLeast(11f)
            fun sp(x: Float) = with(density) { x.dp.toSp() }
            val arrow = max(16f, min(areaH - small * 2.8f, areaW * 0.4f))
            Row(verticalAlignment = Alignment.CenterVertically) {
                // The arrow, the way the water runs (north up); slack: a ring with a dot.
                val ring = c(0xFFD5DBE0)
                val dotColor = c(0xFF5B6670)
                val blue = ttIn(0xFF1D4ED8, palette)
                Canvas(Modifier.size(arrow.dp)) {
                    val w = size.width
                    drawCircle(ring, w / 2 - 2.dp.toPx(), style = Stroke(2.dp.toPx()))
                    if (toward.isNaN()) { drawCircle(dotColor, w * 0.08f); return@Canvas }
                    rotate(toward.toFloat()) {
                        drawPath(Path().apply {
                            moveTo(w / 2, w * 0.12f); lineTo(w * 0.72f, w * 0.5f); lineTo(w * 0.58f, w * 0.5f); lineTo(w * 0.58f, w * 0.86f)
                            lineTo(w * 0.42f, w * 0.86f); lineTo(w * 0.42f, w * 0.5f); lineTo(w * 0.28f, w * 0.5f); close()
                        }, blue)
                    }
                }
                Column(Modifier.padding(start = 10.dp)) {
                    val speed = if (slack) "Slack" else units.speed(abs(kn))
                    val room = areaW - arrow - 10
                    Text(
                        speed, maxLines = 1, fontWeight = FontWeight.Bold, color = c(0xFF1B1F24),
                        fontSize = sp(min(arrow * 0.6f / 1.2f, room / max(1f, speed.length * 0.6f)).coerceAtLeast(10f)),
                    )
                    if (!toward.isNaN()) Text("toward " + units.bearing(toward), maxLines = 1, fontSize = sp(small), color = c(0xFF5B6670))
                }
            }
            Column(Modifier.align(Alignment.BottomStart).fillMaxWidth()) {
                Text(nextText, maxLines = 1, overflow = TextOverflow.Ellipsis, fontSize = sp(small * 1.05f), fontWeight = FontWeight.Bold, color = c(0xFF1B1F24))
                Text(place, maxLines = 1, overflow = TextOverflow.Ellipsis, fontSize = sp(small * 0.85f), color = c(0xFF5B6670))
            }
        }
    }
}

/**
 * The depth with the tide: the depth sounder's, as measured, until the
 * timeline moves; then that depth changed by how much the tide will have risen or fallen since
 * now (the nearest station's prediction), so the depth then. Drawn as a number tile.
 */
@Composable
internal fun tideDepthValue(dashId: String, t: JSONObject, feed: DashFeed, send: (JSONObject) -> Unit, values: Map<String, JSONObject>): Pair<JSONObject?, Double?> {
    val view = "tidedepth_${dashId}_${t.optString("id")}"
    rememberViewAsk(view, feed, send) { b, _ -> JSONObject().put("cmd", "tide_chart").put("lat", b.lat).put("lon", b.lon).put("detail", false) }
    val answer = feed.tides?.optJSONObject(view)
    // The sounder's depth (below the transducer, else the keel, else the surface).
    val measured = listOf("environment.depth.belowTransducer", "environment.depth.belowKeel", "environment.depth.belowSurface")
        .mapNotNull { values[it] }.firstOrNull { it.opt("value") is Number }
    val notNow = feed.timeOffset != 0.0
    // The tide and the depth when the timeline was last at now.
    var tideNow by remember { mutableDoubleStateOf(Double.NaN) }
    var depthNow by remember { mutableDoubleStateOf(Double.NaN) }
    if (!notNow) {
        answer?.optDouble("height_m")?.takeIf { it.isFinite() }?.let { if (it != tideNow) tideNow = it }
        (measured?.opt("value") as? Number)?.toDouble()?.let { if (it != depthNow) depthNow = it }
    }
    if (!notNow) return measured to null
    val then = answer?.optDouble("height_m") ?: Double.NaN
    val adjusted = if (answer != null && tideNow.isFinite() && depthNow.isFinite() && then.isFinite()) depthNow + then - tideNow else Double.NaN
    return (if (adjusted.isNaN()) null else JSONObject().put("kind", "depth").put("path", measured?.optString("path") ?: "environment.depth.belowTransducer")
        .put("value", adjusted).put("stale", false)) to answer?.optDouble("at")
}
