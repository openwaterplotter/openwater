package com.openwaterplotter.chartplotter

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import kotlinx.coroutines.delay
import uniffi.chartcore_uniffi.Core
import org.maplibre.android.camera.CameraPosition
import org.maplibre.android.camera.CameraUpdateFactory
import org.maplibre.android.geometry.LatLng
import org.maplibre.android.maps.MapLibreMap
import org.maplibre.android.maps.MapLibreMapOptions
import org.maplibre.android.maps.MapView
import org.maplibre.android.maps.Style
import org.maplibre.android.style.sources.GeoJsonSource
import org.maplibre.geojson.Feature
import org.maplibre.geojson.FeatureCollection
import org.maplibre.geojson.Point
import uniffi.chartcore_uniffi.depthRestyle

// A chart tile on a dashboard (docs/10 §10.12), as the desktop's: a map of its own with the same
// charts, depths and looks as the Chart page, the boat, the route, other ships, markers and
// tracks, the layers. Everything about the chart stays inside the tile, drawn by
// the Chart page's own parts (ChartOverlays, Drawer): following, the strip at its top; the route's
// row at its bottom; a tapped spot's card, from the bottom up to half of it, dragged no taller than
// the tile (at its side on a wide one). Each can be turned off in its setup. A tile too small for a
// card has only its map (and the way back to the boat).
//
// The map draws into a TextureView (MapLibre's texture mode), not the Chart page's SurfaceView:
// a SurfaceView sits apart from the screen's other drawing, so it couldn't be cut to the tile's
// rounded corners, slide with the dashboards or shrink with the board while editing.

/**
 * What the dashboard's chart and anchor tiles draw, from the core's state (AppScreen keeps it).
 */
internal data class DashFeed(
    val chartset: String?,
    val settings: JSONObject,
    /** Our boat as ownShipGeoJson writes it. */
    val own: String?,
    val boat: Boat?,
    val ships: JSONArray?,
    /** The ships as the map draws them (the state's map_ships). */
    val shipsMap: String?,
    val route: RouteInfo,
    val markers: JSONArray?,
    val tracks: String?,
    val veil: String?,
    /**
     * The core's state.vessel (the position's age, the boat's orientation) and state.alarm
     * (its `anchor`: the anchor watch while anchored).
     */
    val vessel: JSONObject?,
    val alarm: JSONObject?,
    /** The core's state.chart_tide: the tide answers, by view (each tide tile is a view). */
    val tides: JSONObject? = null,
    /** The core's state.sky: the sun and moon where the boat is (sunrise, sunset, twilight...). */
    val sky: JSONObject? = null,
    /** How far ahead of now the time shown is (the timeline), seconds. */
    val timeOffset: Double = 0.0,
    /** The core's state.current_views: the current answers, by view (each Current tile is one). */
    val currents: JSONObject? = null,
    /** The core's state.timer: the boat's one countdown (timer.rs). */
    val timer: JSONObject? = null,
    /** The pictures folder (pictures.rs), and the picture the core last copied in. */
    val picturesDir: String? = null,
    val pictureAdded: JSONObject? = null,
    /**
     * A tap on a chart tile's map (the tile's key): the card for that spot (the Chart page's, in
     * the tile). Then: which tile it's in, the spot, the card and closing it; whether the map moves
     * back after (ChartPrefs).
     */
    // The last: the layers that chart shows ("map.ais", "map.tides", "map.currents"), for its card.
    val onChartTap: ((String, MapLibreMap, LatLng, JSONObject) -> Unit)? = null,
    val cardTile: String = "",
    val cardSpot: LatLng? = null,
    val card: (@Composable () -> Unit)? = null,
    val onCardClose: (() -> Unit)? = null,
    /**
     * The boat's alarm while there's one, for over a sheet, which covers where the page shows it.
     */
    val alarmPanel: (@Composable () -> Unit)? = null,
    /** On a phone: no zoom buttons unless wanted. Editing: Back is the dashboard's. */
    val phone: Boolean = false,
    val editing: Boolean = false,
    /** The route's plan (its leave time), and the helm strip. */
    val plan: JSONObject? = null,
    val helm: (@Composable (Modifier, Boolean) -> Unit)? = null,
    /**
     * The core, for a chart tile's layers (their answers by view: currents' arrows, the wind),
     * and the state's current_arrows, weather_barbs and enlarged (each chart's, by view).
     */
    val core: Core? = null,
    val currentArrows: JSONObject? = null,
    val weatherBarbs: JSONObject? = null,
    val enlarged: JSONObject? = null,
    /** The core's state.weather: the wind's forecast. */
    val weather: JSONObject = JSONObject(),
    /**
     * The wind turned on, or its sheet opened, and the download its chart would ask for (WindUse).
     */
    val onWindUsed: ((() -> JSONObject?) -> Unit)? = null,
    /** The route's Settings and Follow / Stop. */
    val onRouteSettings: (() -> Unit)? = null,
    val onRouteFollow: ((Boolean) -> Unit)? = null,
    /** Each tile's view, kept while the app screen is (AppViewModel). */
    val tileViews: TileViews = TileViews(),
    /** The values graphed (CoreFeed.graphs). */
    val graphs: GraphHistory,
    /** Crew overboard pressed, on a chart tile or its own (FR-NAV-010). */
    val onMob: () -> Unit = {},
)

/**
 * Each chart tile's view and whether it follows the boat, by dashboard and tile: going to another
 * dashboard or editing makes the tile again, and it opens as it was.
 */
internal class TileViews {
    val cameras = HashMap<String, CameraPosition>()
    val following = HashMap<String, Boolean>()
}

/** Where a backdrop map is set: its middle, and its scale in metres a dp. */
internal data class BackdropView(val lat: Double, val lon: Double, val metresPerDp: Double)

/**
 * Whether a chart tile shows one of its parts when its dashboard opens: all do unless turned off,
 * but the wind, and the zoom buttons on a phone, as the Chart page's (pinch zooms).
 */
internal fun tileShows(tile: JSONObject, part: String, phone: Boolean): Boolean =
    tile.optBoolean(part, part != "wind" && (part != "zoom_buttons" || !phone))

/** The smallest tile with room for a card, as the desktop's. */
private val RoomyWidth = 340.dp
private val RoomyHeight = 240.dp

/**
 * A chart tile; or, with `backdrop`, the chart behind another tile's picture (the anchor's
 * circle): set where and at what scale that tile says, without its own buttons, route, ships or
 * boat, taking no touch (the tile above has them).
 */
@Composable
internal fun ChartTile(
    key: String, tile: JSONObject, feed: DashFeed, backdrop: BackdropView? = null,
    /**
     * What's been changed on the chart itself since its dashboard opened, not kept ("wind"; its own
     * layers "ais", "tides", "currents"), and changing it.
     */
    now: Map<String, Boolean> = emptyMap(),
    onNow: (String, Boolean) -> Unit = { _, _ -> },
    send: (JSONObject) -> Unit = {},
) {
    val context = LocalContext.current
    val density = LocalDensity.current
    val mapView = remember {
        MapView(context, MapLibreMapOptions.createFromAttributes(context).textureMode(true)).apply {
            onCreate(null)
        }
    }
    var map by remember { mutableStateOf<MapLibreMap?>(null) }
    var loaded by remember { mutableStateOf<Pair<Style, String>?>(null) }
    var following by remember { mutableStateOf(feed.tileViews.following[key] ?: true) }
    var idleTick by remember { mutableIntStateOf(0) }
    // The feed as it is now, for the map's listeners (set up once), and whether it takes taps.
    val tapFeed by rememberUpdatedState(feed)
    val takesTaps = remember { booleanArrayOf(false) }
    // The spot tapped here, while its card is open; whether the map has been moved for it (or by
    // the sailor: then it's left), and from where.
    val spot = feed.cardSpot.takeIf { feed.cardTile == key }
    val checked = remember(spot) { booleanArrayOf(false) }
    val checkedNow by rememberUpdatedState(checked)
    var moved by remember { mutableStateOf<Moved?>(null) }
    var cardRect by remember { mutableStateOf<Rect?>(null) }
    var stripRect by remember { mutableStateOf<Rect?>(null) }
    var covered by remember { mutableStateOf(Covered()) }
    var coveredNow by remember { mutableStateOf(Covered()) }
    // Paused with the app, as the Chart page's map (MapLibre keeps drawing otherwise).
    FollowLifecycle(mapView) {
        // Its card goes with it, and it follows the boat again if it did before its card.
        if (moved?.followed == true) feed.tileViews.following[key] = true
        if (tapFeed.cardTile == key) tapFeed.onCardClose?.invoke()
        map?.let { feed.tileViews.cameras[key] = it.cameraPosition }
    }

    // The tile's own choices (the desktop's): its route, its buttons; its layers its own, or the
    // Chart page's while it has none.
    val asBackdrop = backdrop != null
    val showRoute = tile.optBoolean("route", true) && !asBackdrop
    val infoCard = tileShows(tile, "info_card", feed.phone) && !asBackdrop
    val layers = tile.optJSONObject("layers")
    // Each layer: the tile's own (as changed since it opened), or the Chart page's while it has
    // none (synced).
    fun layerOn(k: String, default: Boolean) =
        !asBackdrop && (if (layers != null) now[k] ?: layers.optBoolean(k, default) else feed.settings.optBoolean("map.$k", default))
    val aisOn = layerOn("ais", true)
    val tidesOn = layerOn("tides", false)
    val currentsOn = layerOn("currents", false)
    // As shown now, for the tap listener (set up once).
    val shownLayers by rememberUpdatedState(JSONObject().put("map.ais", aisOn).put("map.tides", tidesOn).put("map.currents", currentsOn))
    // The wind is always the tile's own.
    val windDrawn = !asBackdrop && (now["wind"] ?: tileShows(tile, "wind", feed.phone))
    val windButton = !asBackdrop && tileShows(tile, "wind_button", feed.phone)
    val windStyle = windStyleOf(feed.settings)
    // Under the wind's colors, the chart plain (its detail hidden), as the Chart page.
    val windShow = remember { WindShow() }
    val plain = windShow.plain
    val progress = showRoute && tileShows(tile, "route_bar", feed.phone) && feed.route.points.isNotEmpty()
    val layersButton = !asBackdrop && layers != null && tile.optBoolean("layers_button", true)
    var layersOpen by remember { mutableStateOf(false) }
    var windOpen by remember { mutableStateOf(false) }
    // Editing shows the chart as it opens.
    LaunchedEffect(feed.editing) { if (feed.editing) { layersOpen = false; windOpen = false } }
    // The core keeps this chart's answers by this name (the desktop's "dash_<dashboard>_<tile>").
    val view = "dash_" + key.replace('/', '_')
    var chartLayerIds by remember { mutableStateOf(emptyList<String>()) }

    LaunchedEffect(Unit) {
        mapView.getMapAsync { m ->
            setUpChartMap(m)
            if (asBackdrop) m.uiSettings.setAllGesturesEnabled(false)
            m.cameraPosition = feed.tileViews.cameras[key]
                ?: CameraPosition.Builder().target(feed.boat?.let { LatLng(it.lat, it.lon) } ?: DEFAULT_VIEW).zoom(13.0).build()
            // Moved by a finger: it stops following the boat.
            m.addOnCameraMoveStartedListener { reason ->
                if (reason == MapLibreMap.OnCameraMoveStartedListener.REASON_API_GESTURE) {
                    following = false
                    feed.tileViews.following[key] = false
                    moved?.followed = false
                    checkedNow[0] = true
                }
            }
            // A tap: what's there, in its card (not on a backdrop, which takes no touch).
            if (!asBackdrop) m.addOnMapClickListener { at ->
                if (takesTaps[0]) tapFeed.onChartTap?.invoke(key, m, at, shownLayers)
                true
            }
            m.addOnCameraIdleListener {
                feed.tileViews.cameras[key] = m.cameraPosition
                idleTick++
            }
            map = m
        }
    }
    // The chart set's style, again when the core shows a new one or the palette changes; the
    // app's layers on top (as the Chart page).
    val palette = Theme.palette
    LaunchedEffect(map, feed.chartset, palette) {
        val m = map ?: return@LaunchedEffect
        val json = loadChartStyle(context, feed.chartset, palette) ?: return@LaunchedEffect
        m.setStyle(Style.Builder().fromJson(json)) { style ->
            chartLayerIds = style.layers.map { it.id }
            addAppLayers(style, context)
            loaded = style to json
        }
    }
    // The depths in the user's unit and shades by the safety depth (FR-CHT-003), as the Chart page.
    val depthUnit = feed.settings.settingText("units.depth")
    val safetyDepth = feed.settings.settingNumber("boat.safety_depth")
    val chartTide = feed.tides?.optJSONObject(view)
    var tideDismissed by remember(view) { mutableStateOf(false) }
    val zoomedIn = (map?.cameraPosition?.zoom ?: 0.0) >= TideMinZoom
    // In steps of 3 cm, so the map is redone only when something could change.
    val tideM = chartTide?.optDouble("height_m")?.takeIf { it.isFinite() && tidesOn && zoomedIn && !plain }?.let { Math.round(it / 0.03) * 0.03 }
    LaunchedEffect(loaded, depthUnit, safetyDepth, tideM, plain) {
        val (style, json) = loaded ?: return@LaunchedEffect
        if (!style.isFullyLoaded) return@LaunchedEffect
        applyLooks(style, JSONObject(Theme.hexes(depthRestyle(json, depthUnit, safetyDepth, tideM))))
        applyLooks(style, JSONObject(Theme.hexes(if (plain) PlainLooks else ChartLooks)))
        setChartPlain(style, chartLayerIds, plain)
    }
    // The stripes on a coarser chart's water (FR-CHT-011), as the Chart page.
    val enlarged = feed.enlarged?.optJSONObject(view)
    LaunchedEffect(map, loaded, idleTick, feed.chartset, plain) {
        val m = map ?: return@LaunchedEffect
        val c = feed.core ?: return@LaunchedEffect
        delay(150)
        askEnlarged(c, m, view, plain)
    }
    val stripes = stripesOpacity(enlarged)
    LaunchedEffect(loaded, stripes) {
        val style = loaded?.first?.takeIf { it.isFullyLoaded } ?: return@LaunchedEffect
        stripesOn(style, stripes)
    }
    // ---- The layers: asked for as this chart's view after the map settles, as the time moves,
    // each minute, when one is turned on or off, and with another forecast (a piece of one
    // downloaded, the other kind chosen); closed when the tile goes. ----
    val core = feed.core
    LaunchedEffect(loaded, tidesOn, plain) {
        // Read before the style is looked at, as on the Chart page: it may be replaced meanwhile.
        val stations = if (tidesOn && !plain) core?.let { TideStations.get(it) } else null
        val style = loaded?.first?.takeIf { it.isFullyLoaded } ?: return@LaunchedEffect
        showTideStations(style, stations)
    }
    var minute by remember { mutableIntStateOf(0) }
    LaunchedEffect(Unit) { while (true) { delay(60_000); minute++ } }
    val forecast = remember(feed.weather) { feed.weather.optJSONObject("forecast")?.toString() }
    val windAsks = remember { WindAsks() }
    val tideAsks = remember { TideAsks() }
    // A wind question that waited for the last answer: asked when that answer comes.
    var windRetry by remember { mutableIntStateOf(0) }
    val barbsSeq = feed.weatherBarbs?.optJSONObject(view)?.optLong("seq")
    LaunchedEffect(barbsSeq) { if (barbsSeq != null && windAsks.answered()) windRetry++ }
    LaunchedEffect(map, loaded, idleTick, tidesOn, currentsOn, windDrawn, plain, feed.timeOffset, minute, forecast, feed.settings.settingText("map.wind_model"), windRetry) {
        if (asBackdrop) return@LaunchedEffect
        val m = map ?: return@LaunchedEffect
        val c = core ?: return@LaunchedEffect
        delay(300)
        requestLayers(c, m, view, currentsOn && !plain, tidesOn, null, windDrawn, true, windAsks, tideAsks)
    }
    DisposableEffect(view) { onDispose { core?.let { sendToCore(it, JSONObject().put("cmd", "view_close").put("view", view)) } } }
    val arrowsSeq = feed.currentArrows?.optJSONObject(view)?.optLong("seq")
    LaunchedEffect(loaded, arrowsSeq, currentsOn, plain) {
        val m = map ?: return@LaunchedEffect
        val json = if (currentsOn && !plain && arrowsSeq != null) withContext(Dispatchers.IO) { core?.currentArrowsJson(view) } else null
        val style = loaded?.first?.takeIf { it.isFullyLoaded } ?: return@LaunchedEffect
        showCurrentArrows(style, m, json, with(density) { 34.dp.toPx() })
    }
    val barbs = feed.weatherBarbs?.optJSONObject(view)
    // The wind drawn isn't for the time shown: the busy mark, after half a second (the Chart page's).
    val windBehind = windDrawn &&
        (barbs == null || kotlin.math.abs(barbs.optDouble("at") - (System.currentTimeMillis() / 1000.0 + feed.timeOffset)) > 120)
    var windBusy by remember { mutableStateOf(false) }
    LaunchedEffect(windBehind) {
        if (windBehind) delay(500)
        windBusy = windBehind
    }
    val bandKn = remember(feed.settings) { Units(feed.settings, context).windBandKn }
    WindOnMap(
        windShow, mapView, map, loaded?.first?.takeIf { it.isFullyLoaded }, core, view, barbs, windDrawn, windStyle, bandKn,
    )
    LaunchedEffect(loaded, feed.own) {
        val style = loaded?.first?.takeIf { it.isFullyLoaded } ?: return@LaunchedEffect
        style.getSourceAs<GeoJsonSource>("boat")
            ?.setGeoJson(feed.own.takeIf { !asBackdrop } ?: """{"type":"FeatureCollection","features":[]}""")
    }
    // Somebody overboard: the mark, and the line to it.
    val mob = mobOf(feed.alarm)
    val mobMark = mobAt(mob).takeIf { !asBackdrop }
    LaunchedEffect(loaded, mobMark, feed.boat.takeIf { mobMark != null }) {
        val style = loaded?.first?.takeIf { it.isFullyLoaded } ?: return@LaunchedEffect
        showMob(style, mobMark, feed.boat)
    }
    LaunchedEffect(loaded, aisOn, feed.shipsMap) {
        val style = loaded?.first?.takeIf { it.isFullyLoaded } ?: return@LaunchedEffect
        showShips(style, if (aisOn) feed.shipsMap ?: NoFeatures else NoFeatures)
    }
    LaunchedEffect(loaded, feed.markers) {
        val style = loaded?.first?.takeIf { it.isFullyLoaded } ?: return@LaunchedEffect
        showMarkers(style, feed.markers)
    }
    LaunchedEffect(loaded, feed.tracks) {
        val style = loaded?.first?.takeIf { it.isFullyLoaded } ?: return@LaunchedEffect
        showTracks(style, feed.tracks)
    }
    LaunchedEffect(loaded, feed.veil) {
        val style = loaded?.first?.takeIf { it.isFullyLoaded } ?: return@LaunchedEffect
        showVeil(style, feed.veil)
    }
    LaunchedEffect(loaded, feed.route, showRoute, idleTick) {
        val style = loaded?.first?.takeIf { it.isFullyLoaded } ?: return@LaunchedEffect
        val m = map ?: return@LaunchedEffect
        showRoute(style, m, if (showRoute) feed.route else RouteInfo(JSONObject()), -1, -1, null, with(density) { 70.dp.toPx() })
    }
    // A backdrop: where and at what scale its tile says. MapLibre's tiles are 512 dp across at
    // zoom 0 (the world), each zoom halving the metres a dp.
    LaunchedEffect(map, backdrop) {
        val m = map ?: return@LaunchedEffect
        val v = backdrop ?: return@LaunchedEffect
        val zoom = kotlin.math.log2(40075016.686 * kotlin.math.cos(Math.toRadians(v.lat)) / (512 * v.metresPerDp))
        m.moveCamera(CameraUpdateFactory.newCameraPosition(CameraPosition.Builder().target(LatLng(v.lat, v.lon)).zoom(zoom).build()))
    }
    // The ring at the spot tapped. Closed: the map back where it was before the card moved it.
    LaunchedEffect(loaded, spot) {
        val style = loaded?.first?.takeIf { it.isFullyLoaded } ?: return@LaunchedEffect
        style.getSourceAs<GeoJsonSource>("tap")?.setGeoJson(
            if (spot != null) FeatureCollection.fromFeature(Feature.fromGeometry(Point.fromLngLat(spot.longitude, spot.latitude)))
            else FeatureCollection.fromFeatures(emptyList())
        )
    }
    LaunchedEffect(spot) {
        if (spot != null) { layersOpen = false; windOpen = false; return@LaunchedEffect }
        val m = map
        val mv = moved
        moved = null
        if (m != null && mv != null && sameView(m.cameraPosition, mv.to)) {
            // Following again: to where the boat is now, then following it from there (unless a
            // finger stops the map on the way).
            val b = feed.boat?.takeIf { mv.followed }
            if (b == null) m.animateCamera(CameraUpdateFactory.newCameraPosition(mv.from), 300)
            else m.animateCamera(
                CameraUpdateFactory.newCameraPosition(CameraPosition.Builder(mv.from).target(LatLng(b.lat, b.lon)).build()), 300,
                object : MapLibreMap.CancelableCallback {
                    override fun onCancel() {}
                    override fun onFinish() {
                        following = true
                        feed.tileViews.following[key] = true
                    }
                },
            )
        }
        cardRect = null
    }
    // Its card covers the spot: the map moves so it shows, as on the Chart page.
    LaunchedEffect(map, spot, cardRect) {
        val m = map ?: return@LaunchedEffect
        val at = spot ?: return@LaunchedEffect
        val r = cardRect ?: return@LaunchedEffect
        if (checked[0]) return@LaunchedEffect
        val target = clearOfCard(
            m, at, r, mapView.width.toFloat(), mapView.height.toFloat(), stripRect?.bottom ?: 0f,
            mapView.width < with(density) { 600.dp.toPx() }, with(density) { FingerRoom.toPx() }, with(density) { 64.dp.toPx() },
        ) ?: return@LaunchedEffect
        checked[0] = true
        val from = moved?.from ?: m.cameraPosition
        val followed = following || moved?.followed == true
        following = false
        feed.tileViews.following[key] = false
        val zoom = notJustUnder(m.cameraPosition.zoom)
        moved = Moved(from, CameraPosition.Builder(m.cameraPosition).target(target).zoom(zoom).build(), followed)
        m.animateCamera(CameraUpdateFactory.newLatLngZoom(target, zoom), 300)
    }
    // What covers the map, once it has stopped changing; not a card, as on the Chart page.
    LaunchedEffect(coveredNow, spot != null) {
        if (spot != null) return@LaunchedEffect
        delay(200)
        covered = coveredNow
    }
    // Following: the boat kept in the middle of what the route's row leaves, as it moves.
    LaunchedEffect(map, following, feed.boat?.lat, feed.boat?.lon, covered) {
        if (asBackdrop) return@LaunchedEffect
        val m = map ?: return@LaunchedEffect
        val b = feed.boat ?: return@LaunchedEffect
        if (!following) return@LaunchedEffect
        val w = mapView.width.toFloat()
        val h = mapView.height.toFloat()
        val under = minOf(covered.bottom.toFloat(), h * 0.6f)
        val clear = with(density) { 36.dp.toPx() }
        val beside = covered.card?.takeIf {
            w / 2 < it.right + clear && (h - under) / 2 > it.top - clear && it.right < w * 0.7f
        }?.right ?: 0f
        m.moveCamera(CameraUpdateFactory.newCameraPosition(
            CameraPosition.Builder(m.cameraPosition).target(LatLng(b.lat, b.lon)).zoom(notJustUnder(m.cameraPosition.zoom))
                .padding(beside.toDouble(), 0.0, 0.0, under.toDouble()).build()
        ))
    }
    // Not just under a whole zoom, where most soundings are left out, as on the Chart page (and
    // only once it has been still a while).
    LaunchedEffect(map, idleTick, following) {
        val m = map?.takeIf { !asBackdrop && !following } ?: return@LaunchedEffect
        delay(500)
        val z = m.cameraPosition.zoom
        if (notJustUnder(z) != z) m.moveCamera(CameraUpdateFactory.zoomTo(notJustUnder(z)))
    }

    // The drawer, as the Chart page's: the route opened, and what's as tall as it goes.
    var drawerOpen by remember { mutableStateOf(false) }
    var drawerFull by remember { mutableStateOf<String?>(null) }
    val units = remember(feed.settings) { Units(feed.settings, context) }
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val small = maxWidth < 600.dp
        val roomy = maxWidth >= RoomyWidth && maxHeight >= RoomyHeight
        SideEffect { takesTaps[0] = roomy && infoCard }
        AndroidView(factory = { mapView }, modifier = Modifier.fillMaxSize().then(if (asBackdrop) Modifier else Modifier.wheelZoom { map }))
        MapFadeOver(windShow.fade)
        // A backdrop takes no touch: this, over it, is what a finger lands on (and passes on to
        // the tile and page, as it consumes nothing).
        if (asBackdrop) {
            Box(Modifier.fillMaxSize().pointerInput(Unit) { awaitPointerEventScope { while (true) awaitPointerEvent() } })
            return@BoxWithConstraints
        }
        // Back to the boat, whenever the map isn't following it, as the desktop's sight; not with
        // no position, nor turned off in its setup.
        val toBoat = {
            following = true
            feed.tileViews.following[key] = true
            feed.boat?.let { b -> map?.animateCamera(CameraUpdateFactory.newLatLng(LatLng(b.lat, b.lon)), 300) }
            Unit
        }
        val sight = feed.boat != null && tileShows(tile, "follow_buttons", feed.phone)
        val mobButton: (@Composable () -> Unit)? =
            if (tileShows(tile, "mob_button", feed.phone)) ({ MobButton(mob != null, { if (!feed.editing) feed.onMob() }) }) else null
        if (!roomy) {
            // On a small tile too, as it may be the only one; not on a thumbnail.
            if (mobButton != null && maxWidth >= 150.dp && maxHeight >= 150.dp) Box(Modifier.align(Alignment.TopStart).padding(4.dp)) { mobButton() }
            if (sight && !following) MapButton(AppIcons.Boat, "Back to the boat", toBoat, Modifier.align(Alignment.BottomEnd).padding(4.dp))
            return@BoxWithConstraints
        }
        val card = feed.card.takeIf { spot != null && infoCard }
        val layersShown = layersOpen && layersButton
        val windSheet = windOpen && windButton && windDrawn && !layersShown
        val askedKey = if (layersShown) "layers" else if (windSheet) "wind" else "card"
        val inDrawer = if (layersShown || windSheet || card != null) askedKey else if (drawerOpen) DrawerHome else null
        // Closed, or something else in it: the next thing opens at its usual size.
        LaunchedEffect(inDrawer) { if (drawerFull != null && drawerFull != inDrawer) drawerFull = null }
        LaunchedEffect(progress) { if (!progress) drawerOpen = false }
        val strip = feed.helm?.takeIf { progress && feed.route.following }
        LaunchedEffect(strip == null) { if (strip == null) stripRect = null }
        BackHandler(enabled = !feed.editing && inDrawer != null) {
            when {
                drawerFull != null -> drawerFull = null
                layersShown -> layersOpen = false
                windSheet -> windOpen = false
                card != null -> feed.onCardClose?.invoke()
                else -> drawerOpen = false
            }
        }
        ChartOverlays(
            small = small,
            // A little in from the tile's edges.
            room = if (small) PaddingValues(top = 4.dp, bottom = 8.dp) else PaddingValues(),
            lightTop = false, haze = false,
            helm = strip,
            tools = {
                // This chart's own layers (a tile not synced to the Chart page's).
                if (layersButton) MapButton(AppIcons.Layers, "Layers", {
                    if (!layersOpen) { windOpen = false; feed.onCardClose?.invoke() }
                    layersOpen = !layersOpen
                }, selected = layersShown)
            },
            zoomButtons = tileShows(tile, "zoom_buttons", feed.phone),
            onZoom = { by -> map?.animateCamera(if (by > 0) CameraUpdateFactory.zoomIn() else CameraUpdateFactory.zoomOut(), 200) },
            onBoat = if (sight) toBoat else null,
            following = following, courseUp = false, onOrientation = {},
            windChip = if (windButton) ({ modifier ->
                WindChip(windDrawn, feed.settings, feed.weather, units, windBusy, { on ->
                    if (!on) windOpen = false
                    else feed.onWindUsed?.invoke { map?.let(::windDownload) }
                    onNow("wind", on)
                }, {
                    feed.onWindUsed?.invoke { map?.let(::windDownload) }
                    layersOpen = false
                    feed.onCardClose?.invoke()
                    windOpen = !windOpen
                }, modifier)
            }) else null,
            alarms = null,
            asked = when {
                layersShown -> ({
                    val asSettings = JSONObject()
                    for (k in listOf("ais", "tides", "currents")) asSettings.put("map.$k", layerOn(k, k == "ais"))
                    LayersSheet(asSettings, { k, on -> onNow(k.removePrefix("map."), on) }) { layersOpen = false }
                })
                windSheet -> ({
                    WindSheet(
                        feed.settings, feed.weather, units, feed.timeOffset,
                        setLayer = { k, v -> send(JSONObject().put("cmd", "settings_set").put("key", k).put("value", v)) },
                        onDownload = { map?.let { send(windDownload(it)) } },
                        onCancel = { send(JSONObject().put("cmd", "weather_cancel")) },
                        onClose = { windOpen = false },
                    )
                })
                else -> card
            },
            askedKey = askedKey,
            onAskedClose = { if (layersShown) layersOpen = false else if (windSheet) windOpen = false else feed.onCardClose?.invoke() },
            route = if (progress) ({
                RouteRow(feed.route, units, feed.plan, timelineOpen = false, planShift = 0.0, messages = 0, onMessages = {}, onFollow = { on ->
                    feed.onRouteFollow?.invoke(on)
                    if (on) toBoat()
                })
            }) else null,
            routeMore = if (progress) ({ RouteMore(feed.route, units) { feed.onRouteSettings?.invoke() } }) else null,
            // What the purple depths are, as on the Chart page, while any are in view.
            messages = listOfNotNull(
                chartTide?.takeIf { tideM != null && !tideDismissed && purpleDepthsShown(it) }?.let { tide ->
                    DrawerMessage("tide") { TideMessage(tide, units) { tideDismissed = true } }
                },
            ),
            open = drawerOpen,
            full = drawerFull != null && drawerFull == inDrawer,
            onStop = { stop ->
                val what = if (layersShown || windSheet || card != null) askedKey else DrawerHome
                if (what == DrawerHome) drawerOpen = stop != DrawerStop.Folded
                drawerFull = if (stop == DrawerStop.Full) what else null
            },
            onHeld = { checked[0] = true },
            timeline = null,
            onCardRect = { if (it != cardRect) cardRect = it },
            onBarRect = { if (it != stripRect) stripRect = it },
            onCovered = { if (it != coveredNow) coveredNow = it },
            inTile = true,
            toolCount = if (layersButton) 1 else 0,
            enlarged = enlargedWords(enlarged),
            mob = mobButton,
        )
    }
}
