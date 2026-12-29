package com.openwaterplotter.chartplotter

import android.app.Activity
import android.graphics.PointF
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import org.json.JSONArray
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.calculateEndPadding
import androidx.compose.foundation.layout.calculateStartPadding
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.systemBars
import androidx.compose.foundation.layout.union
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.view.WindowCompat
import androidx.lifecycle.viewmodel.compose.viewModel
import org.maplibre.geojson.Point
import kotlinx.coroutines.delay
import org.json.JSONObject
import org.maplibre.android.camera.CameraPosition
import org.maplibre.android.camera.CameraUpdateFactory
import org.maplibre.android.geometry.LatLng
import org.maplibre.android.maps.MapLibreMap
import org.maplibre.android.maps.MapView
import org.maplibre.android.maps.Style
import org.maplibre.android.style.expressions.Expression
import org.maplibre.android.style.layers.CircleLayer
import org.maplibre.android.style.layers.LayoutPropertyValue
import org.maplibre.android.style.layers.PaintPropertyValue
import org.maplibre.android.style.layers.PropertyValue
import org.maplibre.android.style.layers.PropertyFactory
import org.maplibre.android.style.sources.GeoJsonSource
import uniffi.chartcore_uniffi.Core

/**
 * Where a map starts before the boat's position or a saved view says otherwise: Puget Sound,
 * the NOAA charts the test data and screenshots use.
 */
internal val DEFAULT_VIEW = LatLng(47.68, -122.42)

// The app's frame (docs/09 §9.3): the chart reaches
// every edge of the screen but the one the places are on. Upright, they are a bar along the
// bottom; on its side, the rail down the left, or on a phone the mini menu over the chart
// (Places.kt). What's over the chart is in ChartOverlays.kt.

private val Ink get() = tc(0xFF141A21)
private val Muted get() = tc(0xFF4A5560)
/** Behind the phone's clock and icons on the dashboard and Get charts: dark, as the places. */
private val DarkEdge get() = tc(0xFF1D2830)

/**
 * Under a finger: the radius looked up around a tap (about 4 mm, as the desktop's 22 px on the
 * 7-inch Pi screen), and the room kept around the tapped spot when the card would cover it.
 */
internal val FingerRadius = 25.dp
internal val FingerRoom = 36.dp

/**
 * Where the map (`w` by `h`) moves its target so the tapped spot `at` shows in the middle of what
 * the card `r` leaves: above it on a small screen, beside it on a wider one; null where it's in
 * view already. `top`: what's above (the helm strip); `room`: a finger's, round the spot;
 * `buttons`: the buttons' at the right edge. All in the map's pixels.
 */
internal fun clearOfCard(
    m: MapLibreMap, at: LatLng, r: Rect, w: Float, h: Float, top: Float, small: Boolean, room: Float, buttons: Float,
): LatLng? {
    val p = m.projection.toScreenLocation(at)
    val under = p.x > r.left - room && p.x < r.right + room && p.y > r.top - room && p.y < r.bottom + room
    // Off the screen: not tapped on the map, but asked for (an alarm's Show, a route point on the
    // timeline).
    val off = p.x < 0 || p.x > w || p.y < 0 || p.y > h
    if (!under && !off) return null
    val wanted = if (small) PointF(if (off) w / 2f else p.x.coerceIn(room, maxOf(room, w - buttons - room)), (top + r.top) / 2f)
        else PointF(r.right + (w - r.right) / 2f, if (off) (top + h) / 2f else p.y.coerceAtLeast(top + room))
    // (Where the map's target is on the screen: not its middle while following puts the boat
    // lower, or above the drawer.)
    val c = m.cameraPosition.target?.let { m.projection.toScreenLocation(it) } ?: PointF(w / 2f, h / 2f)
    return m.projection.fromScreenLocation(PointF(c.x + p.x - wanted.x, c.y + p.y - wanted.y))
}

/** The ring at a tapped spot; its source, for where it is. */
internal fun addTapRing(style: Style): GeoJsonSource {
    val tap = GeoJsonSource("tap")
    style.addSource(tap)
    style.addLayer(
        CircleLayer("tap", "tap").withProperties(
            PropertyFactory.circleRadius(22f),
            PropertyFactory.circleOpacity(0f),
            PropertyFactory.circleStrokeColor(Theme.hex("#141a21")),
            PropertyFactory.circleStrokeWidth(3f),
        )
    )
    return tap
}

/**
 * A zoom just under a whole one, taken just over it; any other as it is. Below a whole zoom the
 * chart is drawn from the tiles of the one before, with few soundings and no lights' labels: a
 * map at 12.9975 is as good as 13 to look at, yet would miss most soundings. Not the whole zoom
 * itself: one read back can be a hair less than the one set.
 */
internal fun notJustUnder(zoom: Double): Double {
    val whole = kotlin.math.ceil(zoom)
    return if (zoom < whole && whole - zoom < 0.02) whole + 0.0001 else zoom
}

/**
 * The zoom for following the boat: [FirstBoatZoom] the first time the map goes to it (`centred`
 * false), else the map's own. The first time is when following first moves the map, which can be
 * later than the first position: a map moved before it came stays where it is until following
 * starts again (FR-CHT-004).
 */
internal fun followZoom(zoom: Double, centred: Boolean): Double = if (centred) notJustUnder(zoom) else FirstBoatZoom

/** The zoom the map goes to the boat at the first time, about 4 nm across on a phone. */
internal const val FirstBoatZoom = 13.0

/**
 * Whether the device is plugged in (to a charger, USB or wireless), followed as it changes: the
 * screen is kept on only then. Android sends the battery's state to a
 * receiver as soon as it's registered (a "sticky" broadcast), and at each change.
 */
@Composable
internal fun rememberCharging(): Boolean {
    val context = LocalContext.current
    var charging by remember { mutableStateOf(false) }
    DisposableEffect(context) {
        val receiver = object : android.content.BroadcastReceiver() {
            override fun onReceive(c: android.content.Context?, i: android.content.Intent?) {
                charging = (i?.getIntExtra(android.os.BatteryManager.EXTRA_PLUGGED, 0) ?: 0) != 0
            }
        }
        val filter = android.content.IntentFilter(android.content.Intent.ACTION_BATTERY_CHANGED)
        context.registerReceiver(receiver, filter)?.let { receiver.onReceive(context, it) }
        onDispose { runCatching { context.unregisterReceiver(receiver) } }
    }
    return charging
}

/**
 * What the card moved the map from and to (Q24): moved back on closing, if the map is still
 * where the card put it. `followed`: it was following the boat until then, so it does again,
 * unless the sailor has moved the map since.
 */
internal class Moved(val from: CameraPosition, val to: CameraPosition, var followed: Boolean)

@Composable
fun AppScreen(core: Core, openAsked: OpenAsked = OpenAsked()) {
    val context = LocalContext.current
    val density = LocalDensity.current
    val prefs = remember { ChartPrefs(context) }
    // A dashboard being edited: its tools take the menu's place.
    val editor = remember { DashEditor() }
    // The core's state, read and parsed off the main thread (CoreFeed.kt), and the page's own
    // state in groups (ChartStates.kt), each documented there; kept in the ViewModel, so a new
    // activity (a fold, a split screen) finds them as they were. The names below are theirs.
    val vm = viewModel { AppViewModel(core) }
    val feed = vm.feed
    val mapState = vm.mapState
    val card = vm.card
    val timeline = vm.timeline
    val routeEdit = vm.routeEdit
    val drawer = vm.drawer
    val trackSave = vm.trackSave
    val strip = vm.strip
    var place by vm::place

    val boat by feed::boat
    val boatInfo by feed::boatInfo
    val ownJson by feed::ownJson
    val vesselJson by feed::vesselJson
    val boatValues by feed::boatValues
    val settings by feed::settings
    val settingsState by feed::settingsState
    val charts by feed::charts
    val chartsetName by feed::chartsetName
    val route by feed::route
    val suggest by feed::suggest
    val plan by feed::plan
    val markers by feed::markers
    val weather by feed::weather
    val currents by feed::currents
    val barbs by feed::barbs
    val ships by feed::ships
    val shipsMap by feed::shipsMap
    val connInfo by feed::connInfo
    val alarm by feed::alarm
    val ahead by feed::ahead
    val timerState by feed::timerState
    val veilJson by feed::veilJson
    val storageState by feed::storageState
    val tracksJson by feed::tracksJson
    val dashTides by feed::dashTides
    val dashCurrents by feed::dashCurrents
    val dashArrows by feed::dashArrows
    val dashBarbs by feed::dashBarbs
    val dashTimer by feed::dashTimer
    val picturesDir by feed::picturesDir
    val pictureAdded by feed::pictureAdded
    val dashSky by feed::dashSky

    var map by mapState::map
    var mapReady by mapState::ready
    var boatSource by mapState::boatSource
    var tapSource by mapState::tapSource
    var chartStyleLoaded by mapState::styleLoaded
    var chartLayers by mapState::chartLayers
    var cameraTick by mapState::cameraTick
    var idleTick by mapState::idleTick
    var following by mapState::following
    var askTick by mapState::askTick
    val windAsks = mapState.windAsks
    val windShow = mapState.windShow

    var tapped by card::tapped
    var explain by card::explain
    var askedSeq by card::askedSeq
    var moved by card::moved
    var coverChecked by card::coverChecked
    var tide by card::tide
    var tideStationChosen by card::tideStationChosen
    var tideReachM by card::tideReachM
    var tappedShips by card::tappedShips
    var tappedMarker by card::tappedMarker
    var tileTapKey by card::tileKey
    var cardPlace by card::place

    var timeOffset by timeline::offset
    var touched by timeline::touched

    var selectedWp by routeEdit::selectedWp
    var selectedHazard by routeEdit::selectedHazard
    var drag by routeEdit::drag
    var dropped by routeEdit::dropped
    var routeSettingsOpen by routeEdit::settingsOpen
    var suggestReview by routeEdit::suggestReview

    var chartsOpen by vm::chartsOpen
    // The safety notice just accepted: the settings say so in a moment.
    var noticeAccepted by remember { mutableStateOf(false) }
    // The registry the settings' controls come from.
    val schema = remember { runCatching { JSONObject(core.settingsSchemaJson()).getJSONArray("settings") }.getOrDefault(JSONArray()) }
    val noCharts = chartsetName == null
    var stripOpen by strip::open
    var stripChoosing by strip::choosing
    var layersOpen by drawer::layersOpen
    var windBoxOpen by drawer::windBoxOpen
    var drawerOpen by drawer::open
    var drawerFull by drawer::full
    var watchedShips by drawer::watchedShips
    var openWatch by drawer::openWatch
    // North up or course up (setting "map.orientation", FR-CHT-004).
    val courseUp = settings.settingText("map.orientation") == "course_up"
    var justStarted by remember { mutableStateOf(true) }
    LaunchedEffect(Unit) { delay(15_000); justStarted = false }
    // The core's notice ("Exported 3 routes to ..."), shown a moment.
    var notice by remember { mutableStateOf<String?>(null) }
    var trackStopAsked by trackSave::stopAsked
    var trackNamedId by trackSave::namedId

    val mapView = remember {
        MapView(context).apply {
            onCreate(null)
            // Frame counts in the log, for measuring: debug builds only.
            if (context.applicationInfo.flags and android.content.pm.ApplicationInfo.FLAG_DEBUGGABLE != 0) countFrames(this)
        }
    }
    // The map of the chart tile being tapped, and its layers, for the tap's moment (onMapTap uses them).
    val tileTapMap = remember { arrayOfNulls<MapLibreMap>(1) }
    val tileTapLayers = remember { arrayOfNulls<JSONObject>(1) }
    // A download asked for while the connection is metered and the setting is off: asked about
    // first. Every page's downloads go through here.
    var meteredAsk by remember { mutableStateOf<JSONObject?>(null) }
    SideEffect { drawer.askedOver = meteredAsk != null }
    fun meteredOff() = connInfo.optJSONObject("network")?.let { it.optBoolean("metered") && !it.optBoolean("may_download") } == true
    fun send(o: JSONObject) {
        if (o.optString("cmd") in Downloads && !o.optBoolean("once") && meteredOff()) meteredAsk = o
        else sendToCore(core, o)
    }
    // The wind used with no forecast here, or an old one, and no Wi-Fi to get one: the same
    // question. Not for a map that only moved, nor again soon after Not now.
    // After a moment: how old the wind shown is comes with its answer.
    var windUse by remember { mutableStateOf<WindUse?>(null) }
    var windAskAfter by remember { mutableStateOf(0L) }
    fun windUsed(download: () -> JSONObject?) { windUse = WindUse(android.os.SystemClock.elapsedRealtime(), download) }
    val windWaits = meteredOff() && weather.optBoolean("needs_wifi") &&
        (weather.opt("shown_made_unix") !is Number || weather.optBoolean("newer_likely"))
    LaunchedEffect(windUse, windWaits) {
        val use = windUse?.takeIf { windWaits } ?: return@LaunchedEffect
        delay(1500)
        val now = android.os.SystemClock.elapsedRealtime()
        if (now - use.at < 15_000 && now >= windAskAfter && meteredAsk == null) meteredAsk = use.download()
        windUse = null
    }
    // The tide at the tapped spot, at the time shown.
    fun askTide(at: LatLng) {
        val day = tideDay(timeOffset)
        send(
            JSONObject().put("cmd", "tide_at").put("lat", at.latitude).put("lon", at.longitude)
                .put("from", day.first).put("to", day.second).put("station_m", tideReachM)
                .apply { if (tideStationChosen.isNotEmpty()) put("station", tideStationChosen) }
        )
    }

    FollowBoat(feed, mapState, card, mapView, courseUp, chartsOpen)
    // What's still catching up with the time shown, for the chart's note and the wind's box.
    val lag = ChartLayerEffects(core, feed, mapState, card, timeline, routeEdit, mapView, place, watchedShips, openWatch, ::askTide)
    val updatingWords = lag.words
    val windUpdating = lag.wind

    BoxWithConstraints(Modifier.fillMaxSize().background(DarkEdge)) {
        val small = maxWidth < 600.dp
        // A phone, held either way (its shorter side under 600 dp): no zoom buttons unless wanted.
        val phone = minOf(maxWidth, maxHeight) < 600.dp
        val pageWidth = maxWidth

        // ---- The places, and what they and the phone's own bars and cutout leave: `frame` is what
        // the bar or rail takes of the screen; `room`, what's to be kept clear inside the rest. ----
        val miniMenu = prefs.miniMenuShown(phone)
        val menu = if (small || maxHeight > maxWidth) (if (miniMenu) MenuShape.MiniBottom else MenuShape.Bar)
            else if (miniMenu || phone) MenuShape.MiniSide else MenuShape.Rail
        val direction = LocalLayoutDirection.current
        val insets = WindowInsets.systemBars.union(WindowInsets.displayCutout).asPaddingValues()
        val insetStart = insets.calculateStartPadding(direction)
        val insetEnd = insets.calculateEndPadding(direction)
        val insetTop = insets.calculateTopPadding()
        val insetBottom = insets.calculateBottomPadding()
        val frame = when (menu) {
            MenuShape.Bar -> PaddingValues(bottom = menuBarHeight() + insetBottom)
            MenuShape.Rail -> PaddingValues(start = RailWidth + insetStart)
            else -> PaddingValues()
        }
        val room = when (menu) {
            MenuShape.Bar -> PaddingValues(start = insetStart, top = insetTop, end = insetEnd)
            MenuShape.Rail -> PaddingValues(top = insetTop, end = insetEnd, bottom = insetBottom)
            MenuShape.MiniSide -> PaddingValues(start = insetStart + 12.dp + MiniWidth, top = insetTop, end = insetEnd, bottom = insetBottom)
            MenuShape.MiniBottom -> PaddingValues(start = insetStart, top = insetTop, end = insetEnd, bottom = insetBottom + 4.dp + TouchSize + 8.dp)
        }
        // Get charts works in the map's pixels: the map is as big as what it may use.
        val managing = place == Place.Chart && chartsOpen
        // The phone's clock and icons: dark on what's light behind them, whatever the phone's own
        // dark mode says. Beside the rail they're light, as the clock is over it: one color for
        // them all, so the rest of the top is dark too. The phone's bar at the bottom is over the
        // places' dark bar, or the page.
        var dashEdge by remember { mutableStateOf(Color.Black) }
        val lightPage = when (place) {
            Place.Dashboard -> dashEdge.luminance() > 0.5f
            Place.Chart -> Theme.palette == "day" && !managing
            else -> Theme.ui == "day"
        }
        val editTools = place == Place.Dashboard && editor.editing
        val lightTop = lightPage && (menu != MenuShape.Rail || editTools)
        val screen = LocalView.current
        // (Android keeps it on only while this window can be seen.)
        // Only while charging: on battery, the screen turns off as usual.
        val charging = rememberCharging()
        DisposableEffect(screen, prefs.keepScreenOn, charging) {
            screen.keepScreenOn = prefs.keepScreenOn && charging
            onDispose { screen.keepScreenOn = false }
        }
        // The notification's Settings (OpenAsked): Settings opens at the section asked for.
        LaunchedEffect(openAsked.section) { if (openAsked.section != null) place = Place.Settings }
        SideEffect {
            (context as? Activity)?.window?.let { w ->
                val bars = WindowCompat.getInsetsController(w, screen)
                bars.isAppearanceLightStatusBars = lightTop
                bars.isAppearanceLightNavigationBars = lightPage && (menu != MenuShape.Bar || editTools)
            }
        }

        // A tap on the chart, the Chart page's or a dashboard tile's (tileTapMap, set for the tap):
        // the card opens (ChartTap.kt).
        val onMapTap by rememberUpdatedState { at: LatLng, wp: Int, hazard: Int ->
            tapChart(core, feed, mapState, card, timeline, routeEdit, drawer, density, place, tileTapMap[0], tileTapLayers[0], at, wp, hazard)
        }

        CardClearOfSpot(mapState, card, routeEdit, mapView, small)

        fun closeCard() = closeTapCard(feed, mapState, card, ::send)

        // ---- Crew overboard (FR-NAV-010, Mob.kt): the core marks and keeps it. Pressed on any chart
        // or dashboard tile, the Chart page opens with the way back, the boat and the mark in view.
        // Pressed again it does that, never moving the mark. ----
        val mob = mobOf(alarm)
        fun showMob() {
            place = Place.Chart
            chartsOpen = false
            layersOpen = false
            windBoxOpen = false
            stripOpen = false
            stripChoosing = false
            drawerOpen = false
            // The map goes to the mark instead of back from the card. With no position marked there's
            // nowhere to go: it goes back, and keeps following the boat if it was.
            val marked = mobAt(mob) != null
            if (marked) moved = null
            if (tapped != null) closeCard()
            timeline.close(::send)
            if (marked) mapState.startMobFit()
        }
        fun pressMob() {
            send(JSONObject().put("cmd", "mob_mark"))
            if (mob != null) showMob()
        }
        val mobSince = (mob?.opt("since") as? Number)?.toDouble() ?: 0.0
        LaunchedEffect(mobSince, alarm != null) {
            if (alarm == null || mobSince == vm.mobSeen) return@LaunchedEffect
            vm.mobSeen = mobSince
            if (mobSince != 0.0) showMob() else mapState.endMobFit(boat)
        }

        // A ship's card, as a tap on it opens it: from the alarm card, a watched row.
        fun showShip(mmsi: Long) {
            val pos = ships.objects().firstOrNull { it.optLong("mmsi") == mmsi }?.optJSONObject("position") ?: return
            place = Place.Chart
            chartsOpen = false
            onMapTap(LatLng(pos.optDouble("lat"), pos.optDouble("lon")), -1, -1)
            tappedShips = listOf(mmsi)
        }
        // From Storage's "On the chart": the chart, moved to it.
        fun showBounds(s: Double, w: Double, n: Double, e: Double) {
            place = Place.Chart
            chartsOpen = false
            following = false
            mapState.mobFit = false
            val m = map ?: return
            if (n - s < 1e-6 && e - w < 1e-6) {
                m.animateCamera(CameraUpdateFactory.newLatLngZoom(LatLng(s, w), kotlin.math.max(m.cameraPosition.zoom, 13.0)), 400)
            } else {
                val b = org.maplibre.android.geometry.LatLngBounds.Builder().include(LatLng(s, w)).include(LatLng(n, e)).build()
                m.animateCamera(CameraUpdateFactory.newLatLngBounds(b, with(density) { 60.dp.toPx() }.toInt()), 400)
            }
        }
        fun showRouteOnChart() {
            val pts = route.points
            if (pts.isEmpty()) { place = Place.Chart; return }
            showBounds(pts.minOf { it.latitude }, pts.minOf { it.longitude }, pts.maxOf { it.latitude }, pts.maxOf { it.longitude })
        }
        fun showTrack(id: String) {
            trackBounds(tracksJson, id)?.let { b -> showBounds(b[0], b[1], b[2], b[3]) } ?: run { place = Place.Chart }
        }
        fun showMarker(i: Int) {
            markers?.optJSONObject(i)?.let { mk -> showBounds(mk.optDouble("lat"), mk.optDouble("lon"), mk.optDouble("lat"), mk.optDouble("lon")) }
        }
        fun setWatching(mmsi: Long, on: Boolean) = drawer.setWatching(mmsi, on)
        // Downloads at once, the progress in the drawer: the charts around the spot,
        // as the chart manager would offer them for this view (what's on the screen, at most
        // 100 × 100 nm), centred on the spot (the boat may be off screen). As the desktop's.
        fun downloadChartsAround(lat: Double, lon: Double) {
            val b = (map ?: return).projection.visibleRegion.latLngBounds
            val c = kotlin.math.max(0.01, kotlin.math.cos(Math.toRadians(lat)))
            val ns = kotlin.math.min(100.0, (b.latitudeNorth - b.latitudeSouth) * 60)
            val ew = kotlin.math.min(100.0, (b.longitudeEast - b.longitudeWest) * 60 * c)
            val halfLat = ns / 2 / 60
            val halfLon = ew / 2 / 60 / c
            send(JSONObject().put("cmd", "charts_set_area").put("west", lon - halfLon).put("south", lat - halfLat)
                .put("east", lon + halfLon).put("north", lat + halfLat))
            send(JSONObject().put("cmd", "charts_get"))
        }
        fun answerOffer(yes: Boolean) {
            val o = charts.optJSONObject("offer")
            send(JSONObject().put("cmd", "charts_offer_dismiss"))
            if (yes && o != null) downloadChartsAround(o.optDouble("lat"), o.optDouble("lon"))
        }
        fun bannerAction() {
            when (charts.optString("action")) {
                "update" -> send(JSONObject().put("cmd", "charts_update_all"))
                "check" -> send(JSONObject().put("cmd", "charts_refresh"))
                // "get" or "review": the chart manager.
                else -> { closeCard(); place = Place.Chart; chartsOpen = true }
            }
        }
        val units = Units(settings, context)
        // The alarms: in the Chart page's drawer, and as cards over the dashboard (docs/10 §10.12:
        // its warnings are the boat's, whatever is on the screen).
        val alarmText = alarmWords(alarm, ships, timerState, units)
        fun silence() {
            android.util.Log.i("OpenWater", "alarm silenced from its card")
            send(JSONObject().put("cmd", "alarms_silence"))
        }
        fun ackAhead() = send(JSONObject().put("cmd", "ahead_ack"))
        fun showAheadDanger() {
            ahead?.optJSONArray("hazards").objects().firstOrNull { !it.optBoolean("acked") }?.let { h ->
                place = Place.Chart
                chartsOpen = false
                onMapTap(LatLng(h.optDouble("lat"), h.optDouble("lon")), -1, -1)
            }
        }
        // The ship the alarm's words are about, if they're about one.
        val alarmShip = run {
            val a = alarm?.optJSONObject("anchor")
            val anchorSounding = a != null && !a.isNull("alarm") && !a.optBoolean("silenced")
            alarm?.optJSONArray("ships")?.takeIf { it.length() > 0 && !anchorSounding }?.optLong(0)
        }
        val alarmsShown = alarmText != null || aheadWords(ahead) != null
        val alarmPanel: (@Composable () -> Unit)? = if (alarmsShown) ({
            AlarmPanel(alarmText, ahead, ::silence, { ackAhead() }, ::showAheadDanger, alarmShip?.let { mmsi -> { showShip(mmsi) } })
        }) else null

        // ---- The time shown (FR-UI-013): the core works everything out for it (clock_shift);
        // alarms and logs keep to the real time. Before now only on a dashboard with a graph, as
        // far back as its line goes; a year ahead at most. ----
        fun earliestTime() = if (place == Place.Dashboard) -feed.graphs.back else 0.0
        fun setTimeOffset(seconds: Double) = timeline.set(seconds, earliestTime(), ::send)
        fun scrubTo(seconds: Double) = timeline.scrub(seconds, earliestTime(), ::send)
        LaunchedEffect(feed.graphs.back) {
            if (timeOffset < earliestTime()) setTimeOffset(0.0)
        }
        // Another page: back to now, as the desktop's (a dashboard without a timeline tile would
        // be left gray with no way back).
        LaunchedEffect(place) {
            // (Only for a page changed: a new activity runs this again for the page it opens on.)
            if (place == vm.placeSeen) return@LaunchedEffect
            vm.placeSeen = place
            if (timeOffset != 0.0) setTimeOffset(0.0)
            // A card for the page left (a chart tile's, or the Chart page's); not one opened with
            // this page (an alarm's Show, from a dashboard: the ship's card closed at once).
            if (tapped != null && cardPlace != place) closeCard()
        }
        fun closeTimeline() = timeline.close(::send)
        // The time slider: along the Chart page's bottom, or filling a dashboard's timeline tile
        // (`inTile`: no close button, it stays). Both move the one time shown.
        // `wind`: whether the chart it's for shows the wind (or one on its dashboard).
        val timeBarFor: @Composable (Boolean, Boolean) -> Unit = { inTile, wind ->
            ChartTimeBar(feed, timeline, routeEdit, card, place, inTile, wind, ::send, onMapTap)
        }
        fun commitDrag(d: RouteDrag) {
            val m = map ?: return
            val ll = m.projection.fromScreenLocation(d.at)
            val cmd = JSONObject().put("lat", ll.latitude).put("lon", ll.longitude)
            when (d.kind) {
                "move" -> { send(cmd.put("cmd", "route_move").put("index", d.index)); selectedWp = d.index }
                "add" -> { send(cmd.put("cmd", "route_add")); selectedWp = route.points.size }
                else -> { send(cmd.put("cmd", "route_insert").put("index", d.index)); selectedWp = d.index }
            }
            dropped = d
        }

        BackHandler(enabled = tapped != null || place != Place.Chart || layersOpen || windBoxOpen || drawerOpen || chartsOpen) {
            when {
                place != Place.Chart -> place = Place.Chart
                chartsOpen -> chartsOpen = false
                // From the whole screen, first to its usual size.
                drawerFull != null -> drawerFull = null
                layersOpen -> layersOpen = false
                windBoxOpen -> windBoxOpen = false
                tapped != null -> closeCard()
                else -> drawer.closeBySailor()
            }
        }

        // The helm strip: the speed while the position is fresh, else why there's none; and the
        // route's. On the Chart page, and following a route in a chart tile.
        // Just started, its connections may still be on their way: no warning yet (else it warns
        // of this device's GPS before the boat's has connected).
        val starting = justStarted && boatInfo == null
        // What the strip shows, in order: the core's setting "chart.strip", per device, as on the
        // desktop; null: the defaults.
        val stripIds = settings.settingText("chart.strip").split(',').filter { it.isNotEmpty() }.ifEmpty { null }
        fun chooseStrip(ids: List<String>) =
            send(JSONObject().put("cmd", "settings_set").put("key", "chart.strip").put("value", ids.joinToString(",")))
        // Sitting still: no strip, so the chart is free for planning. It stays
        // while following a route, and with no position (it says why).
        val stripStill = boatInfo?.stale == false && !route.following && boatInfo?.moving != true
        LaunchedEffect(stripStill) { if (stripStill) stripOpen = false }
        // Choosing what the strip shows: Back ends it (after the handler above, so it goes first).
        BackHandler(enabled = stripChoosing) { stripChoosing = false }
        // Under the strip, or where it would be.
        val stripShown = !stripStill || stripChoosing
        val stripBottom = if (stripShown) routeEdit.barRect?.let { with(density) { it.bottom.toDp() } } else null
        FitMob(feed, mapState, card, mapView, top = stripBottom ?: (room.calculateTopPadding() + 8.dp), small = small)
        val helmStrip: @Composable (Modifier, Boolean) -> Unit = { modifier, wide ->
            ChartHelmStrip(modifier, wide, feed, strip, stripIds, starting, stripStill, ::chooseStrip)
        }

        // The tap card's content: what's at the spot tapped, on the Chart page or a dashboard's
        // chart tile (the desktop's window draws it for whichever chart was tapped).
        val tapCardContent: (@Composable () -> Unit)? = if (tapped != null) ({
            ChartTapCard(feed, card, routeEdit, timeline, place, small, watchedShips, ::setWatching, ::send, ::closeCard, ::askTide)
        }) else null

        // Always drawn from this one place, whichever way the screen is held: the map's view can
        // only be in one, and turning a phone doesn't start the app again.
        Box(Modifier.fillMaxSize().padding(frame)) {
            Box(
                Modifier.fillMaxSize().background(if (managing) DarkEdge else tm(0xFFF4F7FA))
                    .then(if (managing) Modifier.padding(room) else Modifier)
            ) {
                AndroidView(factory = { mapView }, modifier = Modifier.fillMaxSize().wheelZoom { mapState.mobFit = false; map })
                MapFadeOver(windShow.fade)
                val m = map
                if (place == Place.Chart && !chartsOpen && m != null && route.points.isNotEmpty()) {
                    RouteHandles(
                        m, route, selectedWp, { cameraTick }, with(density) { 70.dp.toPx() },
                        onPoint = { i -> route.points.getOrNull(i)?.let { onMapTap(it, i, -1) } },
                        onHazard = { h -> onMapTap(LatLng(h.optDouble("lat"), h.optDouble("lon")), -1, h.optInt("id")) },
                        onDrag = { drag = it },
                        onCommit = ::commitDrag,
                    )
                }
                when {
                    // Get charts (FR-ACQ-013): over the map, in place of its buttons and cards.
                    place == Place.Chart && chartsOpen && m != null -> ChartManager(
                        m, chartStyleLoaded?.first, charts, { core.chartsCoverageJson() }, cameraTick, idleTick, ::send,
                    )
                    place == Place.Chart -> ChartPageUi(
                        feed, mapState, card, timeline, routeEdit, drawer, trackSave, prefs, small, phone, room, lightTop, lag, units,
                        helm = helmStrip.takeIf { stripShown }, askedCard = tapCardContent, timeBar = timeBarFor,
                        alarms = alarmPanel, send = ::send, onMapTap = onMapTap, closeCard = ::closeCard,
                        bannerAction = ::bannerAction, answerOffer = ::answerOffer, chartsAround = ::downloadChartsAround, windUsed = ::windUsed,
                        openCharts = { chartsOpen = true }, pressMob = ::pressMob,
                    )
                    else -> {}
                }
                // The other pages reach the edges with their background, their contents inside them
                // (Settings and Storage see to it themselves).
                if (place != Place.Chart) Box(
                    Modifier.fillMaxSize().then(if (place == Place.Dashboard) Modifier.background(dashEdge).padding(room) else Modifier)
                ) { when {
                    place == Place.Settings -> SettingsPage(
                        prefs, phone, schema, settings, settingsState, ::send, room, openAsked,
                        mapLine = mapState.camera?.let { c ->
                            "zoom " + zoomShown(c.zoom) + "; " +
                                (if (courseUp) "course up" else "north up") +
                                ", turned ${Math.round(c.bearing)}°; " + (if (mapState.following) "following the boat" else "not following")
                        },
                    ) {
                        place = Place.Chart
                        chartsOpen = true
                    }
                    place == Place.Storage -> StoragePage(
                        storageState, settings, route, Units(settings, context), ::send, room,
                        onGetCharts = { place = Place.Chart; chartsOpen = true },
                        onShowRoute = ::showRouteOnChart,
                        onShowTrack = ::showTrack,
                        onShowMarker = ::showMarker,
                        // A dashboard: shown on the Dashboard page.
                        onShowDash = { id ->
                            send(JSONObject().put("cmd", "settings_set").put("key", "dashboards.shown").put("value", id))
                            place = Place.Dashboard
                        },
                        dashMade = vm.dashMade,
                    )
                    place == Place.Dashboard -> DashboardPage(
                        settings, boatValues, ::send, timeline = { wind -> timeBarFor(true, wind) },
                        DashFeed(chartsetName, settings, ownJson, boat, ships, shipsMap, route, markers, tracksJson, veilJson, vesselJson, alarm, dashTides, dashSky, timeOffset, dashCurrents, dashTimer,
                            picturesDir, pictureAdded,
                            onChartTap = { key, m, at, layers ->
                                tileTapMap[0] = m
                                tileTapLayers[0] = layers
                                onMapTap(at, -1, -1)
                                tileTapMap[0] = null
                                tileTapKey = key
                            },
                            // (Closing it is the tile's only while the card is in one.)
                            cardTile = tileTapKey, cardSpot = tapped.takeIf { tileTapKey.isNotEmpty() },
                            card = tapCardContent.takeIf { tileTapKey.isNotEmpty() },
                            onCardClose = { if (tileTapKey.isNotEmpty()) closeCard() },
                            phone = phone, editing = editor.editing, plan = plan, helm = helmStrip.takeIf { stripShown },
                            core = core, currentArrows = dashArrows, weatherBarbs = dashBarbs, weather = weather,
                            onWindUsed = ::windUsed,
                            alarmPanel = alarmPanel,
                            onRouteSettings = { routeSettingsOpen = true },
                            onRouteFollow = { on -> send(JSONObject().put("cmd", "route_follow").put("on", on)) },
                            tileViews = vm.tileViews, graphs = feed.graphs, onMob = ::pressMob),
                        editor = editor,
                        onEdge = { if (it != dashEdge) dashEdge = it },
                        onMade = { vm.dashMade = it },
                    )
                }
                // Alarms are the whole boat's: over the dashboard, above the menu. The test's over
                // any page, as it's started from Settings and is there to be seen as well as heard.
                // Somebody overboard too: a line that goes back to it.
                val testSounding = alarm?.optBoolean("test") == true
                val alarmsOver = alarmPanel.takeIf { place == Place.Dashboard || testSounding }
                if (place != Place.Chart && (alarmsOver != null || mob != null)) Surface(
                    shape = RoundedCornerShape(20.dp), color = LookRedFill, shadowElevation = 8.dp,
                    // (The dashboard is inside the edges already; the other pages see to them themselves.)
                    modifier = Modifier.align(Alignment.BottomCenter).then(if (place == Place.Dashboard) Modifier else Modifier.padding(room))
                        .padding(start = 12.dp, end = 12.dp, bottom = if (menu == MenuShape.MiniBottom) 0.dp else 12.dp).widthIn(max = 560.dp),
                ) {
                    Column {
                        val quietIn = mobQuietIn(mob)
                        if (quietIn != null) MobAlarmRow(quietIn, titled = true) { send(JSONObject().put("cmd", "mob_silence")) }
                        else if (mob != null) MobAwayRow(mob, units, ::showMob)
                        alarmsOver?.invoke()
                    }
                }
                }
                if (menu == MenuShape.Rail && place != Place.Chart && !editTools) Box(Modifier.fillMaxWidth().height(insetTop).background(DarkEdge))
                // Under the Chart page's helm strip, wherever it's canceled from.
                if (alarm?.optBoolean("mob_canceled") == true) MobUndoChip(
                    { send(JSONObject().put("cmd", "mob_undo")) },
                    // Between the buttons at the sides, however large the text: it never covers the life ring.
                    Modifier.align(Alignment.TopCenter).padding(top = room.calculateTopPadding() + 76.dp, start = 68.dp, end = 68.dp),
                )
                // The core's notice, a moment, at the bottom of any page.
                notice?.let { NoticeChip(it, Modifier.align(Alignment.BottomCenter).padding(room).padding(bottom = 24.dp, start = 16.dp, end = 16.dp)) }
                meteredAsk?.let { asked ->
                    val wind = asked.optString("cmd") == "weather_download"
                    fun yes() {
                        meteredAsk = null
                        // (`once` too with Always: the setting takes a moment.)
                        send(JSONObject(asked.toString()).put("once", true))
                    }
                    MeteredDialog(
                        // (The size is of the area the chart manager shows.)
                        meteredWords(asked.optString("cmd"), weather, if (chartsOpen) charts.optLong("get_size") else 0L, Units(settings, context)),
                        onOnce = ::yes,
                        onAlways = {
                            send(JSONObject().put("cmd", "settings_set").put("key", "downloads.metered").put("value", true))
                            yes()
                        },
                        onNo = {
                            meteredAsk = null
                            if (wind) windAskAfter = android.os.SystemClock.elapsedRealtime() + WindAskAgainMs
                        },
                    )
                }
                ChartDialogs(feed, card, routeEdit, trackSave, place, ::send, ::closeCard)
            }
        }

        // The chart manager is reached from Settings → Charts, and Settings stays lit while it's
        // open; any place, Chart too, closes it (the desktop's rail).
        val lit = if (managing) Place.Settings else place
        val pick: (Place) -> Unit = {
            // Dashboard again, on the dashboard: its controls, to edit or go to another one.
            if (it == Place.Dashboard && place == Place.Dashboard && !managing) editor.controlsAsked++
            chartsOpen = false
            place = it
        }
        if (editTools) when (menu) {
            // (The bar's or rail's place is the page's color then.)
            MenuShape.Bar -> Box(
                Modifier.align(Alignment.BottomCenter).fillMaxWidth().height(menuBarHeight() + insetBottom).background(dashEdge)
                    .padding(start = insetStart, end = insetEnd, bottom = insetBottom),
                contentAlignment = Alignment.Center,
            ) { EditTools(editor, column = false) }
            MenuShape.Rail -> Box(
                Modifier.align(Alignment.CenterStart).width(RailWidth + insetStart).fillMaxHeight().background(dashEdge).padding(start = insetStart),
                contentAlignment = Alignment.Center,
            ) { EditTools(editor, column = true) }
            MenuShape.MiniSide -> EditTools(editor, column = true, Modifier.align(Alignment.CenterStart).padding(start = insetStart + 12.dp))
            MenuShape.MiniBottom -> EditTools(editor, column = false, Modifier.align(Alignment.BottomCenter).padding(bottom = insetBottom + 4.dp))
        } else when (menu) {
            MenuShape.Bar -> PlacesBar(
                lit, pick, PaddingValues(start = insetStart, end = insetEnd, bottom = insetBottom), Modifier.align(Alignment.BottomCenter),
            )
            MenuShape.Rail -> PlacesRail(
                lit, pick, PaddingValues(start = insetStart, top = insetTop, bottom = insetBottom), Modifier.align(Alignment.CenterStart),
            )
            MenuShape.MiniSide -> PlacesMini(lit, pick, true, Modifier.align(Alignment.CenterStart).padding(start = insetStart + 12.dp))
            MenuShape.MiniBottom -> PlacesMini(lit, pick, false, Modifier.align(Alignment.BottomCenter).padding(bottom = insetBottom + 4.dp))
        }

        // The first run, or only its safety notice (once the settings are known: someone who has
        // used the app before may have accepted it), or only its Allow step (a restored device).
        // Over everything else but an alarm.
        val notice = FirstRun.step == 1 || (settings.length() > 0 && !settings.settingOn("app.notice_accepted") && !noticeAccepted)
        if (notice || FirstRun.step > 0 || FirstRun.allowAlone) StartScreens(
            notice, settingsState, settings, prefs, phone, ::send,
            alarm = if (alarmsShown) ({
                // (Without Show: the chart is behind these.)
                AlarmPanel(alarmText, ahead, ::silence, { ackAhead() }, null, null)
            }) else null,
            onAccept = {
                noticeAccepted = true
                send(JSONObject().put("cmd", "settings_set").put("key", "app.notice_accepted").put("value", true))
            },
            onCharts = { place = Place.Chart; chartsOpen = true },
        )

        // The map: the chart set's style, the boat, and the ring at a tapped spot.
        LaunchedEffect(Unit) {
            mapView.getMapAsync { m ->
                // A move cut off with the last map (turned, or the app left mid-fling) never came to rest.
                mapState.fingerOnMap = false
                m.cameraPosition = mapState.camera ?: CameraPosition.Builder().target(DEFAULT_VIEW).zoom(12.0).build()
                setUpChartMap(m)
                m.addOnMapClickListener { at -> onMapTap(at, -1, -1); true }
                m.addOnCameraMoveListener { cameraTick++; mapState.bearing = m.cameraPosition.bearing }
                // Moved by a finger: the card no longer moves the map for the spot; and a touch.
                m.addOnCameraMoveStartedListener { reason ->
                    if (reason == MapLibreMap.OnCameraMoveStartedListener.REASON_API_GESTURE) {
                        coverChecked = true
                        touched++
                        following = false
                        mapState.mobFit = false
                        moved?.followed = false
                        mapState.fingerOnMap = true
                    }
                }
                m.addOnCameraIdleListener {
                    idleTick++
                    mapState.fingerOnMap = false
                    mapState.camera = m.cameraPosition
                    mapState.bearing = m.cameraPosition.bearing
                    mapState.zoom = m.cameraPosition.zoom
                }
                mapReady = m
            }
        }
        // The style: the chart set, again whenever the core shows a new one (charts got, updated,
        // or compiled again), or the world map alone. Our layers go on top each time.
        val palette = Theme.palette
        LaunchedEffect(mapReady, chartsetName, palette) {
            val m = mapReady ?: return@LaunchedEffect
            val json = loadChartStyle(context, chartsetName, palette) ?: return@LaunchedEffect
            m.setStyle(Style.Builder().fromJson(json)) { style ->
                chartLayers = style.layers.map { it.id }
                tapSource = addAppLayers(style, context)
                boatSource = style.getSourceAs<GeoJsonSource>("boat")!!
                chartStyleLoaded = style to json
                map = m
            }
        }
    }

    // The map's lifecycle follows the activity's (MapLibre needs it told).
    FollowLifecycle(mapView) { mapState.dropView() }

    // The core's state five times a second (CoreFeed.kt). The parts only some screens need are
    // passed on while one of them shows.
    val stripWantsValues = settings.settingText("chart.strip").split(',').any { it == "depth" || it == "wind" }
    SideEffect {
        feed.wants = CoreFeed.Wants(
            storage = place == Place.Storage,
            dashboard = place == Place.Dashboard,
            settings = place == Place.Settings || FirstRun.step > 0,
            boatValues = place == Place.Dashboard || stripOpen || stripChoosing || stripWantsValues,
        )
    }
    // Only when the drawing changes: each change makes MapLibre draw a frame.
    LaunchedEffect(boatSource, ownJson) { ownJson?.let { boatSource?.setGeoJson(it) } }
    // A new map (the activity made again) with the Chart page's card open: its ring again.
    LaunchedEffect(tapSource) {
        val at = tapped?.takeIf { tileTapKey.isEmpty() } ?: return@LaunchedEffect
        tapSource?.setGeoJson(Point.fromLngLat(at.longitude, at.latitude))
    }
    LaunchedEffect(settings) {
        if (settings.length() == 0) return@LaunchedEffect
        // The strip's choice this device kept before the core did, moved there once.
        if (settings.settingText("chart.strip").isEmpty()) prefs.takeOldStrip()?.let { old ->
            send(JSONObject().put("cmd", "settings_set").put("key", "chart.strip").put("value", old))
        }
        val p = settings.settingText("display.palette").ifEmpty { "day" }
        if (p != Theme.palette) Theme.palette = p
    }
    LaunchedEffect(feed.notice) { feed.notice?.let { notice = it.text } }
    LaunchedEffect(route) { routeEdit.follow(route) }
    LaunchedEffect(feed.barbsDropped) { if (feed.barbsDropped > 0) askTick++ }
    LaunchedEffect(barbs) { if (barbs != null && windAsks.answered()) askTick++ }
    LaunchedEffect(ships) {
        // A watched ship the core has forgotten (20 minutes unheard) leaves the list.
        if (watchedShips.isNotEmpty()) {
            val left = watchedShips.filter { m -> ships.objects().any { it.optLong("mmsi") == m } }
            if (left.size != watchedShips.size) { watchedShips = left; if (openWatch !in left) openWatch = 0L }
        }
    }
    LaunchedEffect(markers) { if (tappedMarker >= (markers?.length() ?: 0)) tappedMarker = -1 }
    LaunchedEffect(suggest) { if (suggestStage(suggest) != "done") suggestReview = false }
    // The core's answers for the tapped spot, once they're for it.
    LaunchedEffect(tapped, askedSeq, feed.explain, feed.tide, feed.wind, feed.current) { card.take(feed) }

    // ---- The track just saved: saved at Stop with the name the core gave it, then shown to
    // keep or rename; or why it wasn't kept (too short, or the file couldn't be written). ----
    val trackStopped = feed.trackStopped
    LaunchedEffect(trackStopped) {
        val stop = trackStopped ?: return@LaunchedEffect
        val seq = stop.optLong("seq")
        if (seq == trackSave.stopTold) return@LaunchedEffect
        trackSave.stopTold = seq
        val id = stop.optString("id").takeIf { stop.has("id") && !stop.isNull("id") }
        if (id != null) trackNamedId = id
        else notice = stop.optString("error").takeIf { !stop.isNull("error") && it.isNotEmpty() }
            ?: "The track was too short to keep"
    }
    LaunchedEffect(trackStopAsked) { if (trackStopAsked) { delay(6000); trackStopAsked = false } }
    LaunchedEffect(notice) { if (notice != null) { delay(4000); notice = null } }
}

/**
 * The chart plain under the wind's colors (the desktop's plainWater, plainLand, plainShore and
 * plainNamesInk), and as charted: ChartLooks puts back all that the depths' looks don't, as the
 * chart's style has it (core/enc/src/style.rs).
 * Land is in the depth areas' layer, flagged "land" (the chart's style). The colors are worked
 * out for each area, though they're always the same: changed from one color for all to one for
 * each area, MapLibre draws the water black until it has made its tiles again. Land has no edge
 * of its own: a coarser chart's would show through a finer one's water, faintly. The shore, the
 * seawalls and piers with it, is thinner zoomed out, or narrow inlets close up. Of the names only
 * towns' and land's.
 */
internal const val PlainLooks = """{"background": {"paint": {"background-color": "#ffffff"}},
    "depare": {"paint": {"fill-color": ["case", ["has", "land"], "#1b1f24", "#ffffff"],
        "fill-outline-color": "rgba(0, 0, 0, 0)"}},
    "under": {"paint": {"fill-color": ["case", ["has", "land"], "#1b1f24", "#ffffff"]}},
    "coalne": {"paint": {"line-color": "#000000", "line-width": ["interpolate", ["linear"], ["zoom"], 5, 0.75, 9, 1.5]}},
    "structures-edge": {"paint": {"line-color": "#000000", "line-width": ["interpolate", ["linear"], ["zoom"], 5, 0.75, 9, 1.5]}},
    "names": {"paint": {"text-color": "#1b1f24", "text-halo-width": 2.4},
        "layout": {"text-field": ["match", ["get", "kind"], ["town", "land"], ["get", "name"], ""],
            "text-size": ["match", ["get", "kind"], "town", 15, 14],
            "text-font": ["match", ["get", "kind"], "town", ["literal", ["Noto Sans Bold"]], ["literal", ["Noto Sans Italic"]]]}}}"""
internal const val ChartLooks = """{"background": {"paint": {"background-color": "#d3d6d9"}},
    "coalne": {"paint": {"line-color": "#4d4031", "line-width": 1.2}},
    "structures-edge": {"paint": {"line-color": "#4d4031",
        "line-width": ["case", ["==", ["geometry-type"], "Polygon"], 1, 2]}},
    "names": {"paint": {"text-color": ["match", ["get", "kind"], "sea", "#2f5f8a", "land", "#6b5532", "#2b2f33"],
            "text-halo-width": 1.2},
        "layout": {"text-field": ["get", "name"],
            "text-size": ["match", ["get", "kind"], "town", 12, "sea", 12, "land", 11, 10],
            "text-font": ["match", ["get", "kind"], "town", ["literal", ["Noto Sans Regular"]],
                "landmark", ["case", ["get", "conspicuous"], ["literal", ["Noto Sans Bold"]], ["literal", ["Noto Sans Regular"]]],
                ["literal", ["Noto Sans Italic"]]]}}}"""

/** The tides layer is on and the chart zoomed in: soundings include the tide. */
internal fun tideInSoundings(settings: JSONObject, map: MapLibreMap?): Boolean =
    settings.settingOn("map.tides") && (map?.cameraPosition?.zoom ?: 0.0) >= TideMinZoom

/** Whether the core found purple depths in the chart's view (FR-ENV-004), for their message. */
internal fun purpleDepthsShown(chartTide: JSONObject?): Boolean = chartTide?.optBoolean("depths_shown") == true

/** The station the tap card's "Tide here" names, for the soundings too. */
internal fun tideStation(tide: JSONObject?): String? = tide?.optString("chosen")?.takeIf { it.isNotEmpty() && !tide.isNull("chosen") }

/**
 * Sets {layer id: {"paint": {..}, "layout": {..}}} on the style's layers; each value is a
 * MapLibre expression, as JSON.
 */
internal fun applyLooks(style: Style, looks: JSONObject) {
    for (id in looks.keys()) {
        val layer = style.getLayer(id) ?: continue
        val parts = looks.getJSONObject(id)
        val values = buildList<PropertyValue<*>> {
            // An expression (a JSON list) as nested Java arrays, which MapLibre's native side reads
            // as it reads a style's JSON; a plain value (a color, a number) as it is. Not
            // Expression.raw: its converter takes every list for an expression, so a match's list
            // of labels (["match", ["get", "watlev"], [1, 2, 4, 5], ...]) failed ("Expected string
            // but found number").
            fun value(v: Any): Any = if (v is JSONArray) javaValue(v)!! else v
            parts.optJSONObject("paint")?.let { paint ->
                for (name in paint.keys()) add(PaintPropertyValue(name, value(paint.get(name))))
            }
            parts.optJSONObject("layout")?.let { layout ->
                for (name in layout.keys()) add(LayoutPropertyValue(name, value(layout.get(name))))
            }
        }
        layer.setProperties(*values.toTypedArray())
    }
}

/**
 * JSON as the plain Java values MapLibre's native side converts: lists as Object[], objects as
 * maps.
 */
private fun javaValue(v: Any?): Any? = when (v) {
    is JSONArray -> Array(v.length()) { javaValue(v.get(it)) }
    is JSONObject -> HashMap<String, Any?>().also { m -> for (k in v.keys()) m[k] = javaValue(v.get(k)) }
    JSONObject.NULL -> null
    else -> v
}


/**
 * The wind and the current at a tapped spot, at the time shown (the desktop's askWind,
 * askCurrent): the current only where its arrows are drawn, a station within half an arrow;
 * the wind at a route point when the boat gets there (`arrival`).
 */
internal fun askSpot(core: Core, at: LatLng, reachM: Double, currents: Boolean, zoom: Double, offset: Double, arrival: Double?) {
    val wind = JSONObject().put("cmd", "wind_at").put("lat", at.latitude).put("lon", at.longitude)
    arrival?.let { wind.put("at", it) }
    sendToCore(core, wind)
    if (currents && zoom >= CurrentArrowZoom && reachM > 0) {
        val day = tideDay(offset)
        sendToCore(
            core,
            JSONObject().put("cmd", "current_at").put("lat", at.latitude).put("lon", at.longitude)
                .put("reach_m", reachM * 2.6).put("from", day.first).put("to", day.second),
        )
    }
}

/** A route point tapped: when the boat gets there (its arrival), else null. */
internal fun windArrival(route: RouteInfo, selectedWp: Int, at: LatLng, plan: JSONObject?): Double? {
    val p = route.points.getOrNull(selectedWp) ?: return null
    if (kotlin.math.abs(p.latitude - at.latitude) > 1e-9 || kotlin.math.abs(p.longitude - at.longitude) > 1e-9) return null
    return (plan?.optJSONArray("arrivals")?.opt(selectedWp) as? Number)?.toDouble()?.takeIf { it > 0 }
}

/**
 * The tide's day: a day either side of the time shown, on whole 10 minutes, as the desktop asks.
 */
internal fun tideDay(offset: Double = 0.0): Pair<Long, Long> {
    val shown = Math.round((System.currentTimeMillis() / 1000.0 + offset) / 600.0) * 600
    return (shown - 86_400) to (shown + 86_400)
}

/** The map still where the card put it (not panned or zoomed since). */
internal fun sameView(a: CameraPosition, b: CameraPosition): Boolean {
    val at = a.target ?: return false
    val bt = b.target ?: return false
    return at.distanceTo(bt) < 2.0 && kotlin.math.abs(a.zoom - b.zoom) < 0.01
}

/**
 * The card's actions, as the desktop's: on a hazard's spot, the hazard with Ack; on a route
 * point's, its number, the figures from the boat, and Delete; anywhere else, "+ Route point" (not
 * while following) and "Marker".
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun RouteActions(
    tapped: LatLng?,
    route: RouteInfo,
    selectedWp: Int,
    selectedHazard: Int,
    extras: JSONObject,
    units: Units,
    onAdd: (LatLng) -> Unit,
    onDelete: (Int) -> Unit,
    onAck: (Int) -> Unit,
    onDropMarker: (LatLng) -> Unit,
    dropMarker: Boolean = true,
) {
    val at = tapped ?: return
    fun same(a: Double, b: Double) = kotlin.math.abs(a - b) < 1e-9
    val hazard = route.hazards.firstOrNull {
        it.optInt("id") == selectedHazard && same(it.optDouble("lat"), at.latitude) && same(it.optDouble("lon"), at.longitude)
    }
    val wp = route.points.getOrNull(selectedWp)?.takeIf { same(it.latitude, at.latitude) && same(it.longitude, at.longitude) }
    when {
        hazard != null -> HazardBox(hazard) { onAck(hazard.optInt("id")) }
        wp != null -> {
            RoutePointFigures(
                selectedWp, route.points.size, extras.optJSONObject("tap_from_boat"),
                (extras.opt("sog_knots") as? Number)?.toDouble(), units,
            )
            if (!route.following) BarButton("Delete", null, Ink, { onDelete(selectedWp) })
        }
        // A marker here too: what it marks is picked first.
        else -> FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            // Short, so both fit on one line: the same words to start a route
            // or add to one, and the marker's own mark.
            if (!route.following) DrawerButton("Route point", ButtonLook.Main, { onAdd(at) }, icon = AppIcons.ZoomIn)
            if (dropMarker) DrawerButton("Marker", ButtonLook.Plain, { onDropMarker(at) }, icon = AppIcons.Pin)
        }
    }

}
