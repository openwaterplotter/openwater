package com.openwaterplotter.chartplotter

import android.os.SystemClock
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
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
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.delay
import org.json.JSONObject
import org.maplibre.android.camera.CameraPosition
import org.maplibre.android.camera.CameraUpdateFactory
import org.maplibre.android.geometry.LatLng
import org.maplibre.android.maps.MapLibreMap
import org.maplibre.android.maps.MapView
import kotlin.math.abs
import kotlin.math.asinh
import kotlin.math.atan
import kotlin.math.cos
import kotlin.math.floor
import kotlin.math.log2
import kotlin.math.sin
import kotlin.math.sinh
import kotlin.math.tan

// ---- Crew overboard (FR-NAV-010, docs/09 principle 13), as the desktop's MobCard.qml and
// ChartView.qml: the core marks the place and keeps it (mob.rs; state.alarm's `mob`); here are its
// button, the way back in the Chart page's drawer, the line on the other pages that goes back to
// it, the dashboard's tile, and the map keeping the boat and the mark in view. ----

private fun JSONObject.num(key: String): Double? = (opt(key) as? Number)?.toDouble()

/** The core's `mob`, null while there's none. */
internal fun mobOf(alarm: JSONObject?): JSONObject? = alarm?.optJSONObject("mob")

/** The mark; null when no position had been heard. */
internal fun mobAt(mob: JSONObject?): LatLng? {
    val lat = mob?.num("lat") ?: return null
    return LatLng(lat, mob.num("lon") ?: return null)
}

/** The time since: "0:42", "1:02:05". */
internal fun mobElapsed(seconds: Double?): String {
    val t = maxOf(0L, floor(seconds ?: 0.0).toLong())
    fun two(n: Long) = n.toString().padStart(2, '0')
    val h = t / 3600
    val m = t / 60 % 60
    return if (h > 0) "$h:${two(m)}:${two(t % 60)}" else "$m:${two(t % 60)}"
}

internal fun mobElapsed(mob: JSONObject?): String = mobElapsed(mob?.num("elapsed_s"))

/** Close by in feet or meters, as the anchor's distance: "0.1 nm" is too coarse to steer back by. */
internal fun mobDistance(metres: Double?, units: Units): String = when {
    metres == null -> "—"
    metres < 1000 -> units.wholeHeight(metres)
    else -> units.distance(metres)
}

/** Where the person went overboard, in words: here, near here (an old position), or not known. */
internal fun mobPlaceWords(mob: JSONObject, units: Units): String {
    val at = units.clock(mob.num("since") ?: 0.0)
    if (mobAt(mob) == null) return "Went overboard at $at. There was no position to mark."
    val age = mob.num("position_age_s") ?: return "Went overboard here, $at"
    val old = if (age < 120) "${Math.round(age)} s" else units.duration(age)
    return "Went overboard near here, $at (position $old old)"
}

/** Its alarm, while it sounds: whole seconds until it stops by itself, of how many in all. */
internal data class MobQuiet(val seconds: Int, val of: Int) {
    /** How full the Silence button is as this second begins, and when it's over. */
    val from get() = 1f - seconds.toFloat() / of
    val to get() = 1f - (seconds - 1f) / of
}

/** Null while it isn't sounding. */
internal fun mobQuietIn(mob: JSONObject?): MobQuiet? {
    if (mob?.optBoolean("sounding") != true) return null
    return MobQuiet(mob.num("quiet_in_s")?.toInt() ?: return null, mob.num("sound_s")?.toInt()?.takeIf { it > 0 } ?: return null)
}

/** On the other pages: "Crew overboard 0:42 · 59 m, 200° T". */
internal fun mobAwayWords(mob: JSONObject, units: Units): String {
    val back = listOfNotNull(mob.num("distance_m")?.let { mobDistance(it, units) }, mob.num("bearing_deg")?.let(units::bearing)).joinToString(", ")
    // (Broken before the distance if it must be, not inside it.)
    return "Crew overboard " + mobElapsed(mob) + if (back.isEmpty()) "" else " · " + back.replace(' ', '\u00a0')
}

private val RingRed get() = tk(0xFFD3261B)

/**
 * A life ring in a box of `size` px with its corner at `at`, red with white bands on the diagonals:
 * the button's and the tile's icon. The red is the icon's alone, never the button's.
 */
internal fun DrawScope.lifeRing(at: Offset, size: Float, red: Color, white: Color) {
    // On the desktop's 24-unit grid (LifeRing.qml).
    val u = size / 24
    drawCircle(red, 7.3f * u, at + Offset(12 * u, 12 * u), style = Stroke(7 * u))
    for (start in LifeRingBands) drawArc(
        white, start, LifeRingBand, useCenter = false, topLeft = at + Offset(4.7f * u, 4.7f * u), size = Size(14.6f * u, 14.6f * u),
        style = Stroke(5.2f * u),
    )
}

/** The white bands: where each starts and how far it reaches, in degrees. */
internal val LifeRingBands = floatArrayOf(27.7f, 117.7f, 207.7f, 297.7f)
internal const val LifeRingBand = 34.6f

@Composable
internal fun LifeRing(size: Dp, modifier: Modifier = Modifier) {
    val red = RingRed
    val white = LookWhite
    Canvas(modifier.size(size)) { lifeRing(Offset.Zero, this.size.width, red, white) }
}

/** The button on a chart, as its other buttons (MapButton): one press, marked at once. */
@Composable
internal fun MobButton(on: Boolean, onClick: () -> Unit, modifier: Modifier = Modifier) {
    TouchArea(onClick, modifier.size(TouchSize), "Crew overboard") { press ->
        Box(
            Modifier.size(RoundSize).shadow(3.dp, CircleShape).clip(CircleShape)
                .background(if (on) tc(0xFF1E2A33) else LookCard).then(press),
            contentAlignment = Alignment.Center,
        ) { LifeRing(32.dp) }
    }
}

/** One line, as large as `most` where it fits its width, else smaller. */
@Composable
private fun FitLine(text: String, most: TextUnit, color: Color, weight: FontWeight, modifier: Modifier = Modifier, center: Boolean = false) {
    val measurer = rememberTextMeasurer()
    val density = LocalDensity.current
    // As Text draws it: the theme's letter spacing makes it wider.
    val style = LocalTextStyle.current.merge(TextStyle(fontWeight = weight))
    BoxWithConstraints(modifier.fillMaxWidth(), contentAlignment = if (center) Alignment.Center else Alignment.CenterStart) {
        val wide = with(density) { maxWidth.toPx() }
        val size = remember(text, most, style, wide, density) {
            var s = most
            // More than once: Android's large text sizes don't scale evenly, small text grows more.
            repeat(4) {
                val w = measurer.measure(text, style.copy(fontSize = s), softWrap = false, maxLines = 1).size.width
                if (w <= wide) return@remember s
                s *= wide / w * 0.98f
            }
            s
        }
        Text(text, fontSize = size, lineHeight = size * 1.15f, fontWeight = weight, color = color, maxLines = 1, softWrap = false)
    }
}

/**
 * The way back, at the top of the Chart page's drawer: how long it's been, how far and which way,
 * and the position to read out over the radio. `onBack`: something else is open in the drawer, so
 * only the first two show, and a tap closes that.
 */
@Composable
internal fun MobPanel(mob: JSONObject, units: Units, onCancel: () -> Unit, onBack: (() -> Unit)?) {
    // A phone on its side: all of it still fits, with larger text too.
    val tight = LocalConfiguration.current.screenHeightDp < 480
    // There, the place waits until the alarm's row over this is gone: Cancel stays on the screen.
    val placed = !tight || mobQuietIn(mob) == null
    Column(Modifier.fillMaxWidth().background(LookCard).then(if (onBack != null) Modifier.clickable(onClick = onBack) else Modifier)) {
        Row(
            Modifier.fillMaxWidth().background(tk(0xFFC4231A)).heightIn(min = if (onBack != null || tight) 40.dp else 52.dp)
                .padding(horizontal = 18.dp, vertical = if (tight) 0.dp else 4.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            FitLine("Crew overboard", 22.sp, LookWhite, FontWeight.Bold, Modifier.weight(1f))
            Text(mobElapsed(mob), fontSize = 26.sp, fontWeight = FontWeight.Bold, color = LookWhite, maxLines = 1)
        }
        Row(Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = if (tight) 4.dp else 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            for ((name, figure) in listOf(
                "Distance back" to mobDistance(mob.num("distance_m"), units),
                "Bearing back" to (mob.num("bearing_deg")?.let { units.bearing(it) } ?: "—"),
            )) Column(Modifier.weight(1f)) {
                if (onBack == null) FitLine(name, 14.sp, LookSoft, FontWeight.Normal, center = true)
                FitLine(figure, if (onBack != null) 26.sp else if (tight) 36.sp else 44.sp, LookInk, FontWeight.Bold, center = true)
            }
        }
        if (onBack != null) return@Column
        Box(Modifier.fillMaxWidth().height(1.dp).background(LookLine))
        Column(
            Modifier.fillMaxWidth().padding(start = 18.dp, end = 18.dp, top = if (tight) 4.dp else 8.dp, bottom = if (tight) 6.dp else 12.dp),
            verticalArrangement = Arrangement.spacedBy(if (tight) 4.dp else 10.dp),
        ) {
            if (placed) Column {
                Text(mobPlaceWords(mob, units), style = MaterialTheme.typography.bodyMedium, color = LookSoft)
                mobAt(mob)?.let { FitLine(positionText(it.latitude, it.longitude), 20.sp, LookInk, FontWeight.Bold) }
            }
            // Dark, not the blue of what's to be tapped next: it's for when they're back on board.
            TouchArea(onCancel, Modifier.fillMaxWidth()) { press ->
                Box(
                    Modifier.fillMaxWidth().heightIn(min = if (tight) 48.dp else 52.dp).clip(CircleShape).background(tc(0xFF1E2A33)).then(press)
                        .padding(horizontal = 18.dp, vertical = 6.dp),
                    contentAlignment = Alignment.Center,
                ) { Text("Cancel", fontSize = 18.sp, fontWeight = FontWeight.Bold, color = tc(0xFFFFFFFF)) }
            }
        }
    }
}

/**
 * While its alarm sounds, on every page: Silence counts down and fills until it presses itself, so
 * nobody has to look for how to stop it. It stops this alarm alone, not one that hasn't been seen
 * behind it. Not `titled`, over [MobPanel], whose title is right under it.
 */
@Composable
internal fun MobAlarmRow(quietIn: MobQuiet, titled: Boolean, onSilence: () -> Unit) {
    val filled = remember { Animatable(quietIn.from) }
    LaunchedEffect(quietIn) { filled.animateTo(quietIn.to, tween(1000, easing = LinearEasing)) }
    Row(
        Modifier.fillMaxWidth().background(LookRedFill).padding(start = 16.dp, end = 8.dp, top = 4.dp, bottom = 4.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        RowIcon(AppIcons.Warn, LookAlarmInk, 28.dp)
        Text(
            if (titled) "Crew overboard" else "Alarm sounding", Modifier.weight(1f), style = MaterialTheme.typography.titleMedium,
            fontWeight = if (titled) FontWeight.Bold else null, color = LookAlarmInk,
        )
        DrawerButton("Silence (${quietIn.seconds})", ButtonLook.OnRed, onSilence, filled = { filled.value })
    }
}

/** On the other pages: it's still on, and Show goes back to it. */
@Composable
internal fun MobAwayRow(mob: JSONObject, units: Units, onShow: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().background(LookRedFill).padding(start = 16.dp, end = 8.dp, top = 4.dp, bottom = 4.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Text(mobAwayWords(mob, units), Modifier.weight(1f), style = MaterialTheme.typography.titleMedium, color = LookAlarmInk)
        DrawerButton("Show", ButtonLook.OutlineOnRed, onShow)
    }
}

/** Canceled, for as long as the core can bring it back (mob.rs): it may have been a real one. */
@Composable
internal fun MobUndoChip(onUndo: () -> Unit, modifier: Modifier = Modifier) {
    val shape = RoundedCornerShape(28.dp)
    Row(
        modifier.shadow(6.dp, shape).clip(shape).background(tk(0xFF1E2A33)).padding(start = 18.dp, end = 4.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        Text("Crew overboard canceled", Modifier.weight(1f, fill = false), style = MaterialTheme.typography.titleMedium, color = LookWhite)
        TouchArea(onUndo) { press ->
            Text(
                "Undo", Modifier.clip(RoundedCornerShape(20.dp)).then(press).padding(horizontal = 14.dp, vertical = 10.dp),
                style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold, color = tk(0xFF8EC5F0), maxLines = 1,
            )
        }
    }
}

/**
 * The dashboard's tile: the whole of it is the button. While one is on it's dark, as a selected
 * button on the chart, with the time since; dark at night too, where a whole tile turned light
 * would dazzle.
 */
@Composable
internal fun MobTile(mob: JSONObject?, palette: String, editing: Boolean, onPress: () -> Unit) {
    val density = LocalDensity.current
    BoxWithConstraints(
        Modifier.fillMaxSize().background(if (mob != null) tcIn(0xFF1E2A33, palette, keep = true) else Color.Transparent)
            .clickable(enabled = !editing, onClickLabel = "Crew overboard", role = Role.Button, onClick = onPress),
        contentAlignment = Alignment.Center,
    ) {
        val h = maxHeight
        val ring = minOf(h * 0.5f, maxWidth * 0.6f).coerceIn(28.dp, 120.dp)
        Column(Modifier.padding(horizontal = 6.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(maxOf(2.dp, h * 0.04f))) {
            val red = tcIn(0xFFD3261B, palette, keep = true)
            val white = tcIn(0xFFFFFFFF, palette, keep = true)
            Canvas(Modifier.size(ring)) { lifeRing(Offset.Zero, size.width, red, white) }
            FitLine(
                if (mob != null) mobElapsed(mob) else "MOB", with(density) { (h * 0.2f).coerceIn(14.dp, 40.dp).toSp() },
                if (mob != null) white else tcIn(0xFF1B1F24, palette), FontWeight.Bold, center = true,
            )
        }
    }
}

// ---- The map: the boat and the mark both in view ----

/** Close enough for the boat's own length to show; no closer, as a GPS position is a few meters off. */
private const val MobClosest = 16.5
private const val MobFurthest = 2.0

/** A map's middle and zoom. */
internal class MobView(val middle: LatLng, val zoom: Double)

/**
 * Where a map turned to `bearing` shows both `boat` and `mark` in a space `wide` by `high` dp, with
 * a quarter of it to spare to move in: halfway between them, the short way round across the date
 * line. MapLibre's world is 512 dp across at zoom 0.
 */
internal fun mobView(boat: LatLng, mark: LatLng, bearing: Double, wide: Float, high: Float): MobView {
    fun down(lat: Double) = 0.5 - asinh(tan(Math.toRadians(lat))) / (2 * Math.PI)
    val dLon = ((boat.longitude - mark.longitude) % 360 + 540) % 360 - 180
    val dx = dLon / 360 * 512
    val dy = (down(boat.latitude) - down(mark.latitude)) * 512
    val turn = Math.toRadians(bearing)
    val across = abs(dx * cos(turn) + dy * sin(turn)).coerceAtLeast(1e-9)
    val along = abs(dy * cos(turn) - dx * sin(turn)).coerceAtLeast(1e-9)
    val zoom = log2(0.75 * minOf(wide / across, high / along)).coerceIn(MobFurthest, MobClosest)
    // Halfway on the map, not in degrees: they differ far apart, near the poles.
    val y = (down(boat.latitude) + down(mark.latitude)) / 2
    val lat = Math.toDegrees(atan(sinh((0.5 - y) * 2 * Math.PI)))
    return MobView(LatLng(lat, mark.longitude + dLon / 2), zoom)
}

/** Starts keeping them in view, for a mark with a position; where the map was is kept for when it's canceled. */
internal fun ChartMapState.startMobFit() {
    // (With no map moved to the boat yet, there's nowhere to go back to but the boat.)
    if (beforeMob == null) beforeMob = BeforeMob(map?.cameraPosition?.takeIf { centred }, following)
    following = false
    mobFit = true
    mobFitAsked++
}

/** Canceled: back to where the map was, unless it has been moved by hand since. */
internal fun ChartMapState.endMobFit(boat: Boat?) {
    val before = beforeMob
    val was = mobFit
    beforeMob = null
    mobFit = false
    if (before == null || !was) return
    val m = map
    val from = before.camera
    if (m == null || from == null) { following = before.followed; return }
    if (!before.followed || boat == null) { m.animateCamera(CameraUpdateFactory.newCameraPosition(from), 500); return }
    // To the boat where it is now, then following it from there (unless a finger stops the map).
    m.animateCamera(
        CameraUpdateFactory.newCameraPosition(CameraPosition.Builder(from).target(LatLng(boat.lat, boat.lon)).build()), 500,
        object : MapLibreMap.CancelableCallback {
            override fun onCancel() {}
            override fun onFinish() { following = true }
        },
    )
}

/**
 * Keeps the boat and the mark in what's left clear of the Chart page's map: under `top` (the helm
 * strip), clear of the buttons at both sides, above or beside the drawer. Only when one is about to
 * leave it, or they'd fit much larger: the map stays still in between, and costs no frames.
 */
@Composable
internal fun FitMob(feed: CoreFeed, mapState: ChartMapState, card: TapCardState, mapView: MapView, top: Dp, small: Boolean) {
    val density = LocalDensity.current
    val map by mapState::map
    val boat by feed::boat
    val mark = mobAt(mobOf(feed.alarm))
    val following by mapState::following
    val covered by mapState::covered
    val topNow by rememberUpdatedState(top)
    // Fitted for the press already (`mobFitAsked`), whatever is in view.
    val fitted = remember { intArrayOf(-1) }
    LaunchedEffect(following) { if (following) mapState.mobFit = false }
    LaunchedEffect(map, mapState.mobFit, mapState.mobFitAsked, mark, boat?.lat, boat?.lon, covered, card.tapped != null) {
        val m = map ?: return@LaunchedEffect
        if (!mapState.mobFit || mark == null || card.tapped != null) return@LaunchedEffect
        val now = fitted[0] != mapState.mobFitAsked
        // A move on its way isn't cut off by the next position.
        val left = mapState.mobMoving - SystemClock.elapsedRealtime()
        if (!now && left > 0) delay(left)
        val room = with(density) {
            val side = 64.dp.toPx()
            val r = covered.card?.takeIf { !small }?.right ?: if (small) side else 0f
            Rect(r, topNow.toPx() + (if (small) side else 0f), mapView.width - side, mapView.height - covered.bottom.toFloat())
        }
        val edge = with(density) { 40.dp.toPx() }
        val edgeX = minOf(edge, room.width / 5)
        val edgeY = minOf(edge, room.height / 5)
        if (edgeX <= 0 || edgeY <= 0) return@LaunchedEffect
        val at = boat?.let { LatLng(it.lat, it.lon) } ?: mark
        val c = m.cameraPosition
        val view = mobView(at, mark, c.bearing, (room.width - 2 * edgeX) / density.density, (room.height - 2 * edgeY) / density.density)
        val inside = listOf(at, mark).all {
            val p = m.projection.toScreenLocation(it)
            p.x in room.left + edgeX..room.right - edgeX && p.y in room.top + edgeY..room.bottom - edgeY
        }
        if (!now && inside && view.zoom - c.zoom < 1.5) return@LaunchedEffect
        fitted[0] = mapState.mobFitAsked
        // The padding puts the map's middle in the middle of what's clear.
        val to = CameraUpdateFactory.newCameraPosition(
            CameraPosition.Builder(c).target(view.middle).zoom(notJustUnder(view.zoom)).padding(
                room.left.toDouble(), room.top.toDouble(), (mapView.width - room.right).toDouble(), (mapView.height - room.bottom).toDouble(),
            ).build()
        )
        // The first move of all at once, as following's (FollowBoat).
        if (!mapState.centred) { mapState.centred = true; m.moveCamera(to) }
        else {
            mapState.mobMoving = SystemClock.elapsedRealtime() + 600
            m.animateCamera(to, 500)
        }
    }
}
