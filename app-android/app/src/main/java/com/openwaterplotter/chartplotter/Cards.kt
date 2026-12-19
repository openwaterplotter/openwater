package com.openwaterplotter.chartplotter

import androidx.compose.foundation.Canvas
import androidx.compose.material3.Icon
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.clip
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.heightIn
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.json.JSONObject
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.util.Locale
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.sin

// The tap card's boxes for what isn't charted (the desktop's, Main.qml): the boat, ships heard by
// AIS, the tidal current at a station, and the wind forecast at the spot. Each is a rounded box
// in the card, as the tide's is.

private val CardInk get() = tc(0xFF1B1F24)
private val CardSoft get() = tc(0xFF5B6670)
private val CardMid get() = tc(0xFF3D4650)
private val BoxBlue get() = tc(0xFFEEF3F8)
private val AlarmRed get() = tc(0xFFB42318)
private val CurrentInk get() = tt(0xFF1D4F91)

/** A value that's there (not missing, not JSON null). */
private fun JSONObject.num(key: String): Double? = (opt(key) as? Number)?.toDouble()
private fun JSONObject.text(key: String): String? = optString(key).takeIf { !isNull(key) && it.isNotEmpty() }

@Composable
private fun CardBox(color: Color = BoxBlue, content: @Composable () -> Unit) {
    Column(
        Modifier.fillMaxWidth().background(color, RoundedCornerShape(10.dp)).padding(12.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) { content() }
}

@Composable
private fun Title(text: String) =
    Text(text, fontSize = 18.sp, fontWeight = FontWeight.Bold, color = CardInk, lineHeight = 23.sp)

/** How long ago, from seconds: "40 s", "5 min", "1 h 05". */
private fun ago(s: Double, units: Units) = if (s < 60) "${s.toInt()} s" else units.duration(s)

/**
 * How old a forecast is: "40 minutes ago", "5 hours ago", "2 days ago" (the desktop's agoText).
 */
internal fun agoWords(unix: Double): String {
    val s = maxOf(0.0, System.currentTimeMillis() / 1000.0 - unix)
    fun n(v: Long, one: String) = "$v $one" + (if (v == 1L) "" else "s") + " ago"
    return when {
        s < 3600 -> n(maxOf(1, Math.round(s / 60)), "minute")
        s < 48 * 3600 -> n(Math.round(s / 3600), "hour")
        else -> n(Math.round(s / 86400), "day")
    }
}

// ---- The boat: where it is by its GPS, how it's moving, the GPS signal and
// where the position comes from (FR-GPS-010), and a marker dropped there. ----

@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun BoatBox(state: BoatState, units: Units, recording: Boolean, onRecord: () -> Unit, onDropMarker: () -> Unit) {
    CardBox {
        Title("Your boat")
        Text(positionText(state.lat, state.lon), fontSize = 15.sp, color = CardInk)
        if (!state.stale) {
            val speed = "Speed " + (state.sog?.let { units.speed(it) } ?: "—")
            val way = when (state.orientationSource) {
                "heading" -> "heading "
                "cog" -> "course "
                "last_cog" -> "last course "
                else -> null
            }
            Text(speed + (if (way != null && state.orientationDeg != null) ", " + way + units.bearing(state.orientationDeg) else ""),
                fontSize = 15.sp, color = CardInk)
        }
        Text(
            if (state.stale) "Position lost: this is the last one known."
            else "Position from " + (state.source ?: "—") + (if (state.weakFix) " (weak GPS signal)" else ""),
            fontSize = 15.sp, color = if (state.stale) AlarmRed else CardSoft,
        )
        state.signal?.let { SignalLine(it, state.satellites) }
        if (!state.stale) {
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                // As the tap card's: Marker with its pin.
                DrawerButton("Marker", ButtonLook.Plain, onDropMarker, icon = AppIcons.Pin)
                // A track from here on (FR-NAV-005), until Stop on its chip.
                if (!recording) DrawerButton("Record track", ButtonLook.Plain, onRecord)
            }
        }
    }
}

/** The GPS signal as bars and words, as the desktop's SignalBars. */
@Composable
private fun SignalLine(level: String, satellites: Int?) {
    val bars = when (level) { "good" -> 3; "fair" -> 2; "weak" -> 1; else -> 0 }
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Canvas(Modifier.size(width = 22.dp, height = 16.dp)) {
            val w = size.width / 3.6f
            for (i in 0 until 3) {
                val h = size.height * (i + 1) / 3f
                drawRect(
                    if (i < bars) CardInk else tc(0xFFC3CAD1),
                    Offset(i * w * 1.3f, size.height - h), Size(w, h),
                )
            }
        }
        val words = when (level) { "good" -> "Good GPS signal"; "fair" -> "Fair GPS signal"; "weak" -> "Weak GPS signal"; else -> "No GPS signal" }
        Text(words + (satellites?.let { ", $it satellites" } ?: ""), fontSize = 14.sp, color = CardSoft)
    }
}

/** What the boat card shows, from the state. */
internal data class BoatState(
    val lat: Double,
    val lon: Double,
    val stale: Boolean,
    val sog: Double?,
    val orientationDeg: Double?,
    val orientationSource: String?,
    val source: String?,
    val weakFix: Boolean,
    /** Moving, as the core decides (not a still GPS's jitter; FR-GPS-011). */
    val moving: Boolean,
    val signal: String?,
    val satellites: Int?,
)

internal fun boatState(state: JSONObject): BoatState? {
    val vessel = state.optJSONObject("vessel") ?: return null
    val pos = vessel.optJSONObject("position") ?: return null
    val at = pos.optJSONObject("value") ?: return null
    val o = vessel.optJSONObject("orientation")
    val sig = state.optJSONObject("position_signal")
    return BoatState(
        lat = at.optDouble("lat"),
        lon = at.optDouble("lon"),
        stale = pos.optBoolean("stale"),
        sog = vessel.optJSONObject("sog_knots")?.num("value"),
        orientationDeg = o?.num("deg"),
        orientationSource = o?.text("source"),
        source = state.text("position_source"),
        weakFix = vessel.optBoolean("weak_fix"),
        moving = vessel.optBoolean("moving"),
        signal = sig?.text("level"),
        satellites = sig?.num("satellites")?.toInt(),
    )
}

// ---- A ship (FR-DAT-010): what it is and what it's doing, how close it will
// pass and when (CPA, TCPA: the core works them out with both holding course and speed), then its
// motion, size and voyage. ----

@Composable
internal fun ShipBox(
    s: JSONObject,
    units: Units,
    alarmLimitM: Double,
    watching: Boolean? = null,
    onWatch: (Boolean) -> Unit = {},
    titled: Boolean = true,
) {
    val alarm = s.text("alarm") != null
    val beacon = s.text("beacon") != null
    val beaconTest = s.optBoolean("beacon_test")
    val aton = s.opt("aton") is Number
    val alarmIn = s.num("alarm_in_s")
    CardBox(if (alarm || (beacon && !beaconTest)) tc(0xFFFDECEA) else tc(0xFFEAF4EC)) {
        // A rescue beacon sends no name: titled by what it is. Beside it, Watch
        //: brackets on the chart, and a row above the card; not for an aid,
        // which stays put. In a watched row, which already names it, no title.
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Box(Modifier.weight(1f)) {
                if (titled) Title(s.text("name") ?: if (beacon) (s.text("kind") ?: "Rescue beacon") else if (aton) "Aid to navigation" else "Unknown ship")
            }
            if (watching != null && !aton) WatchBox(watching) { onWatch(!watching) }
        }
        val kind = if (beacon && s.text("name") == null) null else s.text("kind")
        listOfNotNull(kind, s.text("doing")).joinToString(" · ").takeIf { it.isNotEmpty() }?.let {
            Text(it, fontSize = 15.sp, color = CardSoft)
        }
        // Its last safety message (AIS type 14), as it sent it: "MOB ACTIVE".
        s.text("safety_text")?.let { t ->
            Text("Message: “$t”" + (s.num("safety_age_s")?.let { ", " + ago(it, units) + " ago" } ?: ""), fontSize = 15.sp, color = CardInk)
        }
        // Why it's red: passing inside the alarm's limits, or a rescue beacon (gray when tested).
        // The alarm's red and words as the alarm card's (Look.kt: readable at night too).
        if (alarm || beacon) {
            Text(
                when {
                    beaconTest -> "A rescue beacon being tested: it says nobody needs help, so its alarm doesn't sound."
                    beacon -> "A rescue beacon: someone may be in the water or in a life raft near it."
                    else -> "Passing closer than your alarm allows (Settings → Alarms)."
                },
                Modifier.fillMaxWidth().background(if (beaconTest) tk(0xFF475467) else LookRedFill, RoundedCornerShape(8.dp)).padding(10.dp),
                fontSize = 15.sp, fontWeight = FontWeight.Bold, color = LookAlarmInk,
            )
        } else if (alarmIn != null) {
            // Not alarming yet, but it will: outlined, not filled.
            Text(
                "If you both hold course and speed, it will pass within ${units.distance(alarmLimitM)} and the alarm will sound at ${units.clockIn(alarmIn)}.",
                Modifier.fillMaxWidth().background(tc(0xFFFFFFFF), RoundedCornerShape(8.dp))
                    .border(2.dp, AlarmRed, RoundedCornerShape(8.dp)).padding(10.dp),
                fontSize = 15.sp, fontWeight = FontWeight.Bold, color = AlarmRed,
            )
        }
        // From our boat: how far now, how close it will pass, and when.
        val distance = s.num("distance_m")
        if (distance != null) {
            val tiles = buildList {
                add(Triple(units.distance(distance), "away, " + (s.num("bearing_deg")?.let { units.bearing(it) } ?: ""), false))
                val cpa = s.num("cpa_m")
                if (cpa != null) {
                    add(Triple(units.distance(cpa), if (aton) "closest you pass" else "closest it comes", (alarm && !beacon) || alarmIn != null))
                    add(Triple(units.duration(s.num("tcpa_s")), "until then", false))
                } else if (!aton) add(Triple("—", "not getting closer", false))
            }
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                for ((big, small, warn) in tiles) {
                    Column(
                        Modifier.weight(1f).background(tc(0xFFFFFFFF), RoundedCornerShape(8.dp)).padding(vertical = 8.dp, horizontal = 4.dp),
                        horizontalAlignment = Alignment.CenterHorizontally,
                    ) {
                        Text(big, fontSize = 18.sp, fontWeight = FontWeight.Bold, color = if (warn) AlarmRed else CardInk, maxLines = 1)
                        Text(small, fontSize = 12.sp, color = CardSoft, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                }
            }
        } else {
            Text("How close it will pass shows once your boat's position is known.", fontSize = 14.sp, color = CardSoft)
        }
        // Its motion, size and voyage: what it sent.
        val motion = listOfNotNull(
            s.num("sog_knots")?.let { "Speed " + units.speed(it) },
            s.num("cog_deg")?.takeIf { !s.optBoolean("still") }?.let { "course " + units.bearing(it) },
            s.num("heading_deg")?.let { "heading " + units.bearing(it) },
        )
        if (motion.isNotEmpty()) Text(motion.joinToString(", "), fontSize = 15.sp, color = CardInk)
        val size = listOfNotNull(
            s.num("length_m")?.let { units.wholeHeight(it) + " long" },
            s.num("beam_m")?.let { units.wholeHeight(it) + " wide" },
            s.num("draft_m")?.let { "draws " + units.height(it) },
        )
        if (size.isNotEmpty()) Text(size.joinToString(", ").replaceFirstChar { it.uppercase() }, fontSize = 15.sp, color = CardInk)
        s.text("destination")?.let { Text("Going to $it", fontSize = 15.sp, color = CardInk) }
        val age = s.num("age_s") ?: 0.0
        Text(
            if (s.optBoolean("lost")) "Not heard for ${ago(age, units)}: it may have moved on from here." else "Heard ${ago(age, units)} ago",
            fontSize = 14.sp, color = if (s.optBoolean("lost")) AlarmRed else CardSoft,
        )
        // For calling it on the radio (DSC) or looking it up.
        Text(
            listOfNotNull("MMSI " + s.opt("mmsi"), s.text("call_sign")?.let { "call sign $it" }, s.text("class")?.let { "class $it AIS" }).joinToString(" · "),
            fontSize = 13.sp, color = CardSoft,
        )
    }
}

// ---- The wind forecast at the spot at the time shown (FR-ENV-003, ADR-0010 §6): the speed
// with its color on the map, the way it blows as an arrow, gusts. ----

@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun WindHereBox(w: JSONObject, units: Units, arrival: Double?) {
    CardBox {
        Text(
            "Wind forecast (" + (w.text("model") ?: "GFS") + (w.text("resolution")?.let { ", $it" } ?: "") + ")" +
                (arrival?.let { " on arrival, " + units.dayAndTime(it) } ?: ""),
            fontSize = 15.sp, color = CardMid,
        )
        val kn = w.optDouble("kn")
        val from = w.optDouble("from_deg")
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Box(
                Modifier.align(Alignment.CenterVertically).size(22.dp)
                    .background(windColor(WindBands[windBand(kn, units.windBandKn)]), RoundedCornerShape(4.dp))
                    .border(1.dp, tc(0x40000000), RoundedCornerShape(4.dp))
            )
            Text(units.speed(kn), Modifier.align(Alignment.CenterVertically), fontSize = 18.sp, fontWeight = FontWeight.Bold, color = CardInk)
            // Pointing where the wind goes (up is north), as the arrows on the map.
            Canvas(Modifier.align(Alignment.CenterVertically).size(22.dp)) {
                rotate(((from + 180) % 360).toFloat()) {
                    val u = size.width / 22f
                    drawLine(CardInk, Offset(11 * u, 21 * u), Offset(11 * u, 8 * u), 2.5f * u, StrokeCap.Round)
                    drawPath(Path().apply { moveTo(11 * u, 1 * u); lineTo(16.5f * u, 10 * u); lineTo(5.5f * u, 10 * u); close() }, CardInk)
                }
            }
            Text("from ${Math.round(from) % 360}° true", Modifier.align(Alignment.CenterVertically), fontSize = 18.sp, fontWeight = FontWeight.Bold, color = CardInk)
            w.num("gust_kn")?.takeIf { it > 0 }?.let {
                Text("gusts " + units.speed(it), Modifier.align(Alignment.CenterVertically), fontSize = 18.sp, fontWeight = FontWeight.Bold, color = CardInk)
            }
        }
        Text("NOAA forecast made " + agoWords(w.optDouble("made_unix")) + ".", fontSize = 13.sp, color = CardSoft)
    }
}

// ---- The tidal current at a station tapped (FR-ENV-002): its name, the
// speed now, and the day's current as a curve, flood above the line and ebb below, under a red
// line at the time shown. The words flood and ebb are not used. ----

@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun CurrentBox(c: JSONObject, units: Units, offset: Double, open: Boolean, onOpen: (Boolean) -> Unit, onScrub: (Double) -> Unit) {
    CardBox {
        // The headline is the current itself (the station's name says little):
        // "Current 0.4 kn, ↗ toward 204° T", or "Current: slack". A tap opens the graph, as the
        // tide's.
        Row(
            Modifier.fillMaxWidth()
                .clickable(onClickLabel = if (open) "Hide the current diagram" else "Show the current diagram", role = Role.Button) { onOpen(!open) },
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                val kn = c.num("kn")
                val slack = c.optDouble("slack_kn")
                val moving = kn != null && abs(kn) >= slack
                FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    val words = when {
                        kn == null -> "Current —"
                        !moving -> "Current: slack"
                        else -> "Current " + (if (c.optBoolean("estimated")) "about " else "") + units.speed(abs(kn)) + ","
                    }
                    Text(words, Modifier.align(Alignment.CenterVertically), fontSize = 18.sp, fontWeight = FontWeight.Bold, color = CardInk)
                    if (moving && kn != null) {
                        val toward = if (kn > 0) c.optDouble("flood_deg") else c.optDouble("ebb_deg")
                        // Pointing where the water goes (up is north), as the wind's.
                        Canvas(Modifier.align(Alignment.CenterVertically).size(22.dp)) {
                            rotate((toward % 360).toFloat()) {
                                val u = size.width / 22f
                                drawLine(CardInk, Offset(11 * u, 21 * u), Offset(11 * u, 8 * u), 2.5f * u, StrokeCap.Round)
                                drawPath(Path().apply { moveTo(11 * u, 1 * u); lineTo(16.5f * u, 10 * u); lineTo(5.5f * u, 10 * u); close() }, CardInk)
                            }
                        }
                        Text("toward " + units.bearing(toward), Modifier.align(Alignment.CenterVertically), fontSize = 18.sp, fontWeight = FontWeight.Bold, color = CardInk)
                    }
                }
                Text(
                    "Current station: " + c.optString("name") + ", " + (c.text("depth")?.let { "$it below the surface" } ?: "near the surface"),
                    fontSize = 14.sp, color = CardInk,
                )
                // The next turn: "Slack at 8:17 PM, in 1 h 02"; while already slack, when it turns
                // ("Slack" over "Slack in 1 h 02" would read as two things).
                c.optJSONObject("next")?.let { n ->
                    val when_ = " at " + units.dayAndTime(n.optDouble("unix")) + ", in " + units.duration(n.optDouble("unix") - c.optDouble("at"))
                    val what = if (n.optString("kind") == "slack") (if (moving) "Slack" else "Turns")
                        else "Strongest " + units.speed(abs(n.optDouble("kn")))
                    Text(what + when_, fontSize = 14.sp, color = CardMid)
                }
            }
            Icon(if (open) AppIcons.Up else AppIcons.Down, contentDescription = null, Modifier.size(24.dp), tint = CardSoft)
        }
        if (!open) return@CardBox
        // Dragged sideways, it moves the time shown, a day across its width.
        val scrub by rememberUpdatedState(onScrub)
        val now by rememberUpdatedState(offset)
        CurrentGraph(
            c, units,
            Modifier.fillMaxWidth().height(230.dp).clipToBounds().pointerInput(Unit) {
                var raw = 0.0
                detectHorizontalDragGestures(onDragStart = { raw = now }) { change, dx ->
                    change.consume()
                    raw = (raw - dx / size.width * 86400).coerceIn(0.0, 365 * 86400.0)
                    scrub(raw)
                }
            },
        )
        if (c.optBoolean("estimated")) {
            Text("NOAA gives only the times and strengths in the circles; the curve between them is a guess.", fontSize = 13.sp, color = CardMid)
        }
    }
}

/**
 * The day's current: a day across, the time shown in the middle, as the desktop's CurrentGraph.
 */
@Composable
private fun CurrentGraph(c: JSONObject, units: Units, modifier: Modifier) {
    val measurer = rememberTextMeasurer()
    val curve = c.optJSONArray("curve")
    val events = c.optJSONArray("events")
    Canvas(modifier) {
        val n = curve?.length() ?: 0
        if (n < 2) return@Canvas
        val pts = (0 until n).map { i -> curve!!.getJSONArray(i).let { it.getDouble(0) to it.getDouble(1) } }
        val centre = c.optDouble("at")
        val slack = c.optDouble("slack_kn")
        val estimated = c.optBoolean("estimated")
        val peak = maxOf(1.0, pts.maxOf { abs(it.second) })
        val w = size.width
        val h = size.height
        val top = 62.dp.toPx()
        val bottom = h - 62.dp.toPx()
        val zero = (top + bottom) / 2
        val half = (bottom - top) / 2
        fun x(u: Double) = (w / 2 + (u - centre) / 86400 * w).toFloat()
        fun y(k: Double) = (zero - k / peak * half).toFloat()
        val small = TextStyle(fontSize = 11.sp, color = CardSoft)
        val bold = TextStyle(fontSize = 11.sp, color = CardInk, fontWeight = FontWeight.Bold)
        fun text(s: String, at: Offset, style: TextStyle, center: Boolean = true) {
            val m = measurer.measure(s, style)
            val left = if (center) (at.x - m.size.width / 2f).coerceIn(0f, w - m.size.width) else at.x
            drawText(m, topLeft = Offset(left, at.y - m.size.height))
        }

        // Slack: the band along the zero line.
        drawRect(tc(0x295C6670), Offset(0f, y(slack)), Size(w, y(-slack) - y(slack)))
        // Flood above the line, ebb below: the same curve, shaded on each side.
        val area = Path().apply {
            moveTo(x(pts.first().first), zero)
            for ((u, k) in pts) lineTo(x(u), y(k))
            lineTo(x(pts.last().first), zero)
            close()
        }
        drawPath(area, CurrentInk.copy(alpha = 0.38f))
        drawLine(CardSoft, Offset(0f, zero), Offset(w, zero), 1.dp.toPx())
        val line = Path().apply { pts.forEachIndexed { i, (u, k) -> if (i == 0) moveTo(x(u), y(k)) else lineTo(x(u), y(k)) } }
        drawPath(
            line, CardInk,
            style = Stroke(2.dp.toPx(), pathEffect = if (estimated) PathEffect.dashPathEffect(floatArrayOf(12f, 10f)) else null),
        )

        // Which way the water runs on each side of the line: an arrow at its heading, up north.
        fun way(cx: Float, cy: Float, deg: Double) {
            val a = Math.toRadians(deg)
            val dx = sin(a).toFloat()
            val dy = -cos(a).toFloat()
            val r = 10.dp.toPx()
            val tip = Offset(cx + dx * r, cy + dy * r)
            drawLine(CardInk, Offset(cx - dx * r, cy - dy * r), Offset(tip.x - dx * 5, tip.y - dy * 5), 2.5f, StrokeCap.Round)
            val head = 8.dp.toPx()
            val side = 4.5f.dp.toPx()
            drawPath(Path().apply {
                moveTo(tip.x, tip.y)
                lineTo(tip.x - dx * head - dy * side, tip.y - dy * head + dx * side)
                lineTo(tip.x - dx * head + dy * side, tip.y - dy * head - dx * side)
                close()
            }, CardInk)
            text("Toward " + units.bearing(deg), Offset(cx + 16.dp.toPx(), cy + 7.dp.toPx()), bold, center = false)
        }
        way(14.dp.toPx(), 24.dp.toPx(), c.optDouble("flood_deg"))
        way(14.dp.toPx(), h - 22.dp.toPx(), c.optDouble("ebb_deg"))

        // The hours, every six; midnight says the day.
        val zone = ZoneId.systemDefault()
        val start = Instant.ofEpochSecond((centre - 43200).toLong()).atZone(zone).toLocalDate().atStartOfDay(zone)
        for (k in 0 until 8) {
            val at = start.plusHours(6L * k)
            val px = x(at.toEpochSecond().toDouble())
            if (px < 16 || px > w - 16) continue
            val label = if (at.hour == 0) at.format(DateTimeFormatter.ofPattern("EEE", Locale.US)) else units.hourMark(at.toEpochSecond().toDouble())
            text(label, Offset(px, h), small)
        }

        // Each strongest flow with its speed and time; slacks: their time on the line.
        var lastUp = -1000f
        var lastDown = -1000f
        var lastSlack = -1000f
        for (i in 0 until (events?.length() ?: 0)) {
            val e = events!!.getJSONObject(i)
            val u = e.optDouble("unix")
            val k = e.optDouble("kn")
            val px = x(u)
            if (px < -20 || px > w + 20) continue
            val lx = px.coerceIn(24.dp.toPx(), w - 24.dp.toPx())
            val isSlack = e.optString("kind") == "slack"
            if (estimated) {
                drawCircle(tc(0xFFFFFFFF), 4.5f.dp.toPx(), Offset(px, y(k)))
                drawCircle(if (isSlack) CardInk else CurrentInk, 4.5f.dp.toPx(), Offset(px, y(k)), style = Stroke(2.dp.toPx()))
            }
            if (isSlack) {
                if (px - lastSlack < 44.dp.toPx()) continue
                lastSlack = px
                text(units.clock(u), Offset(lx, zero - 3.dp.toPx()), small)
                continue
            }
            if (k > 0) { if (px - lastUp < 56.dp.toPx()) continue; lastUp = px }
            else { if (px - lastDown < 56.dp.toPx()) continue; lastDown = px }
            val py = y(k)
            if (k > 0) {
                text("%.1f kn".format(Locale.US, abs(k)), Offset(lx, py - 18.dp.toPx()), bold)
                text(units.clock(u), Offset(lx, py - 4.dp.toPx()), small)
            } else {
                text("%.1f kn".format(Locale.US, abs(k)), Offset(lx, py + 18.dp.toPx()), bold)
                text(units.clock(u), Offset(lx, py + 32.dp.toPx()), small)
            }
        }

        // The time shown: the line, the dot on the curve, and what time that is.
        val red = tc(0xFFE0201B)
        drawLine(red, Offset(w / 2, 16.dp.toPx()), Offset(w / 2, h - 18.dp.toPx()), 1.5f.dp.toPx())
        val next = pts.indexOfFirst { it.first >= centre }
        if (next > 0) {
            val (a0, a1) = pts[next - 1]
            val (b0, b1) = pts[next]
            val dot = a1 + (b1 - a1) * (centre - a0) / (b0 - a0)
            drawCircle(red, 5.dp.toPx(), Offset(w / 2, y(dot)))
        }
        text(units.dayAndTime(centre), Offset(w / 2, 14.dp.toPx()), TextStyle(fontSize = 12.sp, color = red, fontWeight = FontWeight.Bold, textAlign = TextAlign.Center))
    }
}

/** Watch, ticked or not: a filled box while watched. */
@Composable
private fun WatchBox(on: Boolean, onClick: () -> Unit) {
    Row(
        Modifier.clip(RoundedCornerShape(8.dp)).background(if (on) tc(0xFF1E2A33) else tc(0xFFFFFFFF))
            .border(if (on) 0.dp else 1.5.dp, tc(0xFF8C96A0), RoundedCornerShape(8.dp))
            .clickable(onClick = onClick).heightIn(min = 44.dp).padding(horizontal = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Box(
            Modifier.size(18.dp).border(2.dp, if (on) tc(0xFFFFFFFF) else tc(0xFF5B6670), RoundedCornerShape(4.dp)),
            contentAlignment = Alignment.Center,
        ) { if (on) Text("✓", fontSize = 13.sp, fontWeight = FontWeight.Bold, color = tc(0xFFFFFFFF)) }
        Text("Watch", fontSize = 15.sp, fontWeight = FontWeight.Bold, color = if (on) tc(0xFFFFFFFF) else CardInk)
    }
}
