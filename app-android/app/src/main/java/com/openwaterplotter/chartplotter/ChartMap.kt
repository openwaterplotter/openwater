package com.openwaterplotter.chartplotter

import android.content.Context
import android.graphics.PointF
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.platform.LocalLifecycleOwner
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import org.maplibre.android.maps.MapView
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlin.math.abs
import org.json.JSONArray
import org.json.JSONObject
import org.maplibre.android.geometry.LatLng
import org.maplibre.android.maps.MapLibreMap
import org.maplibre.android.maps.Style
import org.maplibre.android.style.layers.TransitionOptions
import org.maplibre.android.style.sources.GeoJsonSource
import uniffi.chartcore_uniffi.Core
import uniffi.chartcore_uniffi.paletteStyle

// What every chart in the app sets up the same way: the Chart page's and each dashboard's chart
// tile. One copy, so a fix to one reaches the other.

/**
 * North up or course up only, set by the app: no turning or tilting by hand;
 * no MapLibre compass, logo or attribution button.
 */
internal fun setUpChartMap(m: MapLibreMap) {
    m.uiSettings.isRotateGesturesEnabled = false
    m.uiSettings.isTiltGesturesEnabled = false
    m.uiSettings.isCompassEnabled = false
    m.uiSettings.isLogoEnabled = false
    m.uiSettings.isAttributionEnabled = false
}

/** The chart set's style in the palette, read and recolored off the main thread. */
internal suspend fun loadChartStyle(context: Context, chartset: String?, palette: String): String? {
    val files = context.getExternalFilesDir(null) ?: return null
    return withContext(Dispatchers.IO) {
        chartStyle(files, chartset, palette).let { if (palette == "day") it else paletteStyle(it, palette) }
    }
}

/** The app's layers on top of the chart's, in drawing order. Gives the tap ring's source. */
internal fun addAppLayers(style: Style, context: Context): GeoJsonSource {
    // Labels and symbols placed at once, not faded in after every change.
    style.transition = TransitionOptions(0, 0, false)
    addUnderLayers(style, context)
    addTrackLayers(style)
    addMarkerLayers(style, context)
    addRouteLayers(style, context)
    addOverLayers(style, context)
    addWatchLayers(style, context)
    val tap = addTapRing(style)
    addMobLayers(style, context)
    addBoatLayers(style, context)
    addAheadLabels(style, context)
    return tap
}

/**
 * The tide stations (3,500 of them): read from the core once, the first time a chart shows the
 * tides, then shared by every chart. One for the process, as the core is (CoreHolder): the
 * stations come with the app and never change while it runs.
 */
internal object TideStations {
    private var json: String? = null
    suspend fun get(core: Core): String? {
        json?.let { return it }
        return withContext(Dispatchers.IO) { runCatching { core.tideStationsJson() }.getOrNull() }
            .also { json = it }
    }
}

/**
 * One wind question at a time, so the wind keeps up during Play: the
 * core keeps only the latest question's answer, so asking again before a slow device has
 * answered throws every answer away. Asked while the last is unanswered (for 4 s at most), it
 * waits and is asked again when that answer comes. Plain fields, not Compose state: nothing on
 * screen reads them.
 */
internal class WindAsks {
    private var askedMs = 0L
    private var pending = false

    /** Whether to ask now; if not, it's noted for [answered]. */
    fun mayAsk(): Boolean {
        val nowMs = System.currentTimeMillis()
        if (askedMs != 0L && nowMs - askedMs < 4000) { pending = true; return false }
        askedMs = nowMs
        return true
    }

    /** An answer came: whether a question waited for it (then ask again). */
    fun answered(): Boolean {
        askedMs = 0L
        return pending.also { pending = false }
    }

    fun clear() { askedMs = 0L; pending = false }
}

/**
 * The box and zoom the tide was last asked with, for one view. The box is the screen's own, not
 * [drawBox]: purple depths past the edge would have the message say the tide is in the depths on
 * the screen when they're as charted (FR-ENV-004). The core's answer says whether
 * purple depths are in the box (depths_shown), found by searching the chart file, and it keeps the
 * last answer for the same box and zoom. While the map follows the boat every fix moves it a
 * little, so the same box is sent again until the view has moved ([viewMoved]) or has a new size.
 * Plain fields, not Compose state.
 */
internal class TideAsks {
    /** What was in the middle of the screen: not the camera's target, which the drawer and course-up shift. */
    private var middle: LatLng? = null
    private var zoom = 0.0
    private var bearing = 0.0
    private var width = 0f
    private var height = 0f
    private var box: DoubleArray? = null

    /** The zoom and box to ask with now: the last ones, unless the view has moved enough. */
    fun view(m: MapLibreMap): Pair<Double, DoubleArray> {
        val last = box
        if (last != null && !moved(m)) return zoom to last
        val c = m.cameraPosition
        val now = screenBox(m)
        middle = m.projection.fromScreenLocation(PointF(m.width / 2, m.height / 2))
        zoom = c.zoom; bearing = c.bearing; width = m.width; height = m.height; box = now
        return zoom to now
    }

    private fun moved(m: MapLibreMap): Boolean {
        val c = m.cameraPosition
        val at = middle ?: return true
        if (m.width != width || m.height != height) return true
        val p = m.projection.toScreenLocation(at)
        return viewMoved((p.x - width / 2) / width, (p.y - height / 2) / height, c.zoom - zoom, c.bearing - bearing)
    }
}

/**
 * Whether a view has moved enough to ask again which depths it holds: `across` and `down` in
 * parts of its width and height, `zoomed` in zoom levels, `turned` in degrees. Each limit moves
 * the edges by about a fiftieth of the view, less than a depth's number is wide on a phone: with
 * wider ones, depths come onto the screen that were never asked about.
 */
internal fun viewMoved(across: Float, down: Float, zoomed: Double, turned: Double): Boolean =
    abs(across) > 0.02f || abs(down) > 0.02f || abs(zoomed) >= 0.03 || abs((turned % 360 + 540) % 360 - 180) >= 1

/**
 * Asks the core for the chart's layers as `view`, for the map as it is now: the currents' arrows,
 * the tide where the map is centered (at `station` if one is chosen; its box from [tideAsks]) and the wind. Each one off
 * is cleared. `windAsk` false: the wind stays as it is (the Chart page while a dashboard shows).
 */
internal fun requestLayers(
    core: Core,
    m: MapLibreMap,
    view: String,
    currents: Boolean,
    tides: Boolean,
    station: String?,
    wind: Boolean,
    windAsk: Boolean,
    windAsks: WindAsks,
    tideAsks: TideAsks,
) {
    val zoom = m.cameraPosition.zoom
    val box = drawBox(m)
    fun ask(cmd: String) = JSONObject().put("cmd", cmd).put("view", view)
    fun boxed(cmd: String) = ask(cmd)
        .put("west", box[0]).put("south", box[1]).put("east", box[2]).put("north", box[3])
    if (currents && zoom >= CurrentArrowZoom) sendToCore(core, boxed("currents_map"))
    else sendToCore(core, ask("currents_map_clear"))
    val at = m.cameraPosition.target
    if (tides && zoom >= TideMinZoom && at != null) {
        // With the view, so the answer says whether purple depths are in it (depths_shown).
        val (tideZoom, tideBox) = tideAsks.view(m)
        val tide = ask("tide_chart").put("lat", at.latitude).put("lon", at.longitude).put("zoom", tideZoom)
            .put("west", tideBox[0]).put("south", tideBox[1]).put("east", tideBox[2]).put("north", tideBox[3])
        station?.let { tide.put("station", it) }
        sendToCore(core, tide)
    } else sendToCore(core, ask("tide_chart_clear"))
    if (!wind) {
        windAsks.clear()
        sendToCore(core, ask("weather_map_clear"))
    } else if (windAsk && windAsks.mayAsk()) sendToCore(core, boxed("weather_map").put("zoom", zoom))
}

/**
 * Asks the core how much the map's charts are enlarged as it's now (FR-CHT-011), as `view`; the
 * answer comes in [CoreFeed.enlarged]. `plain`: not at all, as the wind's colors hide the depths.
 */
internal fun askEnlarged(core: Core, m: MapLibreMap, view: String, plain: Boolean) {
    val ask = JSONObject().put("cmd", if (plain) "charts_enlarged_clear" else "charts_enlarged").put("view", view)
    if (!plain) {
        // What's in the middle of the screen, which the camera's target isn't with the drawer up.
        val at = m.projection.fromScreenLocation(PointF(m.width / 2, m.height / 2))
        val (west, south, east, north) = screenBox(m)
        ask.put("lat", at.latitude).put("lon", at.longitude).put("zoom", m.cameraPosition.zoom)
            .put("west", west).put("south", south).put("east", east).put("north", north)
    }
    sendToCore(core, ask)
}

/** The stripes on coarser charts' water, by the core's answer for this map; none without one. */
internal fun stripesOn(style: Style, opacity: String?) {
    val paint = JSONObject().put("fill-opacity", if (opacity == null) 0.0 else JSONArray(opacity))
    val looks = JSONObject()
    for (layer in listOf("under-enlarged", "depare-enlarged")) looks.put(layer, JSONObject().put("paint", paint))
    applyLooks(style, looks)
}

/** The stripes' opacity in the core's answer, as text, so the map is only redone for another one. */
internal fun stripesOpacity(enlarged: JSONObject?): String? = enlarged?.optJSONArray("opacity")?.toString()

/** "Chart enlarged 4×"; null while the chart in the middle isn't, or not twice. */
internal fun enlargedWords(enlarged: JSONObject?): String? =
    enlarged?.optInt("times")?.takeIf { it >= 2 }?.let { "Chart enlarged $it×" }

/**
 * Tells [mapView] the activity's lifecycle, as MapLibre needs: paused and stopped when the app
 * leaves the screen (its drawing and GPU memory let go), started again when it comes back, and
 * destroyed with the composable, after [onGone]. An observer added while the activity is already
 * on screen gets ON_START and ON_RESUME at once, so a map made then needs no starting of its own.
 */
@Composable
internal fun FollowLifecycle(mapView: MapView, onGone: () -> Unit = {}) {
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    val gone by rememberUpdatedState(onGone)
    DisposableEffect(lifecycle, mapView) {
        val observer = LifecycleEventObserver { _, event ->
            when (event) {
                Lifecycle.Event.ON_START -> mapView.onStart()
                Lifecycle.Event.ON_RESUME -> mapView.onResume()
                Lifecycle.Event.ON_PAUSE -> mapView.onPause()
                Lifecycle.Event.ON_STOP -> mapView.onStop()
                else -> {}
            }
        }
        lifecycle.addObserver(observer)
        onDispose {
            lifecycle.removeObserver(observer)
            gone()
            // Removed while the app is on screen (a tile taken off): the steps the activity
            // won't send it.
            val now = lifecycle.currentState
            if (now.isAtLeast(Lifecycle.State.RESUMED)) mapView.onPause()
            if (now.isAtLeast(Lifecycle.State.STARTED)) mapView.onStop()
            mapView.onDestroy()
        }
    }
}
