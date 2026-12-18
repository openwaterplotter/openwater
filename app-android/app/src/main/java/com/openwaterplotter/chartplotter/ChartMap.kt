package com.openwaterplotter.chartplotter

import android.content.Context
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
import org.json.JSONObject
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
 * Asks the core for the chart's layers as `view`, for the map as it is now: the currents' arrows,
 * the tide where the map is centered (at `station` if one is chosen) and the wind. Each one off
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
) {
    val zoom = m.cameraPosition.zoom
    val box = viewBox(m)
    fun ask(cmd: String) = JSONObject().put("cmd", cmd).put("view", view)
    fun boxed(cmd: String) = ask(cmd)
        .put("west", box[0]).put("south", box[1]).put("east", box[2]).put("north", box[3])
    if (currents && zoom >= CurrentArrowZoom) sendToCore(core, boxed("currents_map"))
    else sendToCore(core, ask("currents_map_clear"))
    val at = m.cameraPosition.target
    if (tides && zoom >= TideMinZoom && at != null) {
        // With the view, so the answer says whether purple depths are in it (depths_shown).
        val tide = boxed("tide_chart").put("lat", at.latitude).put("lon", at.longitude).put("zoom", zoom)
        station?.let { tide.put("station", it) }
        sendToCore(core, tide)
    } else sendToCore(core, ask("tide_chart_clear"))
    if (!wind) {
        windAsks.clear()
        sendToCore(core, ask("weather_map_clear"))
    } else if (windAsk && windAsks.mayAsk()) sendToCore(core, boxed("weather_map").put("zoom", zoom))
}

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
