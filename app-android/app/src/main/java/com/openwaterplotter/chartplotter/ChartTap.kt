package com.openwaterplotter.chartplotter

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import org.maplibre.geojson.FeatureCollection
import org.maplibre.geojson.Point
import org.json.JSONObject
import org.maplibre.android.camera.CameraPosition
import org.maplibre.android.camera.CameraUpdateFactory
import org.maplibre.android.geometry.LatLng
import org.maplibre.android.maps.MapLibreMap
import org.maplibre.android.maps.MapView
import uniffi.chartcore_uniffi.Core

// A tap on a chart and its card: what's within a finger's reach, the core asked about
// the spot, the map moved so the card doesn't cover it, and moved back as the card closes.

/**
 * Ships moored or anchored aren't drawn, nor tapped, zoomed out further than this (the desktop's).
 */
private const val StillShipsMinZoom = 9.0

/**
 * A tap at `at` on the Chart page's map, or on a dashboard's chart tile (`tile`, with its own
 * `tileLayers`); `wp` and `hazard` the route point or hazard tapped (-1: none).
 */
internal fun tapChart(
    core: Core, feed: CoreFeed, mapState: ChartMapState, card: TapCardState, timeline: TimelineState,
    routeEdit: RouteEditState, drawer: DrawerState, density: Density, place: Place,
    tile: MapLibreMap?, tileLayers: JSONObject?, at: LatLng, wp: Int, hazard: Int,
) {
    val settings = feed.settings
    val markers = feed.markers
    val ships = feed.ships
    val boat = feed.boat
    val route = feed.route
    val plan = feed.plan
    val map = mapState.map
    val tapSource = mapState.tapSource
    val timeOffset = timeline.offset
    var tileTapKey by card::tileKey
    var tapLayers by card::layers
    var cardPlace by card::place
    var tappedMarker by card::tappedMarker
    var tappedShips by card::tappedShips
    var boatTapped by card::boatTapped
    var tapped by card::tapped
    var coverChecked by card::coverChecked
    var tapReachM by card::tapReachM
    var tideStationChosen by card::tideStationChosen
    var tideReachM by card::tideReachM
    var askedSeq by card::askedSeq
    var selectedWp by routeEdit::selectedWp
    var selectedHazard by routeEdit::selectedHazard
    var layersOpen by drawer::layersOpen
    var windBoxOpen by drawer::windBoxOpen
    val tileMap = tile
    val m = tileMap ?: map ?: return
    if (place != Place.Chart && tileMap == null) return
    tileTapKey = ""
    tapLayers = if (tileMap != null) tileLayers else null
    val layers = tapLayers ?: settings
    cardPlace = place
    selectedWp = wp
    selectedHazard = hazard
    // A marker within a finger's reach (not when a route point or hazard was the target).
    val point = m.projection.toScreenLocation(at)
    val reachPx = with(density) { FingerRadius.toPx() } * 1.4f
    tappedMarker = if (wp < 0 && hazard < 0) markerAt(m, markers, point, reachPx) else -1
    // Ships drawn within a finger's reach, nearest first: the ship, or with the timeline
    // ahead its ghost; still ones aren't drawn zoomed out.
    tappedShips = if (wp >= 0 || hazard >= 0 || !layers.settingOn("map.ais")) emptyList() else {
        val hideStill = m.cameraPosition.zoom < StillShipsMinZoom
        ships.objects().mapNotNull { s ->
            if (hideStill && s.optBoolean("still") && s.isNull("alarm")) return@mapNotNull null
            val marks = listOfNotNull(s.optJSONObject("position"), s.optJSONObject("ghost")?.takeIf { timeOffset > 0 })
            val d = marks.minOfOrNull { p ->
                val q = m.projection.toScreenLocation(LatLng(p.optDouble("lat"), p.optDouble("lon")))
                kotlin.math.hypot((q.x - point.x).toDouble(), (q.y - point.y).toDouble())
            } ?: return@mapNotNull null
            if (d < reachPx) d to s.optLong("mmsi") else null
        }.sortedBy { it.first }.map { it.second }
    }
    boatTapped = wp < 0 && hazard < 0 && boat?.let { b ->
        val q = m.projection.toScreenLocation(LatLng(b.lat, b.lon))
        kotlin.math.hypot((q.x - point.x).toDouble(), (q.y - point.y).toDouble()) < reachPx
    } == true
    tapped = at
    layersOpen = false
    windBoxOpen = false
    coverChecked = false
    // (A tile has its own ring at the spot, and moves its own map.)
    if (tileMap == null) tapSource?.setGeoJson(Point.fromLngLat(at.longitude, at.latitude)) else coverChecked = true
    val radius = with(density) { FingerRadius.toPx() } / density.density *
        m.projection.getMetersPerPixelAtLatitude(at.latitude)
    card.clearAnswers()
    tapReachM = radius
    tideStationChosen = ""
    tideReachM = if (layers.settingOn("map.tides") && m.cameraPosition.zoom >= TideMinZoom) radius else 0.0
    askedSeq = feed.explain?.optLong("seq") ?: 0L
    // With a day either side of the time shown: the core answers the tide there too (FR-ENV-001).
    val day = tideDay(timeOffset)
    sendToCore(
        core,
        JSONObject().put("cmd", "explain_at").put("lat", at.latitude).put("lon", at.longitude)
            .put("zoom", m.cameraPosition.zoom).put("radius_m", radius)
            .put("from", day.first).put("to", day.second).put("station_m", tideReachM),
    )
    askSpot(core, at, radius, layers.settingOn("map.currents"), m.cameraPosition.zoom, timeOffset, windArrival(route, selectedWp, at, plan))
}

/**
 * The card covers the tapped spot: move the map so the spot shows in the middle of what the card
 * leaves, above it on a phone, beside it on a wider screen; a spot already in
 * view stays put. On a phone the card's size is fixed, so this happens at once; the floating card
 * waits for its answer, which sets its height.
 */
@Composable
internal fun CardClearOfSpot(mapState: ChartMapState, card: TapCardState, routeEdit: RouteEditState, mapView: MapView, small: Boolean) {
    val density = LocalDensity.current
    val map by mapState::map
    var following by mapState::following
    val cardRect by card::cardRect
    val tapped by card::tapped
    val explain by card::explain
    var coverChecked by card::coverChecked
    var moved by card::moved
    val barRect by routeEdit::barRect
    LaunchedEffect(cardRect, tapped, explain) {
        val m = map ?: return@LaunchedEffect
        val at = tapped ?: return@LaunchedEffect
        val r = cardRect ?: return@LaunchedEffect
        if (coverChecked || (!small && explain == null)) return@LaunchedEffect
        // Below the helm strip, clear of the buttons at the right edge. In view already: checked
        // again as the card grows (its tide and marker parts come a moment after the answer),
        // until the map has moved once or the sailor moves it.
        val target = clearOfCard(
            m, at, r, mapView.width.toFloat(), mapView.height.toFloat(), barRect?.bottom ?: 0f, small,
            with(density) { FingerRoom.toPx() }, with(density) { 64.dp.toPx() },
        ) ?: return@LaunchedEffect
        coverChecked = true
        val from = moved?.from ?: m.cameraPosition
        val followed = following || moved?.followed == true
        following = false
        // (Its zoom as it stays, so nothing changes it before it's moved back.)
        val zoom = notJustUnder(m.cameraPosition.zoom)
        moved = Moved(from, CameraPosition.Builder(m.cameraPosition).target(target).zoom(zoom).build(), followed)
        m.animateCamera(CameraUpdateFactory.newLatLngZoom(target, zoom), 300)
    }
}

/**
 * Closes the card: the map back where it was before the card moved it, if it hasn't moved since
 * and the setting `moveBack` says so; the core's answers for the spot dropped.
 */
internal fun closeTapCard(feed: CoreFeed, mapState: ChartMapState, card: TapCardState, moveBack: Boolean, send: (JSONObject) -> Unit) {
    val map = mapState.map
    val boat = feed.boat
    val tapSource = mapState.tapSource
    var following by mapState::following
    var moved by card::moved
    var tapped by card::tapped
    var tileTapKey by card::tileKey
    var tappedShips by card::tappedShips
    var boatTapped by card::boatTapped
    var cardRect by card::cardRect
    val m = map
    val mv = moved
    if (m != null && mv != null && moveBack && sameView(m.cameraPosition, mv.to)) {
        // (Following moves it there itself.)
        if (mv.followed && boat != null) following = true
        else m.animateCamera(CameraUpdateFactory.newCameraPosition(mv.from), 300)
    }
    moved = null
    tapped = null
    tileTapKey = ""
    card.clearAnswers()
    tappedShips = emptyList()
    boatTapped = false
    cardRect = null
    for (c in listOf("tide_clear", "wind_clear", "current_clear")) send(JSONObject().put("cmd", c))
    tapSource?.setGeoJson(FeatureCollection.fromFeatures(emptyList()))
}
