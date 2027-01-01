package com.openwaterplotter.chartplotter

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.conflate
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import org.maplibre.android.camera.CameraPosition
import org.maplibre.android.camera.CameraUpdateFactory
import org.maplibre.android.geometry.LatLng
import org.maplibre.android.maps.MapView
import uniffi.chartcore_uniffi.Core
import uniffi.chartcore_uniffi.depthRestyle

// What the Chart page's map does by itself as the state changes: the camera following
// the boat, and the layers drawn from the core's answers. No UI: effects only, kept by AppScreen.

/** The camera on the boat while following it. */
@Composable
internal fun FollowBoat(feed: CoreFeed, mapState: ChartMapState, card: TapCardState, mapView: MapView, courseUp: Boolean, chartsOpen: Boolean) {
    val context = LocalContext.current
    val boat by feed::boat
    val boatInfo by feed::boatInfo
    val map by mapState::map
    var following by mapState::following
    var shownCourse by mapState::shownCourse
    var centred by mapState::centred
    val coveredNow by mapState::coveredNow
    var covered by mapState::covered
    val idleTick by mapState::idleTick
    val tapped by card::tapped
    // ---- Following the boat: the camera on it, north up, or turned by its course (course up). The
    // course shown moves a third of the way to the one read at each reading (a tack turns the map
    // smoothly, a noisy course doesn't shake it). Course up, zoomed in, the boat sits lower, so
    // more of what's ahead shows: in the middle at zoom 12 and out, a quarter
    // of the way up from the bottom at 15 and in. ----
    // What covers the map, once it has stopped changing (the drawer slides). Not while a
    // tapped spot's card is open: the map stays still for a spot in view.
    LaunchedEffect(coveredNow, tapped != null) {
        if (tapped != null) return@LaunchedEffect
        delay(200)
        covered = coveredNow
    }
    // Get charts takes its area from the map's corners: north up (course up had turned them, and it
    // said there were no charts here), and nothing kept clear for a drawer that isn't there.
    LaunchedEffect(map, chartsOpen) {
        val m = map?.takeIf { chartsOpen } ?: return@LaunchedEffect
        shownCourse = null
        m.cancelTransitions()
        m.moveCamera(CameraUpdateFactory.newCameraPosition(CameraPosition.Builder(m.cameraPosition).bearing(0.0).padding(0.0, 0.0, 0.0, 0.0).build()))
    }
    // The same once the map has stopped, not following (then it's part of following it). Stopped a
    // while: "idle" also comes as one move takes over from another, and setting the zoom then
    // would stop the new one (a card's move, whose spot must stay under it).
    LaunchedEffect(map, idleTick, following, chartsOpen) {
        val m = map?.takeIf { !following && !chartsOpen } ?: return@LaunchedEffect
        delay(500)
        val z = m.cameraPosition.zoom
        val to = notJustUnder(z)
        if (to != z) {
            android.util.Log.i("OpenWater", "zoom $z to $to")
            m.moveCamera(CameraUpdateFactory.zoomTo(to))
        }
    }
    LaunchedEffect(map, following, courseUp, boat?.lat, boat?.lon, boatInfo?.orientationDeg, chartsOpen, covered) {
        val m = map ?: return@LaunchedEffect
        val b = boat ?: return@LaunchedEffect
        if (!following || chartsOpen) return@LaunchedEffect
        val read = boatInfo?.orientationDeg
        val course = if (!courseUp || read == null) 0.0 else {
            val was = shownCourse ?: read
            val turn = ((read - was + 540) % 360) - 180
            ((was + turn / 3) % 360 + 360) % 360
        }
        shownCourse = if (courseUp && read != null) course else null
        val first = !centred
        val zoom = followZoom(m.cameraPosition.zoom, centred)
        centred = true
        val under = minOf(covered.bottom, mapView.height * 6 / 10)
        val below = if (courseUp) (mapView.height - under) * 0.25 * ((zoom - 12) / 3).coerceIn(0.0, 1.0) else 0.0
        // Where that puts the boat; under the drawer's card (a wide screen), to the right of it.
        val boatX = mapView.width / 2f
        val boatY = ((mapView.height - under) / 2 + below).toFloat()
        val clear = 36 * context.resources.displayMetrics.density
        val beside = covered.card?.takeIf {
            boatX > it.left - clear && boatX < it.right + clear && boatY > it.top - clear && boatY < it.bottom + clear && it.right < mapView.width * 0.7f
        }?.right ?: 0f
        // The padding goes in the position: one built from the map's carries its own, which
        // would win over setPadding's.
        val to = CameraUpdateFactory.newCameraPosition(
            CameraPosition.Builder(m.cameraPosition).target(LatLng(b.lat, b.lon)).bearing(course).zoom(zoom)
                .padding(beside.toDouble(), 2 * below, 0.0, under.toDouble()).build()
        )
        // The first time at once: the map can be anywhere, and a glide across a coast or an
        // ocean loads every chart on the way.
        if (first) m.moveCamera(to) else m.easeCamera(to, 900, false)
    }
}

/**
 * What's still catching up with the time shown: the chart's note (null: none) and whether the
 * wind's box shows its spinner.
 */
internal class Lag(val words: String?, val wind: Boolean)

/**
 * The layers on the Chart page's map, asked of the core and drawn as its answers come.
 * `askTide` asks again for the tap card's tide.
 */
@Composable
internal fun ChartLayerEffects(
    core: Core, feed: CoreFeed, mapState: ChartMapState, card: TapCardState, timeline: TimelineState,
    routeEdit: RouteEditState, mapView: MapView, place: Place, watchedShips: List<Long>, openWatch: Long,
    askTide: (LatLng) -> Unit,
): Lag {
    val context = LocalContext.current
    val density = LocalDensity.current
    val settings by feed::settings
    val boat by feed::boat
    val route by feed::route
    val plan by feed::plan
    val ghost by feed::ghost
    val markers by feed::markers
    val weather by feed::weather
    val chartTide by feed::chartTide
    val currents by feed::currents
    val barbs by feed::barbs
    val alongSeq by feed::alongSeq
    val ships by feed::ships
    val shipsMap by feed::shipsMap
    val ahead by feed::ahead
    val aheadAtMs by feed::aheadAtMs
    val veilJson by feed::veilJson
    val tracksJson by feed::tracksJson
    val trackRecording by feed::trackRecording
    val map by mapState::map
    val mapReady by mapState::ready
    val chartStyleLoaded by mapState::styleLoaded
    val chartLayers by mapState::chartLayers
    val idleTick by mapState::idleTick
    var askTick by mapState::askTick
    val windAsks = mapState.windAsks
    val windShow = mapState.windShow
    val tapped by card::tapped
    val tide by card::tide
    val tideOpen by card::tideOpen
    val currentOpen by card::currentOpen
    val currentHere by card::currentHere
    val tapReachM by card::tapReachM
    val tapLayers by card::layers
    var tideDismissed by card::tideDismissed
    var timelineOpen by timeline::open
    var timeOffset by timeline::offset
    var timeFine by timeline::fine
    var touched by timeline::touched
    var windAlong by timeline::windAlong
    val selectedWp by routeEdit::selectedWp
    val selectedHazard by routeEdit::selectedHazard
    val drag by routeEdit::drag
    var dropped by routeEdit::dropped

    // The chart's depths in the user's unit, and its shades by the safety depth (FR-CHT-003):
    // the looks the core works out (enc::style::depth_restyle), set on the loaded layers in
    // place, as the desktop restyles them, so nothing reloads.
    val depthUnit = settings.settingText("units.depth")
    val safetyDepth = settings.settingNumber("boat.safety_depth")
    // With the tides layer on, zoomed in: the tide at the time shown in the soundings (FR-ENV-004),
    // in steps of 3 cm so the map is redone only when something could change.
    val tideM = chartTide?.optDouble("height_m")?.takeIf { it.isFinite() && tideInSoundings(settings, map) && !windShow.plain }
        ?.let { Math.round(it / 0.03) * 0.03 }
    val plainChart = windShow.plain
    LaunchedEffect(chartStyleLoaded, depthUnit, safetyDepth, tideM, plainChart) {
        val (style, json) = chartStyleLoaded ?: return@LaunchedEffect
        if (!style.isFullyLoaded) return@LaunchedEffect
        applyLooks(style, JSONObject(Theme.hexes(depthRestyle(json, depthUnit, safetyDepth, tideM))))
        // Under the wind's colors: the water and land one flat color each, so a
        // band reads the same all over the water, plainly darker on land.
        if (plainChart) applyLooks(style, JSONObject(Theme.hexes(PlainLooks)))
        else applyLooks(style, JSONObject(Theme.hexes(ChartLooks)))
    }

    // The stripes on a coarser chart's water (FR-CHT-011); under the wind's colors they're hidden
    // with the rest.
    LaunchedEffect(chartStyleLoaded, mapReady, idleTick, feed.chartsetName, plainChart) {
        val m = mapReady ?: return@LaunchedEffect
        delay(150)
        askEnlarged(core, m, HomeView, plainChart)
    }
    val stripes = stripesOpacity(feed.enlarged?.optJSONObject(HomeView))
    LaunchedEffect(chartStyleLoaded, stripes) {
        val style = chartStyleLoaded?.first?.takeIf { it.isFullyLoaded } ?: return@LaunchedEffect
        stripesOn(style, stripes)
    }

    // ---- The layers (the Layers button) ----
    val tidesOn = settings.settingOn("map.tides")
    LaunchedEffect(tidesOn) { if (!tidesOn) tideDismissed = false }
    val currentsOn = settings.settingOn("map.currents")
    val aisOn = settings.settingOn("map.ais")
    val windDrawn = windShown(settings)
    val windStyle = windStyleOf(settings)
    val plain = windShow.plain
    LaunchedEffect(chartStyleLoaded, tidesOn, plain) {
        // Read before the style is looked at, here and wherever reading takes a moment: the chart may
        // be loaded again meanwhile (in its night colors, at start), and drawing on the one it
        // replaced closes the app.
        val stations = if (tidesOn && !plain) TideStations.get(core) else null
        val style = chartStyleLoaded?.first?.takeIf { it.isFullyLoaded } ?: return@LaunchedEffect
        showTideStations(style, stations)
    }
    LaunchedEffect(chartStyleLoaded, aisOn, shipsMap) {
        val style = chartStyleLoaded?.first?.takeIf { it.isFullyLoaded } ?: return@LaunchedEffect
        showShips(style, if (aisOn) shipsMap ?: NoFeatures else NoFeatures)
    }
    LaunchedEffect(chartStyleLoaded, ghost, timeOffset) {
        val style = chartStyleLoaded?.first?.takeIf { it.isFullyLoaded } ?: return@LaunchedEffect
        showBoatGhost(style, ghost.takeIf { timeOffset != 0.0 })
    }
    // The veil where there are no charts; none under the wind's colors (the desktop's).
    LaunchedEffect(chartStyleLoaded, veilJson, plain) {
        val style = chartStyleLoaded?.first?.takeIf { it.isFullyLoaded } ?: return@LaunchedEffect
        showVeil(style, veilJson.takeIf { !plain })
    }
    // The tracks, and the tail from the newest recorded point to the boat.
    LaunchedEffect(chartStyleLoaded, tracksJson) {
        val style = chartStyleLoaded?.first?.takeIf { it.isFullyLoaded } ?: return@LaunchedEffect
        showTracks(style, tracksJson)
    }
    LaunchedEffect(chartStyleLoaded, trackRecording?.optJSONArray("last")?.toString(), boat) {
        val style = chartStyleLoaded?.first?.takeIf { it.isFullyLoaded } ?: return@LaunchedEffect
        showTrackTail(style, trackRecording?.optJSONArray("last"), boat)
    }
    // Somebody overboard: the mark, and the line to it.
    val mobMark = mobAt(mobOf(feed.alarm))
    LaunchedEffect(chartStyleLoaded, mobMark, boat.takeIf { mobMark != null }) {
        val style = chartStyleLoaded?.first?.takeIf { it.isFullyLoaded } ?: return@LaunchedEffect
        showMob(style, mobMark, boat)
    }
    // The watched ships' brackets.
    LaunchedEffect(chartStyleLoaded, aisOn, ships, watchedShips, openWatch) {
        val style = chartStyleLoaded?.first?.takeIf { it.isFullyLoaded } ?: return@LaunchedEffect
        showWatched(style, if (aisOn) ships else null, watchedShips, openWatch)
    }
    // The dangers ahead: again at each look of the core's, and each second while there's a
    // countdown (the boat's course turns the corridor as the state comes, five times a second).
    LaunchedEffect(chartStyleLoaded, ahead, boat) {
        val style = chartStyleLoaded?.first?.takeIf { it.isFullyLoaded } ?: return@LaunchedEffect
        while (true) {
            showAhead(style, ahead, boat, (System.currentTimeMillis() - aheadAtMs) / 1000.0)
            if (ahead?.optJSONArray("hazards").objects().isEmpty()) break
            delay(1000)
        }
    }
    // Where the map is, once it has settled, for "Download charts?" (charts_map_view): the core
    // offers charts where NOAA has more detailed ones than this device. Once at start too.
    LaunchedEffect(idleTick, mapReady) {
        val m = mapReady ?: return@LaunchedEffect
        delay(1000)
        val c = m.cameraPosition
        val t = c.target ?: return@LaunchedEffect
        sendToCore(core, JSONObject().put("cmd", "charts_map_view").put("lat", t.latitude).put("lon", t.longitude).put("zoom", c.zoom))
    }
    LaunchedEffect(chartStyleLoaded, plain, chartLayers) {
        val style = chartStyleLoaded?.first?.takeIf { it.isFullyLoaded } ?: return@LaunchedEffect
        setChartPlain(style, chartLayers, plain)
    }
    // Asked again after the view settles, as the time moves (four times a second at most), and
    // each minute; and when a layer is turned on or off.
    LaunchedEffect(idleTick) { delay(400); askTick++ }
    // As the time moves (a drag, Play): four times a second at most, not only once it stops (the
    // wind popped in only when Play ended). Conflated, so it
    // throttles rather than debounces.
    LaunchedEffect(Unit) {
        snapshotFlow { timeOffset }.drop(1).conflate().collect { askTick++; delay(250) }
    }
    // A new forecast (a download's piece arrived): the wind asked for again.
    LaunchedEffect(weather.optJSONObject("forecast")?.toString()) { askTick++ }
    LaunchedEffect(Unit) { while (true) { delay(60_000); askTick++ } }
    // (The wind only while this chart is on the screen: what's said about the forecast shown is the
    // chart's that asked last, so not this one's while a dashboard's chart shows the wind.)
    val onChart = place == Place.Chart
    LaunchedEffect(askTick, chartStyleLoaded, tidesOn, currentsOn, windDrawn, onChart, plain, settings.settingText("map.wind_model"), tideStation(tide)) {
        val m = map ?: return@LaunchedEffect
        val zoom = m.cameraPosition.zoom
        requestLayers(core, m, HomeView, currentsOn && !plain, tidesOn, tideStation(tide), windDrawn, onChart, windAsks, mapState.tideAsks)
        // The tap card's tide follows the time too.
        tapped?.let { at ->
            askTide(at)
            askSpot(core, at, tapReachM, (tapLayers ?: settings).settingOn("map.currents"), zoom, timeOffset, windArrival(route, selectedWp, at, plan))
        }
    }
    LaunchedEffect(chartStyleLoaded, currents, currentsOn, plain) {
        val m = map ?: return@LaunchedEffect
        val json = if (currentsOn && !plain && currents != null) {
            withContext(Dispatchers.Default) { runCatching { core.currentArrowsJson(HomeView) }.getOrNull() }
        } else null
        val style = chartStyleLoaded?.first?.takeIf { it.isFullyLoaded } ?: return@LaunchedEffect
        showCurrentArrows(style, m, json, with(density) { 34.dp.toPx() })
    }
    val bandKn = Units(settings, context).windBandKn
    WindOnMap(
        windShow, mapView, map, chartStyleLoaded?.first?.takeIf { it.isFullyLoaded }, core, HomeView, barbs, windDrawn, windStyle, bandKn,
    )

    // ---- Not up to date: each answer says what time it's for. While what's
    // drawn isn't for the time shown (the timeline moved, a forecast arriving, a slow device), a
    // spinner on the wind's box and a note on the chart, after half a second so a quick update
    // doesn't flicker. ----
    val shownAt = System.currentTimeMillis() / 1000.0 + timeOffset
    fun behind(answer: JSONObject?): Boolean = answer == null || kotlin.math.abs(answer.optDouble("at") - shownAt) > 120
    val zoomNow = mapState.zoom
    val lagging = buildList {
        if (windDrawn && onChart && behind(barbs)) add("wind" to barbs)
        if (currentsOn && !plain && zoomNow >= CurrentArrowZoom && behind(currents)) add("currents" to currents)
        if (tidesOn && !plain && zoomNow >= TideMinZoom && behind(chartTide)) add("tide depths" to chartTide)
    }
    // The wind box's spinner after half a second; the note on the chart only after 5 s (one
    // that comes and goes during Play can't be read, nor its time compared),
    // saying which time what's drawn is for.
    var updating by remember { mutableStateOf(false) }
    var noteDue by remember { mutableStateOf(false) }
    LaunchedEffect(lagging.isEmpty()) {
        if (lagging.isEmpty()) { updating = false; noteDue = false; return@LaunchedEffect }
        delay(500)
        updating = true
        delay(4500)
        noteDue = true
    }
    val words = if (!noteDue || lagging.isEmpty()) null else {
        val names = lagging.map { it.first }
        val list = if (names.size == 1) names[0] else names.dropLast(1).joinToString(", ") + " and " + names.last()
        val old = lagging.firstNotNullOfOrNull { it.second?.optDouble("at")?.takeIf { a -> a.isFinite() && a > 0 } }
        val verb = if (names.size == 1 && names[0] == "wind") "is" else "are"
        old?.let { "The ${list} shown $verb for ${Units(settings, context).clock(it)} (still updating)" }
            ?: "Still loading the $list…"
    }
    val windLags = updating && lagging.any { it.first == "wind" }
    // The wind where the boat will be, for the timeline's band: while it's open with the wind on.
    LaunchedEffect(timelineOpen, windDrawn, route, weather.optJSONObject("forecast")?.optDouble("made_unix"), askTick / 2) {
        if (!timelineOpen || !windDrawn) { windAlong = null; return@LaunchedEffect }
        val c = map?.cameraPosition?.target ?: return@LaunchedEffect
        sendToCore(core, JSONObject().put("cmd", "wind_along").put("lat", c.latitude).put("lon", c.longitude))
    }
    LaunchedEffect(alongSeq, timelineOpen) {
        if (timelineOpen && alongSeq > 0) windAlong = withContext(Dispatchers.Default) { runCatching { JSONArray(core.windAlongJson()) }.getOrNull() }
    }
    // Some minutes without a touch (Settings → display.time_return_minutes, 5 at first): back to now.
    LaunchedEffect(timelineOpen, touched, timeOffset != 0.0) {
        if (!timelineOpen && timeOffset == 0.0) return@LaunchedEffect
        delay((settings.settingNumber("display.time_return_minutes") * 60_000).toLong())
        timelineOpen = false
        timeFine = false
        if (timeOffset != 0.0) {
            timeOffset = 0.0
            sendToCore(core, JSONObject().put("cmd", "clock_shift").put("seconds", 0.0))
        }
    }

    LaunchedEffect(chartStyleLoaded, route, selectedWp, selectedHazard, drag, dropped, idleTick) {
        val style = chartStyleLoaded?.first ?: return@LaunchedEffect
        val m = map ?: return@LaunchedEffect
        if (!style.isFullyLoaded) return@LaunchedEffect
        showRoute(style, m, route, selectedWp, selectedHazard, drag ?: dropped, with(density) { 70.dp.toPx() })
    }
    LaunchedEffect(chartStyleLoaded, markers) {
        val style = chartStyleLoaded?.first ?: return@LaunchedEffect
        if (style.isFullyLoaded) showMarkers(style, markers)
    }
    // A drop the core refused (it can't be edited while following): not shown for long.
    LaunchedEffect(dropped) {
        if (dropped != null) {
            delay(1500)
            dropped = null
        }
    }

    // A current on the card, or the tide's diagram: the timeline opens, to move the time and watch
    // it change (the desktop's).
    val timeCard = (currentHere != null && currentOpen) || (tideOpen && tapped != null && tideStation(tide) != null)
    LaunchedEffect(timeCard) {
        if (timeCard && place == Place.Chart && !timelineOpen) { timelineOpen = true; touched++ }
    }
    // The height moves on, and the day ends: the tide asked again each minute while shown.
    LaunchedEffect(tapped) {
        val at = tapped ?: return@LaunchedEffect
        while (true) {
            delay(60_000)
            askTide(at)
        }
    }
    return Lag(words, windLags)
}
