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
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import org.json.JSONObject
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min

// The anchor alarm tile (FR-NAV-011, docs/10 §10.12), as the desktop's AnchorTile.qml: a circle
// round the anchor as wide as the alarm distance, the boat in it as the chart's red arrow, and its
// trail since the anchor went down. Not anchored, its buttons drop the anchor where the boat is or
// at a typed position; anchored, it watches, and turns red when the boat drags past the circle.
// The core keeps the anchor and decides the alarm (anchor.rs); this only draws it. The chart
// behind the circle is the tile's choice (off by default: a second map to draw).

/** Metres east and north of the anchor to a point, flat-earth (exact enough over an anchorage). */
private fun anchorOffset(aLat: Double, aLon: Double, lat: Double, lon: Double): Pair<Double, Double> {
    val r = 6371008.8 * PI / 180
    return shortLon(lon - aLon) * r * cos(Math.toRadians(aLat)) to (lat - aLat) * r
}

/**
 * A difference of longitudes the short way round, in -180..180: an anchorage on the 180°
 * meridian draws too.
 */
internal fun shortLon(d: Double): Double = ((d % 360) + 540) % 360 - 180

@Composable
internal fun AnchorTile(
    key: String, tile: JSONObject, feed: DashFeed, palette: String, labelAlign: String, editing: Boolean,
    width: Float, height: Float,
    onDropHere: () -> Unit, onTypePosition: () -> Unit, onRaise: () -> Unit, onAdjust: () -> Unit,
) {
    fun c(day: Long) = tcIn(day, palette)
    val red = tk(0xFFD92D20)
    val anchor = feed.alarm?.optJSONObject("anchor")
    val anchored = anchor != null
    val why = anchor?.optString("alarm")?.takeIf { !anchor.isNull("alarm") } ?: ""
    val danger = why.isNotEmpty()
    val radiusM = if (anchored) anchor!!.optDouble("radius_m", 30.0) else feed.settings.settingNumber("anchor.radius")
    // Lengths in the unit heights are shown in, whole; the alarm distance as it's set.
    val context = LocalContext.current
    val units = remember(feed.settings) { Units(feed.settings, context) }
    fun lengthText(m: Double) = units.wholeHeight(m)
    fun radiusText(m: Double) = units.limitHeight(m)

    val pos = feed.vessel?.optJSONObject("position")
    val at = pos?.optJSONObject("value")
    val hasPosition = at != null
    val stale = pos?.optBoolean("stale") == true
    val lat = at?.optDouble("lat") ?: Double.NaN
    val lon = at?.optDouble("lon") ?: Double.NaN
    val orientation = feed.vessel?.optJSONObject("orientation")
    val source = orientation?.optString("source") ?: ""
    val deg = orientation?.optDouble("deg") ?: Double.NaN
    // The bow: the compass heading, else towards the anchor, else (not anchored) the course.
    val bow = when {
        source == "heading" && deg.isFinite() -> deg
        anchored && anchor!!.has("bearing_deg") && !anchor.isNull("bearing_deg") -> anchor.optDouble("bearing_deg")
        source.isNotEmpty() && deg.isFinite() -> deg
        else -> 0.0
    }
    // From a compass, the anchor or a current course; otherwise a guess, shown faded as on the
    // chart, so the boat has one symbol everywhere.
    val bowKnown = (source == "heading" && deg.isFinite()) ||
        (anchored && anchor!!.has("bearing_deg") && !anchor.isNull("bearing_deg")) ||
        (source.isNotEmpty() && deg.isFinite() && orientation?.optBoolean("uncertain") != true)
    // The picture's middle: the anchor; the boat before it's dropped.
    val centreLat = if (anchored) anchor!!.optDouble("lat") else lat
    val centreLon = if (anchored) anchor!!.optDouble("lon") else lon
    val boatAt = if (hasPosition && centreLat.isFinite()) anchorOffset(centreLat, centreLon, lat, lon) else null
    // Without a position: no boat, no trail.
    val trailAt = if (anchored && hasPosition) anchor!!.optJSONArray("trail").let { t ->
        (0 until (t?.length() ?: 0)).mapNotNull { i -> t!!.optJSONArray(i)?.let { p -> anchorOffset(centreLat, centreLon, p.optDouble(0), p.optDouble(1)) } }
    } else emptyList()
    var far = boatAt?.let { hypot(it.first, it.second) } ?: 0.0
    for (p in trailAt) far = max(far, hypot(p.first, p.second))
    // How many metres the picture's half shows: the circle with a margin, more when the boat or
    // its trail are outside it.
    val span = max(max(radiusM * 1.15, far * 1.1), 1.0)
    val showChart = tile.optBoolean("chart")
    val margin = 8f

    Column(
        Modifier.fillMaxSize().then(if (danger) Modifier.border(2.dp, red, RoundedCornerShape(10.dp)) else Modifier)
            .padding(margin.dp),
    ) {
        Text(
            tile.optString("label").ifEmpty { "Anchor alarm" }, Modifier.fillMaxWidth(),
            fontSize = (height * 0.06f).coerceIn(13f, 20f).dpSp(), color = c(0xFF5B6670), maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            textAlign = when (labelAlign) { "left" -> TextAlign.Left; "right" -> TextAlign.Right; else -> TextAlign.Center },
        )
        // ---- The picture ----
        BoxWithConstraints(Modifier.weight(1f).fillMaxWidth().padding(top = 2.dp, bottom = 4.dp)) {
            val pw = maxWidth.value
            val ph = maxHeight.value
            val scale = (max(1f, min(pw, ph) / 2 - 6) / span).toFloat()
            fun px(m: Pair<Double, Double>) = Offset((pw / 2 + m.first * scale).toFloat(), (ph / 2 - m.second * scale).toFloat())
            if (showChart && centreLat.isFinite()) {
                ChartTile("anchor/$key", tile, feed, BackdropView(centreLat, centreLon, 1.0 / scale))
            }
            // Over the chart, in its colors (it can be light in a dark tile).
            val ink = if (danger) red else if (showChart) tm(0xFF1D4ED8) else ttIn(0xFF1D4ED8, palette)
            val anchorInk = if (showChart) tm(0xFF1B1F24) else c(0xFF1B1F24)
            val trailEdge = tk(0xFF713F12)
            val trailInk = tk(0xFFFACC15)
            Canvas(Modifier.fillMaxSize()) {
                val d = density
                val mid = px(0.0 to 0.0) * d
                val r = (radiusM * scale).toFloat() * d
                // The circle: filled lightly, solid round a dropped anchor, dashed before; a little
                // stronger over the chart.
                drawCircle(ink, r, mid, alpha = if (showChart) 0.14f else 0.08f)
                drawCircle(
                    ink, r, mid,
                    style = Stroke(2 * d, pathEffect = if (anchored) null else PathEffect.dashPathEffect(floatArrayOf(6 * d, 5 * d))),
                )
                // The trail since the anchor went down: yellow on a dark edge, as the chart draws a track.
                if (trailAt.size > 1) {
                    val path = Path()
                    trailAt.forEachIndexed { i, p -> val q = px(p) * d; if (i == 0) path.moveTo(q.x, q.y) else path.lineTo(q.x, q.y) }
                    boatAt?.let { b -> val q = px(b) * d; path.lineTo(q.x, q.y) }
                    drawPath(path, trailEdge, alpha = 0.7f, style = Stroke(4 * d, cap = StrokeCap.Round, join = StrokeJoin.Round))
                    drawPath(path, trailInk, style = Stroke(2.2f * d, cap = StrokeCap.Round, join = StrokeJoin.Round))
                }
                if (anchored) drawAnchor(mid, anchorInk, d)
            }
            // The anchor, to tap: a finger's width round it, to move it (the desktop's; locked).
            if (anchored && !editing) {
                val m = px(0.0 to 0.0)
                Box(Modifier.offset((m.x - 28).dp, (m.y - 28).dp).size(56.dp).clickable(onClick = onAdjust))
            }
            // The boat, as on the chart: the red arrow, gray when the position is old.
            boatAt?.let { b ->
                val q = px(b)
                val boatInk = if (stale) tk(0xFF8A8F98) else tk(0xFFE0201B)
                val edge = tk(0xFFFFFFFF)
                Canvas(Modifier.offset((q.x - 14).dp, (q.y - 14).dp).size(28.dp).rotate(bow.toFloat())) {
                    val s = size.width / 64f
                    val arrow = Path().apply {
                        moveTo(32 * s, 4 * s); lineTo(54 * s, 58 * s); lineTo(32 * s, 46 * s); lineTo(10 * s, 58 * s); close()
                    }
                    val alpha = if (bowKnown) 1f else 0.55f
                    drawPath(arrow, boatInk, alpha = alpha)
                    drawPath(arrow, edge, alpha = alpha, style = Stroke(2.5f * s, join = StrokeJoin.Round))
                }
            }
        }
        // ---- What's happening, in words: how far, or what's wrong ----
        val distance = anchor?.optDouble("distance_m")?.takeIf { it.isFinite() }
        Text(
            when {
                why == "dragging" -> "Dragging: " + lengthText(distance ?: 0.0) + " from the anchor"
                why == "no_position" -> "No position: the anchor isn't being watched"
                anchored -> if (hasPosition && distance != null) lengthText(distance) + " from the anchor" else "Waiting for a position"
                else -> "Not anchored"
            },
            Modifier.fillMaxWidth(), textAlign = TextAlign.Center, maxLines = 2, overflow = TextOverflow.Ellipsis,
            fontSize = (height * 0.065f).coerceIn(14f, 22f).dpSp(), fontWeight = FontWeight.Bold,
            color = if (danger) red else c(0xFF1B1F24),
        )
        Text(
            (if (anchored && anchor!!.optBoolean("silenced")) "Silenced · " else "") + "Alarm beyond " + radiusText(radiusM),
            Modifier.fillMaxWidth(), textAlign = TextAlign.Center, maxLines = 1, overflow = TextOverflow.Ellipsis,
            fontSize = (height * 0.05f).coerceIn(12f, 16f).dpSp(), color = c(0xFF5B6670),
        )
        // ---- Its buttons (locked): drop here or at a typed position; raise ----
        Row(Modifier.fillMaxWidth().padding(top = 6.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            if (!anchored) {
                val can = hasPosition && !stale
                TileButton(if (can) "Drop anchor here" else "No position yet", filled = true, dim = !can, enabled = can && !editing, palette, Modifier.weight(1f), onDropHere)
                TileButton("Type position", filled = false, dim = false, enabled = !editing, palette, Modifier.weight(1f), onTypePosition)
            } else {
                TileButton("Raise anchor", filled = false, dim = false, enabled = !editing, palette, Modifier.weight(1f), onRaise)
            }
        }
    }
}

private operator fun Offset.times(k: Float) = Offset(x * k, y * k)

/**
 * An anchor: a ring, the shank, the stock across it, and the arms curving up to the flukes;
 * about 22 dp tall (the desktop's drawAnchor).
 */
private fun DrawScope.drawAnchor(at: Offset, ink: Color, d: Float) {
    translate(at.x, at.y) {
        val st = Stroke(2.2f * d, cap = StrokeCap.Round)
        drawCircle(ink, 2.6f * d, Offset(0f, -8f * d), style = st)
        drawLine(ink, Offset(0f, -5.4f * d), Offset(0f, 11f * d), 2.2f * d, StrokeCap.Round)
        drawLine(ink, Offset(-5f * d, -2f * d), Offset(5f * d, -2f * d), 2.2f * d, StrokeCap.Round)
        drawArc(ink, 36f, 108f, false, Offset(-9f * d, -7f * d), androidx.compose.ui.geometry.Size(18f * d, 18f * d), style = st)
        drawLine(ink, Offset(-9f * d, 3f * d), Offset(-7.3f * d, 6.8f * d), 2.2f * d, StrokeCap.Round)
        drawLine(ink, Offset(9f * d, 3f * d), Offset(7.3f * d, 6.8f * d), 2.2f * d, StrokeCap.Round)
    }
}

/**
 * A tile's button: filled or outlined; dimmed when it can't be used (no position); taking no tap
 * while editing (a tap then sets up the tile).
 */
@Composable
private fun TileButton(text: String, filled: Boolean, dim: Boolean, enabled: Boolean, palette: String, modifier: Modifier, onClick: () -> Unit) {
    val ink = tcIn(0xFF1E2A33, palette)
    Box(
        modifier.height(44.dp).graphicsLayer { alpha = if (dim) 0.5f else 1f }
            .background(if (filled) ink else Color.Transparent, RoundedCornerShape(8.dp))
            .then(if (filled) Modifier else Modifier.border(1.5.dp, ink, RoundedCornerShape(8.dp)))
            .then(if (enabled) Modifier.clickable(onClick = onClick) else Modifier),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text, Modifier.padding(horizontal = 6.dp), maxLines = 1, overflow = TextOverflow.Ellipsis,
            fontSize = 16f.dpSp(), fontWeight = FontWeight.Bold, color = if (filled) tcIn(0xFFFFFFFF, palette) else ink,
        )
    }
}

@Composable
private fun Float.dpSp() = with(LocalDensity.current) { this@dpSp.dp.toSp() }
