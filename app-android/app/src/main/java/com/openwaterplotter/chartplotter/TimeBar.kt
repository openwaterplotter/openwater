package com.openwaterplotter.chartplotter

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.material3.ripple
import androidx.compose.foundation.gestures.horizontalDrag
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableDoubleStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChange
import androidx.compose.ui.input.pointer.util.VelocityTracker
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.util.Locale
import kotlin.math.abs
import kotlin.math.ceil
import kotlin.math.floor
import kotlin.math.roundToInt

// The timeline (FR-UI-013; the desktop's TimeBar.qml): the time shown, then a
// strip of time that moves under a line pinned at its left. Drag it, or flick it and it carries on.
// Route points sit at the times the boat arrives at them, from a leave time moved by the grip on
// the first one; ships passing close have a mark at the time they're closest. Play runs the time
// on by itself. The app keeps the time (`offset`, seconds from now) and tells the core.
//
// The strip is one Canvas drawn from the state, with real composables on top only for what's
// tapped or dragged (route points, the grip, close passes, the buttons).

/** A ship passing close: when, and whether it alarms now or will. */
internal class Pass(val at: Double, val alarm: Boolean, val mmsi: Long)

private val Dark get() = tc(0xFF1B1F24)
private val Muted get() = tc(0xFF3D4650)
private val Tick get() = tc(0xFF8C96A0)
/** The route points' blue, as on the chart. */
private val StripBlue get() = tm(0xFF1D4ED8)

/** The bar's height (as the desktop's 84 px). */
internal val TimeBarHeight = 80.dp
private val TimeBarHeightNarrow = 128.dp

@Composable
internal fun TimeBar(
    offset: Double,
    fine: Boolean,
    units: Units,
    plan: JSONObject?,
    selectedWp: Int,
    passes: List<Pass>,
    windTimes: List<Double>,
    windAlong: JSONArray?,
    windBandKn: Double,
    playEnd: Double,
    onScrub: (Double) -> Unit,
    onSet: (Double) -> Unit,
    onFine: (Boolean) -> Unit,
    onPick: (Int) -> Unit,
    onPass: (Pass) -> Unit,
    onLeave: (Double) -> Unit,
    onPlanShift: (Double) -> Unit,
    onTouch: () -> Unit,
    onClose: () -> Unit,
    /** A dashboard's timeline tile: no close button, and it fills the tile. */
    closable: Boolean = true,
    /** How far back it may go, seconds (negative; 0: not before now). */
    earliest: Double = 0.0,
    inTile: Boolean = false,
) {
    val context = LocalContext.current
    val density = LocalDensity.current
    val scope = rememberCoroutineScope()
    val measurer = rememberTextMeasurer()
    // An hour the same length on every screen, about 2 cm; Fine: a minute as
    // long as an hour, ticks every 10 s.
    val pxPerMm = context.resources.displayMetrics.xdpi / 25.4f
    val pxPerHour = 20 * pxPerMm * (if (fine) 60 else 1)
    val tickS = if (fine) 60 else 3600
    val fingerSeconds = maxOf(10 * pxPerMm, with(density) { 36.dp.toPx() }) / pxPerHour * 3600
    val pinX = with(density) { 68.dp.toPx() }

    // The finger's time while it moves; the app's (in 5-minute steps) otherwise.
    var raw by remember { mutableDoubleStateOf(offset) }
    var scrubbing by remember { mutableStateOf(false) }
    var fling by remember { mutableStateOf<Job?>(null) }
    var tripShift by remember { mutableDoubleStateOf(0.0) }
    var gripping by remember { mutableStateOf(false) }
    val shown = if (scrubbing || gripping || fling?.isActive == true) raw else offset
    val nowS = System.currentTimeMillis() / 1000.0
    val at = nowS + shown
    fun xOf(unix: Double) = (pinX + (unix - at) / 3600 * pxPerHour).toFloat()

    val arrivals = plan?.optJSONArray("arrivals")
    val times = (0 until (arrivals?.length() ?: 0)).map { (arrivals!!.opt(it) as? Number)?.toDouble() }
    val firstPoint = times.indexOfFirst { it != null }
    // Route points a finger apart, the first and last always.
    val drawn = remember(times, fingerSeconds) {
        val out = BooleanArray(times.size)
        var kept = -1
        var last = -1
        times.forEachIndexed { i, a ->
            if (a == null) return@forEachIndexed
            last = i
            if (kept < 0 || a - times[kept]!! >= fingerSeconds) { out[i] = true; kept = i }
        }
        if (last >= 0 && !out[last]) { if (kept != firstPoint) out[kept] = false; out[last] = true }
        out
    }
    val leaveUnix = plan?.optDouble("leave_unix")?.takeIf { it.isFinite() }
    val known = times.filterNotNull()
    val routeSpan = if (known.isEmpty()) null else minOf(leaveUnix ?: known.first(), known.first()) to known.last()

    // ---- Play: an hour a second, or four with Faster; with Fine a minute. It
    // stops at the end of the wind forecast while the wind is shown, at the last route point when
    // started before it, or at the end; moving the time any other way stops it.
    var playing by remember { mutableStateOf(false) }
    var fast by remember { mutableStateOf(false) }
    val latestOffset by rememberUpdatedState(offset)
    fun play(faster: Boolean) {
        fast = faster
        var start = offset
        if (start >= playEnd - 60) { onSet(0.0); start = 0.0 }
        val arrive = known.maxOrNull()?.let { it - System.currentTimeMillis() / 1000.0 }
        val stop = if (arrive != null && start < arrive - 60) minOf(arrive, playEnd) else playEnd
        playing = true
        scope.launch {
            var playAt = start
            while (playing) {
                delay(100)
                if (abs(latestOffset - playAt) > 1) { playing = false; break }
                val next = latestOffset + (if (fast) 4 else 1) * (if (fine) 6 else 360)
                playAt = minOf(next, stop)
                onSet(playAt)
                if (next >= stop) playing = false
            }
        }
    }

    // The callbacks as they are now, for the gesture code (which keeps the first ones it saw).
    val scrub by rememberUpdatedState(onScrub)
    val touch by rememberUpdatedState(onTouch)
    val leave by rememberUpdatedState(onLeave)
    val shift by rememberUpdatedState(onPlanShift)
    fun moveStrip(px: Float) {
        raw = (raw - px / pxPerHour * 3600).coerceIn(minOf(0.0, earliest), 365 * 86400.0)
        scrub(raw)
    }

    // Its buttons: Fine, Now, Play (playing: faster and stop), close.
    val buttons: @Composable () -> Unit = {
        Row(verticalAlignment = Alignment.CenterVertically) {
            StripButton("Fine", fine) { onTouch(); onFine(!fine) }
            if (offset != 0.0 && !playing) StripButton("Now") { fling?.cancel(); playing = false; onSet(0.0) }
            if (!playing) StripButton("▶") { onTouch(); play(false) }
            else {
                StripButton(if (fast) "▶" else "▶▶") { play(!fast) }
                StripButton("■", filled = true) { playing = false }
            }
            if (closable) StripButton("✕") { fling?.cancel(); playing = false; onClose() }
        }
    }
    val shifted = offset != 0.0
    val shownAt = nowS + offset
    val dayWords = if (shifted) Instant.ofEpochSecond(shownAt.toLong()).atZone(ZoneId.systemDefault()).format(DateTimeFormatter.ofPattern("EEE d", Locale.US)) else "Now"
    val boxColor = if (shifted) tk(0xFF7A5C00) else tk(0xFF1E2A33)

    // The strip, with the buttons on it (`withButtons`) or not.
    val strip: @Composable (Modifier, Boolean) -> Unit = { mod, withButtons ->
                BoxWithConstraints(mod.clipToBounds().background(tc(0xFFEEF1F3))) {
                    val trackW = with(density) { maxWidth.toPx() }
                    val trackH = with(density) { maxHeight.toPx() }
                    // The strip: days, hours, the forecast's times, the wind along the route, now.
                    Canvas(
                        Modifier.fillMaxSize().pointerInput(fine) {
                            awaitEachGesture {
                                val down = awaitFirstDown()
                                fling?.cancel()
                                playing = false
                                touch()
                                raw = latestOffset
                                scrubbing = true
                                val tracker = VelocityTracker()
                                tracker.addPosition(down.uptimeMillis, down.position)
                                horizontalDrag(down.id) { change ->
                                    tracker.addPosition(change.uptimeMillis, change.position)
                                    moveStrip(change.positionChange().x)
                                    change.consume()
                                }
                                scrubbing = false
                                val speed = tracker.calculateVelocity().x
                                if (abs(speed) > 300) {
                                    fling = scope.launch {
                                        var v = speed
                                        while (abs(v) > 40) {
                                            delay(30)
                                            moveStrip(v * 0.03f)
                                            v *= 0.94f
                                        }
                                    }
                                }
                            }
                        }
                    ) {
                        clipRect {
                            // Days, every other a shade darker, each named while in view.
                            val zone = ZoneId.systemDefault()
                            var day = Instant.ofEpochSecond(at.toLong()).atZone(zone).toLocalDate().minusDays(1)
                            repeat(ceil(trackW / pxPerHour / 24).toInt() + 3) {
                                val start = day.atStartOfDay(zone).toEpochSecond().toDouble()
                                val end = day.plusDays(1).atStartOfDay(zone).toEpochSecond().toDouble()
                                val x0 = xOf(start)
                                val x1 = xOf(end)
                                if (x1 > 0 && x0 < trackW) {
                                    drawRect(if (day.dayOfMonth % 2 == 1) tc(0xFFEEF1F3) else tc(0xFFE3E8EC), Offset(x0, 0f), Size(x1 - x0, trackH))
                                    drawRect(Tick, Offset(x0, 0f), Size(2.dp.toPx(), trackH))
                                    drawText(
                                        measurer, day.format(DateTimeFormatter.ofPattern("EEE MMM d", Locale.US)),
                                        Offset(maxOf(x0 + 6.dp.toPx(), pinX + 6.dp.toPx()).coerceAtMost(x1 - 90.dp.toPx()).coerceAtLeast(x0 + 6.dp.toPx()), 3.dp.toPx()),
                                        TextStyle(fontSize = 12.sp, fontWeight = FontWeight.Bold, color = Muted),
                                    )
                                }
                                day = day.plusDays(1)
                            }
                            // Hour ticks (fine: minutes), every one named when there's room.
                            val pxPerHourDp = pxPerHour / density.density
                            var t = floor(at / tickS) * tickS - tickS * 2
                            while (xOf(t) < trackW + 50) {
                                val x = xOf(t)
                                val hour = Instant.ofEpochSecond(t.toLong()).atZone(zone).hour
                                val labelled = fine || pxPerHourDp >= 50 || hour % 2 == 0
                                val h = (if (labelled) 12 else 6).dp.toPx()
                                drawRect(Tick, Offset(x, trackH - h), Size(1.dp.toPx(), h))
                                if (labelled) {
                                    val label = if (fine) units.clock(t) else units.hourMark(t)
                                    val m = measurer.measure(label, TextStyle(fontSize = 11.sp, color = Muted))
                                    drawText(m, topLeft = Offset(x + 3.dp.toPx(), trackH - m.size.height - 1.dp.toPx()))
                                }
                                t += tickS
                            }
                            if (fine) {
                                var s = floor(at / 10) * 10 - 20
                                while (xOf(s) < trackW + 10) {
                                    if (Math.round(s) % 60 != 0L) drawRect(Tick, Offset(xOf(s), trackH - 5.dp.toPx()), Size(1.dp.toPx(), 5.dp.toPx()))
                                    s += 10
                                }
                            }
                            // The wind forecast's own times: where the wind really changes.
                            for (wt in windTimes) {
                                val x = xOf(wt)
                                if (x < -6 || x > trackW + 6) continue
                                drawRect(tt(0x401D4F91), Offset(x, 0f), Size(1.dp.toPx(), trackH))
                                drawCircle(tt(0xFF1D4F91), 4.dp.toPx(), Offset(x, 26.dp.toPx()))
                            }
                            // The wind where the boat will be, along the route:
                            // a band of the map's colors, and an arrow on each leg the
                            // way it blows across the boat heading right.
                            val along = windAlong.objects()
                            if (along.isNotEmpty() && routeSpan != null) {
                                val step = if (along.size > 1) maxOf(60.0, along[1].optDouble("t") - along[0].optDouble("t")) else 300.0
                                val bandH = 12.dp.toPx()
                                val y = (trackH - bandH) / 2
                                for (w in along) {
                                    val t0 = maxOf(w.optDouble("t"), routeSpan.first)
                                    val t1 = minOf(w.optDouble("t") + step, routeSpan.second)
                                    if (t1 <= t0) continue
                                    val x0 = xOf(t0 + tripShift)
                                    val x1 = xOf(t1 + tripShift) + 0.5f
                                    if (x1 < 0 || x0 > trackW) continue
                                    val band = windBand(w.optDouble("kn"), windBandKn)
                                    drawRect(windColor(WindBands[band]), Offset(x0, y), Size(x1 - x0, bandH))
                                }
                                val first = along.first().optDouble("t")
                                val ends = listOf(leaveUnix ?: first) + known
                                for (i in 0 until ends.size - 1) {
                                    val a = ends[i]
                                    val span = ends[i + 1] - a
                                    if (span / 3600 * pxPerHour < 48.dp.toPx()) continue
                                    val n = maxOf(1, Math.round(span / 10800).toInt())
                                    for (k in 0 until n) {
                                        val tt = a + span * (k + 0.5) / n
                                        val w = along[((tt - first) / step).roundToInt().coerceIn(0, along.size - 1)]
                                        val heading = w.opt("heading") as? Number ?: continue
                                        val cx = xOf(tt + tripShift)
                                        if (cx < -16 || cx > trackW) continue
                                        val u = 1.dp.toPx()
                                        rotate((w.optDouble("from") - heading.toDouble() + 270).toFloat(), Offset(cx, y + 6 * u)) {
                                            val top = y - 2 * u
                                            // (On the map's wind colors, so in the chart's too.)
                                            val arrow = tm(0xFF1B1F24)
                                            drawLine(tm(0xFFFFFFFF), Offset(cx, top + 14 * u), Offset(cx, top + 5 * u), 4 * u)
                                            drawLine(arrow, Offset(cx, top + 14 * u), Offset(cx, top + 5 * u), 1.8f * u)
                                            val head = Path().apply {
                                                moveTo(cx, top + u); lineTo(cx + 4 * u, top + 7 * u); lineTo(cx - 4 * u, top + 7 * u); close()
                                            }
                                            drawPath(head, arrow)
                                            drawPath(head, tm(0xFFFFFFFF), style = Stroke(u))
                                        }
                                    }
                                }
                            }
                            // Where now is.
                            val nowX = xOf(nowS)
                            if (nowX > -2 && nowX < trackW) drawRect(tc(0xFFE0201B), Offset(nowX, 0f), Size(2.dp.toPx(), trackH))
                            // Joining the grip to route point 1.
                            if (firstPoint >= 0 && plan?.optBoolean("movable") == true) {
                                val px = xOf(times[firstPoint]!! + tripShift)
                                drawRect(StripBlue, Offset(px - 14.dp.toPx(), trackH / 2 - 2.dp.toPx()), Size(14.dp.toPx(), 4.dp.toPx()))
                            }
                            // The line the time shown sits on.
                            drawRect(Dark, Offset(pinX - 2.dp.toPx(), 0f), Size(3.dp.toPx(), trackH))
                        }
                    }

                    // The close passes: a ship mark over a line across the strip; a tap, that time.
                    for (p in passes) {
                        val x = xOf(p.at)
                        if (x < -22 || x > trackW + 22) continue
                        val ink = if (p.alarm) tk(0xFFD92D20) else tk(0xFF138A3D)
                        Box(
                            Modifier.offset { IntOffset((x - 22.dp.toPx()).roundToInt(), 0) }.width(44.dp).fillMaxHeight()
                                .pointerInput(p.at) { detectTapGestures { touch(); playing = false; onPass(p) } },
                            contentAlignment = Alignment.TopCenter,
                        ) {
                            Box(Modifier.width(2.dp).fillMaxHeight().background(ink.copy(alpha = 0.6f)))
                            Text("▲", Modifier.padding(top = 2.dp), fontSize = 16.sp, color = ink)
                        }
                    }

                    // The route points at the times the boat arrives; a tap: that place at that time.
                    times.forEachIndexed { i, a ->
                        if (a == null || !drawn[i]) return@forEachIndexed
                        val x = xOf(a + tripShift)
                        if (x < -22 || x > trackW + 22) return@forEachIndexed
                        Box(
                            Modifier.offset { IntOffset((x - 22.dp.toPx()).roundToInt(), ((trackH - 44.dp.toPx()) / 2).roundToInt()) }
                                .size(44.dp)
                                .pointerInput(i) { detectTapGestures { touch(); playing = false; onPick(i) } },
                            contentAlignment = Alignment.Center,
                        ) {
                            Box(
                                Modifier.size(28.dp).background(StripBlue, CircleShape)
                                    .border(if (selectedWp == i) 3.dp else 2.5.dp, if (selectedWp == i) Dark else tc(0xFFFFFFFF), CircleShape),
                                contentAlignment = Alignment.Center,
                            ) { Text("${i + 1}", fontSize = 14.sp, fontWeight = FontWeight.Bold, color = tk(0xFFFFFFFF)) }
                        }
                    }

                    // The grip on route point 1, where the trip starts: drag it
                    // and the whole trip moves; let go and the leave time is kept (to 5 minutes).
                    if (firstPoint >= 0 && plan?.optBoolean("movable") == true && leaveUnix != null) {
                        val px = xOf(times[firstPoint]!! + tripShift)
                        Box(
                            Modifier.offset { IntOffset((px - 28.dp.toPx() - 38.dp.toPx()).roundToInt(), ((trackH - 60.dp.toPx()) / 2).roundToInt()) }
                                .size(width = 52.dp, height = 60.dp)
                                .pointerInput(leaveUnix) {
                                    awaitEachGesture {
                                        val down = awaitFirstDown()
                                        down.consume()
                                        touch()
                                        playing = false
                                        fling?.cancel()
                                        raw = latestOffset
                                        gripping = true
                                        var moved = 0f
                                        horizontalDrag(down.id) { change ->
                                            moved += change.positionChange().x
                                            change.consume()
                                            // Not before now.
                                            tripShift = maxOf(System.currentTimeMillis() / 1000.0 - leaveUnix, moved / pxPerHour * 3600.0)
                                            shift(tripShift)
                                        }
                                        gripping = false
                                        if (moved != 0f) {
                                            leave(Math.round((leaveUnix + tripShift) / 300) * 300.0)
                                            // Kept until the core's answer has the trip there.
                                            scope.launch { delay(300); tripShift = 0.0; shift(0.0) }
                                        }
                                    }
                                },
                            contentAlignment = Alignment.CenterEnd,
                        ) {
                            Box(
                                Modifier.size(width = 14.dp, height = 28.dp).background(StripBlue, RoundedCornerShape(5.dp))
                                    .border(2.dp, tc(0xFFFFFFFF), RoundedCornerShape(5.dp)),
                                contentAlignment = Alignment.Center,
                            ) {
                                Row(horizontalArrangement = Arrangement.spacedBy(2.dp)) {
                                    repeat(2) { Box(Modifier.size(width = 1.5.dp, height = 12.dp).background(tc(0xFFFFFFFF))) }
                                }
                            }
                        }
                    }

                    if (withButtons) Box(Modifier.align(Alignment.CenterEnd)) { buttons() }
                }
    }

    BoxWithConstraints(if (inTile) Modifier.fillMaxSize() else Modifier.fillMaxWidth()) {
        // A phone held upright: the time and the buttons on a row of their own, over a strip as
        // wide as the screen (on the strip, the buttons hid half of it).
        val narrow = maxWidth < 600.dp
        Surface(
            color = tc(0xFFFFFFFF),
            modifier = if (inTile) Modifier.fillMaxSize() else Modifier.fillMaxWidth().height(if (narrow) TimeBarHeightNarrow else TimeBarHeight),
        ) {
            Box(Modifier.fillMaxSize()) {
                if (narrow) {
                    Column(Modifier.fillMaxSize().padding(8.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                        Row(Modifier.fillMaxWidth().height(48.dp), verticalAlignment = Alignment.CenterVertically) {
                            // The day and time only: the buttons keep their room, at the right.
                            Box(Modifier.weight(1f)) {
                                Box(
                                    Modifier.height(36.dp).background(boxColor, RoundedCornerShape(10.dp)).padding(horizontal = 10.dp),
                                    contentAlignment = Alignment.Center,
                                ) {
                                    Text(
                                        dayWords + " · " + units.clock(shownAt),
                                        fontWeight = FontWeight.Bold, color = tk(0xFFFFFFFF), maxLines = 1, softWrap = false,
                                        letterSpacing = 0.sp,
                                        // All of it, smaller where there's no room (its AM or PM was cut).
                                        autoSize = androidx.compose.foundation.text.TextAutoSize.StepBased(10.sp, 15.sp, 0.5.sp),
                                    )
                                }
                            }
                            buttons()
                        }
                        strip(Modifier.weight(1f).fillMaxWidth(), false)
                    }
                } else {
                    Row(Modifier.fillMaxSize().padding(8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        // The time shown, and how far from now.
                        Column(
                            Modifier.width(88.dp).fillMaxHeight().background(boxColor, RoundedCornerShape(10.dp)),
                            horizontalAlignment = Alignment.CenterHorizontally,
                            verticalArrangement = Arrangement.Center,
                        ) {
                            Text(dayWords, fontSize = 13.sp, lineHeight = 15.sp, color = tk(0xFFFFFFFF))
                            Text(units.clock(shownAt), fontSize = 17.sp, lineHeight = 20.sp, fontWeight = FontWeight.Bold, color = tk(0xFFFFFFFF), maxLines = 1)
                            if (shifted) Text(units.offset(offset), fontSize = 11.sp, lineHeight = 13.sp, color = tk(0xFFFFFFFF), maxLines = 1)
                        }
                        strip(Modifier.weight(1f).fillMaxHeight(), true)
                    }
                }
            }
        }
    }
}

@Composable
private fun StripButton(glyph: String, filled: Boolean = false, onClick: () -> Unit) {
    // The touch area is the strip's full height and wider than the button (at 44 dp the close
    // button misses taps), with a press shown, so a tap is felt to land.
    val wide = glyph.length > 2
    Box(
        Modifier.fillMaxHeight().heightIn(min = 48.dp).width(if (wide) 68.dp else 56.dp)
            .clickable(
                interactionSource = remember { MutableInteractionSource() },
                indication = ripple(bounded = false, radius = if (wide) 34.dp else 28.dp),
                onClick = onClick,
            ),
        contentAlignment = Alignment.Center,
    ) {
        Box(
            Modifier.height(36.dp).width(if (wide) 60.dp else 36.dp)
                .background(if (filled) tc(0xFF1E2A33) else tc(0xFFFFFFFF), RoundedCornerShape(18.dp))
                .then(if (filled) Modifier else Modifier.border(1.5.dp, tc(0xFF5B6670), RoundedCornerShape(18.dp))),
            contentAlignment = Alignment.Center,
        ) {
            val ink = if (filled) tc(0xFFFFFFFF) else Dark
            if (wide) Text(glyph, fontSize = 14.sp, fontWeight = FontWeight.Bold, color = ink)
            // The symbols drawn, not font characters (the font's ▶ and ✕ sit off
            // center). A triangle looks centered when its middle (a little left of its point's
            // side) is, so it's set a little right of the box's center.
            else Canvas(Modifier.size(16.dp)) {
                val s = size.minDimension
                val c = center
                fun play(left: Float, w: Float) = Path().apply {
                    moveTo(left, c.y - w * 0.58f); lineTo(left + w, c.y); lineTo(left, c.y + w * 0.58f); close()
                }
                when (glyph) {
                    "▶" -> { val w = s * 0.72f; drawPath(play(c.x - w * 0.4f, w), ink) }
                    "▶▶" -> {
                        // The pair set a little right too, for the same reason.
                        val w = s * 0.5f
                        val x = c.x + w * 0.15f
                        drawPath(play(x - w, w), ink)
                        drawPath(play(x, w), ink)
                    }
                    "■" -> { val w = s * 0.62f; drawRect(ink, Offset(c.x - w / 2, c.y - w / 2), Size(w, w)) }
                    "✕" -> {
                        val h = s * 0.36f
                        val stroke = 2.dp.toPx()
                        drawLine(ink, Offset(c.x - h, c.y - h), Offset(c.x + h, c.y + h), stroke, StrokeCap.Round)
                        drawLine(ink, Offset(c.x + h, c.y - h), Offset(c.x - h, c.y + h), stroke, StrokeCap.Round)
                    }
                }
            }
        }
    }
}
