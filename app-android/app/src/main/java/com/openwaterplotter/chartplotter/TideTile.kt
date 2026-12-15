package com.openwaterplotter.chartplotter

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Arrangement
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
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.TextMeasurer
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import org.json.JSONObject
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.util.Locale
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import uniffi.chartcore_uniffi.geoBetween

// A tide tile (docs/10 §10.12; the desktop's TideTile.qml): the tide now at the tide station
// nearest the boat, predicted on this device (FR-ENV-001): its height, rising or falling, the next
// high or low and which station; as words and numbers, or with the curve. A curve tile wider than
// tall puts the numbers on the left and the curve from now on the right, reaching further ahead
// the wider it is (about 3 hours a centimetre, 6 to 72).
//
// Each tide tile asks the core as a view of its own ("tidetile_<dashboard>_<tile>"); the answer
// comes back in the state's chart_tide under that name.

@Composable
internal fun TideTile(
    dashId: String, tile: JSONObject, feed: DashFeed, send: (JSONObject) -> Unit, palette: String, far: Boolean,
    labelAlign: String, valueAlign: String, border: Float, width: Float, height: Float, dpPerMm: Float,
) {
    val context = LocalContext.current
    val density = LocalDensity.current
    fun c(day: Long) = tcIn(day, palette)
    val units = remember(feed.settings) { Units(feed.settings, context) }
    val view = "tidetile_${dashId}_${tile.optString("id")}"
    val answer = feed.tides?.optJSONObject(view)
    val curveShape = tile.optString("shape") == "curve"
    val wide = curveShape && width > height * 1.3f
    val margin = 8 + border

    // How far the curve reaches: 6 hours back to 12 ahead; a wide tile from now, as far ahead as
    // it is wide.
    val areaW = max(1f, width - 2 * margin)
    val numbersW = if (wide) (areaW * 0.34f).coerceIn(110f, 260f) else areaW
    val curveW = if (wide) areaW - numbersW - 12 else areaW
    val hoursBack = if (wide) 0.0 else 6.0
    val hoursAhead = if (wide) (curveW / dpPerMm / 10 * 3).roundToInt().coerceIn(6, 72).toDouble() else 12.0

    // Asked again every minute (the tide moves slowly, and the boat a minute on is near), and once
    // a tile being resized settles.
    val boat by rememberUpdatedState(feed.boat)
    val timeOffset by rememberUpdatedState(feed.timeOffset)
    var asked by remember { mutableStateOf(false) }
    val hasPos = feed.boat != null
    // Also at once when the boat has moved half a kilometre since (a station nearer now, or a move
    // across the water shouldn't wait the minute).
    LaunchedEffect(view, hasPos, hoursBack, hoursAhead) {
        delay(300)
        var askedAt: Boat? = null
        var askedMs = 0L
        var askedOffset = 0.0
        var firstMs = 0L
        while (true) {
            val b = boat
            val now = System.currentTimeMillis()
            // The timeline moved: asked at once (the core answers for the time shown).
            if (b != null && (askedAt == null || now - askedMs >= 60_000 || geoBetween(askedAt.lat, askedAt.lon, b.lat, b.lon).metres > 500 || timeOffset != askedOffset)) {
                send(
                    JSONObject().put("cmd", "tide_chart").put("view", view).put("lat", b.lat).put("lon", b.lon)
                        .put("detail", true).put("before_h", hoursBack).put("after_h", hoursAhead),
                )
                if (firstMs == 0L) firstMs = now
                askedAt = b
                askedMs = now
                askedOffset = timeOffset
            }
            // No answer yet isn't "no station" until the core has had a few seconds (its first
            // answer after a start takes a moment).
            if (firstMs > 0 && !asked && now - firstMs > 5_000) asked = true
            delay(250)
        }
    }
    DisposableEffect(view) { onDispose { send(JSONObject().put("cmd", "view_close").put("view", view)) } }

    val note = when {
        !hasPos -> "Waiting for the boat's position"
        answer == null -> if (asked) "No tide station near the boat" else ""
        else -> ""
    }
    val hasTrend = answer != null && answer.has("rising") && !answer.isNull("rising")
    val rising = answer?.optBoolean("rising") == true
    val heightText = answer?.let { units.height(it.optDouble("height_m")) } ?: ""
    val nextText = answer?.optJSONObject("next")?.let { n ->
        (if (n.optBoolean("high")) "High " else "Low ") + units.clock(n.optDouble("unix")) + " · " + units.height(n.optDouble("height_m"))
    } ?: ""
    val stationText = answer?.let { it.optString("station") + " · " + units.distance(it.optDouble("distance_m")) } ?: ""

    val align = when {
        wide -> TextAlign.Left
        valueAlign == "left" -> TextAlign.Left
        valueAlign == "right" -> TextAlign.Right
        else -> TextAlign.Center
    }
    val measurer = rememberTextMeasurer()
    Column(Modifier.fillMaxSize().padding(margin.dp)) {
        Text(
            tile.optString("label").ifEmpty { "Tide" }, Modifier.fillMaxWidth(), maxLines = 1, overflow = TextOverflow.Ellipsis,
            fontSize = with(density) { (if (far) (height * 0.12f).coerceIn(16f, 40f) else (height * 0.09f).coerceIn(13f, 20f)).dp.toSp() },
            fontWeight = if (far) FontWeight.Bold else FontWeight.Normal,
            color = if (far) c(0xFF1B1F24) else c(0xFF5B6670),
            textAlign = when (labelAlign) { "left" -> TextAlign.Left; "right" -> TextAlign.Right; else -> TextAlign.Center },
        )
        Spacer(Modifier.height(2.dp))
        BoxWithConstraints(Modifier.fillMaxSize()) {
            val areaH = maxHeight.value
            val small = minOf(if (far) 26f else 18f, areaH * (if (wide) 0.13f else 0.11f), numbersW * 0.08f).coerceAtLeast(11f)
            fun sp(dp: Float) = with(density) { dp.dp.toSp() }
            if (note.isNotEmpty() || answer == null) {
                Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                    Text(note, fontSize = sp(small), color = c(0xFF5B6670), textAlign = TextAlign.Center)
                }
                return@BoxWithConstraints
            }
            val bigH = areaH * (if (wide) 0.42f else if (curveShape) 0.3f else 0.45f)
            val curve = answer.optJSONArray("curve")?.let { a ->
                (0 until a.length()).mapNotNull { i -> a.optJSONArray(i)?.let { p -> p.optDouble(0) to p.optDouble(1) } }
            } ?: emptyList()
            val turns = answer.optJSONArray("turns")?.let { a -> (0 until a.length()).mapNotNull { a.optJSONObject(it) } } ?: emptyList()
            val at = answer.optDouble("at", 0.0)
            val curveColors = CurveColors(c(0xFFD5DBE0), c(0xFF5B6670), c(0xFFCFE3F0), c(0xFF0B6FA4), tcIn(0xFFEA580C, palette, keep = true))
            fun turnLabel(t: JSONObject) = (if (t.optBoolean("high")) "H " else "L ") + units.clock(t.optDouble("unix"))

            Row(Modifier.fillMaxSize()) {
                Column(Modifier.width(numbersW.dp).fillMaxHeight(), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    FitText(
                        heightText + if (hasTrend) (if (rising) " ↑" else " ↓") else "",
                        Modifier.fillMaxWidth().height(bigH.dp), measurer, align, c(0xFF1B1F24),
                    )
                    if (!curveShape || wide) {
                        Text(
                            if (hasTrend) (if (rising) "Rising" else "Falling") else "", Modifier.fillMaxWidth(),
                            fontSize = sp(small * 1.15f), fontWeight = FontWeight.Bold, color = c(0xFF0B6FA4), textAlign = align, maxLines = 1,
                        )
                    }
                    // A curve tile that isn't wide has its curve here, between the height and the words.
                    if (curveShape && !wide) {
                        Canvas(Modifier.fillMaxWidth().weight(1f)) {
                            tideCurve(measurer, curve, turns, at, small * 0.8f, curveColors, ::turnLabel, units::height)
                        }
                    }
                    Text(
                        nextText, Modifier.fillMaxWidth(), fontSize = sp(small), color = c(0xFF1B1F24), textAlign = align,
                        maxLines = if (wide) 2 else 1, overflow = TextOverflow.Ellipsis,
                    )
                    Text(
                        stationText, Modifier.fillMaxWidth(), fontSize = sp(small * 0.85f), color = c(0xFF5B6670), textAlign = align,
                        maxLines = if (wide) 2 else 1, overflow = TextOverflow.Ellipsis,
                    )
                }
                if (wide) {
                    Spacer(Modifier.width(12.dp))
                    Canvas(Modifier.weight(1f).fillMaxHeight()) {
                        tideCurve(measurer, curve, turns, at, small * 0.8f, curveColors, ::turnLabel, units::height)
                    }
                }
            }
        }
    }
}

/** One line of text as large as fits its box (the desktop's Text.Fit). */
@Composable
private fun FitText(text: String, modifier: Modifier, measurer: TextMeasurer, align: TextAlign, color: Color) {
    val density = LocalDensity.current
    BoxWithConstraints(modifier, contentAlignment = Alignment.Center) {
        val probe = with(density) { 100.dp.toSp() }
        val m = measurer.measure(text, TextStyle(fontSize = probe, fontWeight = FontWeight.Bold), maxLines = 1, softWrap = false)
        val wPx = with(density) { maxWidth.toPx() }
        val hPx = with(density) { maxHeight.toPx() }
        val scale = min(wPx / max(1, m.size.width), hPx / max(1, m.size.height)).coerceAtMost(0.8f)
        val size = with(density) { max(10f, 100f * scale).dp.toSp() }
        Text(text, Modifier.fillMaxWidth(), fontSize = size, fontWeight = FontWeight.Bold, color = color, textAlign = align, maxLines = 1, softWrap = false)
    }
}

private data class CurveColors(val line: Color, val muted: Color, val water: Color, val curve: Color, val now: Color)

private val dayFormat = DateTimeFormatter.ofPattern("EEE", Locale.US)

/**
 * The tide's curve: the water under it, midnights with the day's name, highs and lows with their
 * time and height, and now (a line and a dot).
 */
private fun DrawScope.tideCurve(
    measurer: TextMeasurer, pts: List<Pair<Double, Double>>, turns: List<JSONObject>, at: Double, fontDp: Float,
    col: CurveColors, turnLabel: (JSONObject) -> String, heightText: (Double) -> String,
) {
    val w = size.width
    val h = size.height
    if (pts.size < 2 || w < 4 || h < 4) return
    val t0 = pts.first().first
    val t1 = pts.last().first
    var lo = pts.minOf { it.second }
    var hi = pts.maxOf { it.second }
    val pad = max(0.1, (hi - lo) * 0.12)
    lo -= pad; hi += pad
    val font = fontDp * density
    val style = TextStyle(fontSize = (fontDp / fontScale).let { androidx.compose.ui.unit.TextUnit(it, androidx.compose.ui.unit.TextUnitType.Sp) }, color = col.muted)
    val zone = ZoneId.systemDefault()
    // A curve over a midnight has the day's name at the top, above the highs' times.
    val firstMidnight = Instant.ofEpochSecond(t0.toLong()).atZone(zone).toLocalDate().plusDays(1).atStartOfDay(zone).toEpochSecond().toDouble()
    val days = firstMidnight < t1
    // Room for two lines (time, height) over a high and under a low; a short curve has them on one.
    val lines = if (h < 9 * font) 1 else 2
    val top = (if (days) font + 4 else 0f) + lines * (font + 2) + 4
    val bottom = h - lines * (font + 2) - 6
    fun x(t: Double) = ((t - t0) / (t1 - t0) * w).toFloat()
    fun y(v: Double) = (bottom - (v - lo) / (hi - lo) * (bottom - top)).toFloat()
    // Text placed by its baseline, as a canvas does: "center" or "left" of x.
    fun text(s: String, x: Float, base: Float, centre: Boolean = true) {
        val m = measurer.measure(s, style)
        // Kept inside the curve's area (a 12-hour "L 8:26 AM" near the edge was cut).
        val left = (if (centre) x - m.size.width / 2f else x).coerceIn(0f, max(0f, w - m.size.width))
        drawText(m, topLeft = Offset(left, base - m.firstBaseline))
    }
    // Midnights, with the day starting there.
    var mid = firstMidnight
    while (mid < t1) {
        drawLine(col.line, Offset(x(mid), 0f), Offset(x(mid), h), 1f * density)
        text(dayFormat.format(Instant.ofEpochSecond(mid.toLong()).atZone(zone)), x(mid) + 4 * density, font, centre = false)
        mid = Instant.ofEpochSecond(mid.toLong()).atZone(zone).toLocalDate().plusDays(1).atStartOfDay(zone).toEpochSecond().toDouble()
    }
    // The water under the curve, then its line.
    val water = Path().apply {
        moveTo(0f, bottom)
        for (p in pts) lineTo(x(p.first), y(p.second))
        lineTo(w, bottom)
        close()
    }
    drawPath(water, col.water)
    val line = Path().apply { pts.forEachIndexed { i, p -> if (i == 0) moveTo(x(p.first), y(p.second)) else lineTo(x(p.first), y(p.second)) } }
    drawPath(line, col.curve, style = Stroke(2.5f * density))
    // Highs and lows: their time and height, above a high and under a low, the height nearest the curve.
    val edge = 26 * density
    for (t in turns) {
        val tu = t.optDouble("unix")
        if (tu < t0 || tu > t1) continue
        val high = t.optBoolean("high")
        val ty = y(t.optDouble("height_m"))
        val tx = x(tu).coerceIn(edge, max(edge, w - edge))
        val label = turnLabel(t)
        val ht = heightText(t.optDouble("height_m"))
        if (lines == 1) {
            text("$label · $ht", x(tu).coerceIn(44 * density, max(44 * density, w - 44 * density)), if (high) ty - 5 * density else ty + font + 3 * density)
        } else if (high) {
            text(label, tx, ty - 7 * density - font)
            text(ht, tx, ty - 5 * density)
        } else {
            text(ht, tx, ty + font + 3 * density)
            text(label, tx, ty + 2 * font + 5 * density)
        }
    }
    // Now: a line and a dot on the curve (the curve's start, on a wide tile).
    var now = pts.first().second
    for (p in pts) if (p.first <= at) now = p.second
    val nx = max(2 * density, x(at))
    drawLine(col.now, Offset(nx, top - font), Offset(nx, bottom), 2f * density)
    drawCircle(col.now, 5f * density, Offset(nx, y(now)))
}
