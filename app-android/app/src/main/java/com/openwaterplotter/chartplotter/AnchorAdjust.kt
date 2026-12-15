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
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.json.JSONObject
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.roundToLong
import kotlin.math.sin
import uniffi.chartcore_uniffi.geoMoved

// Moving the anchor after it's down (FR-NAV-011; the desktop's AnchorAdjust.qml and its dialog),
// as the captain on deck sees it: a little closer, farther, left or right. A round sight as seen
// from the deck: sky, water, a compass tape on the horizon, a crosshair where the anchor was
// thought to be and the anchor as moved so far; four buttons round it move it one step. Save
// sends `anchor_move` (its trail and watch carry on); Cancel or closing leaves it.

/**
 * The anchor being moved: where it is now and where it was, the line of sight (degrees true)
 * and the boat's position when the dialog opened.
 */
internal data class AnchorAdjusting(
    val lat: Double, val lon: Double, val fromLat: Double, val fromLon: Double, val sight: Double,
    val boatLat: Double, val boatLon: Double,
)

/** The dialog's starting point from the core's anchor and the boat; null when not anchored. */
internal fun anchorAdjustStart(alarm: JSONObject?, vessel: JSONObject?): AnchorAdjusting? {
    val a = alarm?.optJSONObject("anchor") ?: return null
    val p = vessel?.optJSONObject("position")?.optJSONObject("value")
    val lat = a.optDouble("lat"); val lon = a.optDouble("lon")
    val boatLat = p?.optDouble("lat") ?: lat
    val boatLon = p?.optDouble("lon") ?: lon
    // Looking at the anchor; right over it (under 3 m, no direction to look in): along the compass
    // heading, else the course, else north.
    val dist = if (a.isNull("distance_m")) Double.NaN else a.optDouble("distance_m")
    val far = p != null && dist.isFinite() && dist >= 3 && !a.isNull("bearing_deg")
    val o = vessel?.optJSONObject("orientation")
    val deg = o?.optDouble("deg") ?: Double.NaN
    val look = if (far) a.optDouble("bearing_deg") else if (!o?.optString("source").isNullOrEmpty() && deg.isFinite()) deg else 0.0
    return AnchorAdjusting(lat, lon, lat, lon, look, boatLat, boatLon)
}

private const val EarthM = 6371008.8 * PI / 180

/** Moved `metres` towards `direction` from the sight. */
private fun AnchorAdjusting.nudged(direction: Double, metres: Double): AnchorAdjusting {
    val p = geoMoved(lat, lon, sight + direction, metres)
    return copy(lat = p.lat, lon = p.lon)
}

/** A position seen from the boat along the sight: [to the right, ahead] in metres. */
private fun AnchorAdjusting.seen(lat: Double, lon: Double): Pair<Double, Double> {
    val e = shortLon(lon - boatLon) * EarthM * cos(Math.toRadians(boatLat))
    val n = (lat - boatLat) * EarthM
    val b = Math.toRadians(sight)
    return (e * cos(b) - n * sin(b)) to (e * sin(b) + n * cos(b))
}

private val Ink get() = tc(0xFF1B1F24)
private val Soft get() = tc(0xFF5B6670)
private val Dark get() = tc(0xFF1E2A33)

/**
 * The dialog: the sight, how far the anchor is and how it's been moved, Save and Cancel. Lengths
 * in the unit heights are shown in (`heightFactor` from metres, the core's unit line): feet in
 * steps of 5, or metres in steps of 1.
 */
@Composable
internal fun AnchorAdjustDialog(
    adjusting: AnchorAdjusting, heightFactor: Double, onChange: (AnchorAdjusting) -> Unit, onSave: () -> Unit, onCancel: () -> Unit,
) {
    val feet = heightFactor != 1.0
    val factor = heightFactor
    val symbol = if (feet) "ft" else "m"
    val step = if (feet) 5 / heightFactor else 1.0
    fun length(m: Double) = "${(abs(m) * factor).roundToLong()} $symbol"
    val now = adjusting.seen(adjusting.lat, adjusting.lon)
    val from = adjusting.seen(adjusting.fromLat, adjusting.fromLon)
    val along = now.second - from.second
    val across = now.first - from.first
    val moved = buildList {
        if ((abs(along) * factor).roundToLong() > 0) add(length(along) + if (along > 0) " farther" else " closer")
        if ((abs(across) * factor).roundToLong() > 0) add(length(across) + if (across > 0) " right" else " left")
    }.let { if (it.isEmpty()) "Not moved" else it.joinToString(" and ") + " of where it was" }
    DashDialog("Adjust anchor coordinates") {
        BoxWithConstraints(Modifier.fillMaxWidth()) {
            val w = maxWidth
            AnchorSight(adjusting.sight, now, from, Modifier.fillMaxWidth().height(min(w.value, 360f).dp)) {
                onChange(adjusting.nudged(it, step))
            }
        }
        Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
            Text(length(hypot(now.first, now.second)) + " from the boat", fontSize = 20.sp, fontWeight = FontWeight.Bold, color = Ink)
            Text(moved, fontSize = 15.sp, color = Soft, textAlign = TextAlign.Center)
            Text(coordText(adjusting.lat, true) + "   " + coordText(adjusting.lon, false), fontSize = 15.sp, color = Soft, textAlign = TextAlign.Center)
        }
        Text(
            "Each tap adjusts the coordinates by " + (if (feet) "5 ft" else "1 m") + ".",
            Modifier.fillMaxWidth(), fontSize = 15.sp, color = Soft, textAlign = TextAlign.Center,
        )
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            BarButton("Save", Dark, tc(0xFFFFFFFF), onSave)
            BarButton("Cancel", null, Ink, onCancel, bold = false)
        }
    }
}

/**
 * The sight between four buttons: Farther above, Closer below, Left and Right at the sides
 * (`onNudge` with the direction from the line of sight: 0, 180, 270, 90).
 */
@Composable
private fun AnchorSight(
    bearing: Double, at: Pair<Double, Double>, from: Pair<Double, Double>, modifier: Modifier, onNudge: (Double) -> Unit,
) {
    val button = 52.dp
    // The room a label takes, for the sight's size; the labels themselves as tall as their text
    // (the phone's text size can be larger).
    val label = 26.dp
    BoxWithConstraints(modifier) {
        val scopeSize = min(maxWidth.value - 2 * (button.value + 8), maxHeight.value - 2 * (button.value + label.value + 4)).coerceAtLeast(80f).dp
        Box(Modifier.align(Alignment.Center).size(scopeSize)) { SightPicture(bearing, at.first - from.first, max(1.0, at.second), max(1.0, from.second)) }
        for ((dir, text) in listOf(0.0 to "Farther", 90.0 to "Right", 180.0 to "Closer", 270.0 to "Left")) {
            val align = when (dir) { 0.0 -> Alignment.TopCenter; 180.0 -> Alignment.BottomCenter; 90.0 -> Alignment.CenterEnd; else -> Alignment.CenterStart }
            val side = dir == 90.0 || dir == 270.0
            // The side buttons sit just outside the sight, not at the dialog's edges.
            val gap = ((maxWidth - scopeSize) / 2 - button - 8.dp).coerceAtLeast(0.dp)
            Column(
                Modifier.align(align).offset(x = if (!side) 0.dp else if (dir == 90.0) -gap else gap)
                    .clickable { onNudge(dir) },
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                if (dir != 180.0) Text(text, fontSize = 13.sp, color = Soft, maxLines = 1)
                Box(
                    Modifier.size(button).background(tc(0xFFF1F4F6), CircleShape).border(1.dp, tc(0xFF8C96A0), CircleShape),
                    contentAlignment = Alignment.Center,
                ) {
                    val ink = Ink
                    Canvas(Modifier.size(button).rotate(dir.toFloat())) {
                        val d = density
                        val c = center
                        val p = Path().apply {
                            moveTo(c.x - 9 * d, c.y + 5 * d); lineTo(c.x, c.y - 5 * d); lineTo(c.x + 9 * d, c.y + 5 * d)
                        }
                        drawPath(p, ink, style = Stroke(3 * d, cap = StrokeCap.Round, join = StrokeJoin.Round))
                    }
                }
                if (dir == 180.0) Text(text, fontSize = 13.sp, color = Soft, maxLines = 1)
            }
        }
    }
}

/**
 * The view from the deck: sky, water, the compass tape, the crosshair where the anchor was and
 * the anchor as moved (across by how far left or right, up towards the horizon and smaller as it
 * goes farther).
 */
@Composable
private fun SightPicture(bearing: Double, lateral: Double, ahead: Double, aheadFrom: Double) {
    val measurer = rememberTextMeasurer()
    val sky = tc(0xFFDCE8F3); val waterTop = tc(0xFF9DBAD4); val waterLow = tc(0xFF5F8DB5)
    val horizonInk = tc(0xFF41607C); val ink = Ink; val white = tc(0xFFFFFFFF); val rim = Dark
    Canvas(Modifier.fillMaxSize()) {
        val d = density
        val r = size.width / 2
        val cx = r; val cy = r
        val horizon = size.height * 0.36f
        val circle = Path().apply { addOval(androidx.compose.ui.geometry.Rect(Offset(cx, cy), r - d)) }
        clipPath(circle) {
            drawRect(sky, size = Size(size.width, horizon))
            drawRect(
                Brush.verticalGradient(listOf(waterTop, waterLow), startY = horizon, endY = size.height),
                Offset(0f, horizon), Size(size.width, size.height - horizon),
            )
            drawLine(horizonInk, Offset(0f, horizon), Offset(size.width, horizon), 1.5f * d)
            // The compass tape: 60 degrees across.
            val half = 30
            val rb = bearing.roundToLong().toInt()
            for (k in -half..half) {
                val b = ((rb + k) % 360 + 360) % 360
                if (b % 5 != 0) continue
                val x = (cx + (k + rb - bearing) / half * r * 0.92).toFloat()
                val big = b % 10 == 0
                drawLine(ink, Offset(x, horizon), Offset(x, horizon - (if (big) 9 else 5) * d), (if (b % 90 == 0) 2f else 1f) * d)
                val letter = mapOf(0 to "N", 90 to "E", 180 to "S", 270 to "W")[b]
                if ((letter != null || b % 30 == 0) && abs(x - cx) < r * 0.78f) {
                    val t = measurer.measure(
                        letter ?: b.toString(),
                        TextStyle(color = ink, fontSize = (if (letter != null) 15 else 12).sp, fontWeight = if (letter != null) FontWeight.Bold else FontWeight.Normal),
                    )
                    drawText(t, topLeft = Offset(x - t.size.width / 2f, horizon - 11 * d - t.size.height))
                }
            }
            // The crosshair where the anchor was.
            val baseY = size.height * 0.66f
            val dash = PathEffect.dashPathEffect(floatArrayOf(4 * d, 4 * d))
            drawLine(white, Offset(cx, horizon + 4 * d), Offset(cx, size.height), d, pathEffect = dash, alpha = 0.75f)
            drawLine(white, Offset(cx - 22 * d, baseY), Offset(cx + 22 * d, baseY), d, pathEffect = dash, alpha = 0.75f)
            // The anchor as moved: the view as wide as twice the move across (at least 8 m either
            // side), and sized by how near it is.
            val span = max(8.0, abs(lateral) * 1.3)
            val near = (aheadFrom / ahead).coerceIn(0.5, 2.0).toFloat()
            val x = (cx + lateral / span * r * 0.8).toFloat()
            val y = horizon + (baseY - horizon) * near.toDouble().pow(0.8).toFloat()
            drawOval(white, Offset(x - 20 * near * d, y + 8 * near * d), Size(40 * near * d, 10 * near * d), style = Stroke(1.5f * d))
            translate(x, y) {
                scale(1.4f * near, 1.4f * near, Offset.Zero) {
                    val st = Stroke(2.2f * d, cap = StrokeCap.Round)
                    drawCircle(ink, 2.6f * d, Offset(0f, -8f * d), style = st)
                    drawLine(ink, Offset(0f, -5.4f * d), Offset(0f, 11f * d), 2.2f * d, StrokeCap.Round)
                    drawLine(ink, Offset(-5f * d, -2f * d), Offset(5f * d, -2f * d), 2.2f * d, StrokeCap.Round)
                    drawArc(ink, 36f, 108f, false, Offset(-9f * d, -7f * d), Size(18f * d, 18f * d), style = st)
                    drawLine(ink, Offset(-9f * d, 3f * d), Offset(-7.3f * d, 6.8f * d), 2.2f * d, StrokeCap.Round)
                    drawLine(ink, Offset(9f * d, 3f * d), Offset(7.3f * d, 6.8f * d), 2.2f * d, StrokeCap.Round)
                }
            }
        }
        drawCircle(rim, r - 1.5f * d, Offset(cx, cy), style = Stroke(3 * d))
    }
}
