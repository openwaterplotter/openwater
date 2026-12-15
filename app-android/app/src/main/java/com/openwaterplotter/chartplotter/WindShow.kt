package com.openwaterplotter.chartplotter

import android.graphics.Bitmap
import android.os.Handler
import android.os.Looper
import android.view.PixelCopy
import android.view.SurfaceView
import android.view.TextureView
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.unit.IntSize
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import org.json.JSONObject
import org.maplibre.android.maps.MapLibreMap
import org.maplibre.android.maps.MapView
import org.maplibre.android.maps.Style
import uniffi.chartcore_uniffi.Core
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.coroutines.resume
import kotlin.math.abs
import kotlin.math.hypot

// The wind on a chart (the Chart page's, a dashboard's chart tile's), and the fade between it and
// the chart, so the screen doesn't flash white when it comes or black when it goes.
// Coming: the chart stays as it is until the wind is ready, rather than turning plain at once
// with the wind a moment later. Going: with the chart back, the map has to make its tiles again
// for the water's colors, so it does that under a picture of how it looked, which then fades out.

/** How far the map may move under the picture before it's taken away, dp. */
private const val MovedDp = 16f

/**
 * The map as it's on the screen, or null where it can't be had. From what it draws into (the Chart
 * page's SurfaceView, a tile's TextureView), not MapLibre's own snapshot(): that didn't answer
 * within half a second (13.7.1, on the emulator).
 */
private suspend fun pictureOf(mapView: MapView): Bitmap? {
    val view = (0 until mapView.childCount).map { mapView.getChildAt(it) }.firstOrNull { it is SurfaceView || it is TextureView }
    if (view == null || view.width <= 0 || view.height <= 0) return null
    if (view is TextureView) return view.bitmap
    if (view !is SurfaceView || !view.holder.surface.isValid) return null
    val out = Bitmap.createBitmap(view.width, view.height, Bitmap.Config.ARGB_8888)
    return suspendCancellableCoroutine { c ->
        // (It throws if the surface has just gone.)
        runCatching {
            PixelCopy.request(view, out, { result ->
                if (c.isActive) c.resume(out.takeIf { result == PixelCopy.SUCCESS })
            }, Handler(Looper.getMainLooper()))
        }.onFailure { if (c.isActive) c.resume(null) }
    }
}

/** A picture of a map over it, while it changes underneath. */
internal class MapFade {
    var picture by mutableStateOf<Bitmap?>(null)
        private set
    val alpha = Animatable(1f)

    /** Taken away at once: the map has moved, and the picture is of where it was. */
    fun drop() { picture = null }

    /**
     * Makes `change` to the map under a picture of it, and when that's drawn fades the picture
     * out. It's there for three seconds at most, however long the map takes: the boat on it
     * doesn't move. Where no picture can be taken, only the change.
     *
     * `finally` also runs when the coroutine is cancelled (the chart gone).
     */
    suspend fun across(mapView: MapView, m: MapLibreMap, change: () -> Unit) {
        val shot = withTimeoutOrNull(500) { pictureOf(mapView) }
        if (shot == null) return change()
        // Whether the last frame drawn had everything in it, and whether one hasn't since the change:
        // the map is making its tiles again. (The first few frames still say all's there, from before
        // the change reached it.) The listener may be called from the map's own thread.
        val whole = AtomicBoolean(false)
        val making = AtomicBoolean(false)
        val frames = MapView.OnDidFinishRenderingFrameListener { fully, _, _ -> whole.set(fully); if (!fully) making.set(true) }
        val start = m.cameraPosition
        val at = start.target
        val was = at?.let { m.projection.toScreenLocation(it) }
        val far = MovedDp * mapView.resources.displayMetrics.density
        val moves = MapLibreMap.OnCameraMoveListener {
            val c = m.cameraPosition
            val p = at?.let { m.projection.toScreenLocation(it) }
            if (abs(c.zoom - start.zoom) > 0.02 || (p != null && was != null && hypot(p.x - was.x, p.y - was.y) > far)) drop()
        }
        try {
            m.addOnCameraMoveListener(moves)
            alpha.snapTo(1f)
            picture = shot
            // On the screen before the map changes.
            repeat(2) { withFrameNanos {} }
            mapView.addOnDidFinishRenderingFrameListener(frames)
            change()
            // Made again and all there; or after a second, nothing to make. Two and a half at most.
            withTimeoutOrNull(2500) {
                val changed = System.nanoTime()
                while (picture != null && !(whole.get() && (making.get() || System.nanoTime() - changed > 1_000_000_000))) delay(16)
            }
            if (picture != null) alpha.animateTo(0f, tween(300))
        } finally {
            mapView.removeOnDidFinishRenderingFrameListener(frames)
            m.removeOnCameraMoveListener(moves)
            picture = null
        }
    }
}

/** The picture, over the map; a finger on it is on the map. */
@Composable
internal fun MapFadeOver(fade: MapFade) {
    val shot = fade.picture ?: return
    var size by remember(shot) { mutableStateOf<IntSize?>(null) }
    Image(
        remember(shot) { shot.asImageBitmap() }, null,
        Modifier.fillMaxSize()
            // The screen turned, or the tile made another size.
            .onSizeChanged { if (size == null) size = it else if (size != it) fade.drop() }
            .graphicsLayer { alpha = fade.alpha.value },
        contentScale = ContentScale.FillBounds,
    )
}

/** What a chart shows of the wind now, which follows what's wanted once it's ready. */
internal class WindShow {
    /** How it's drawn (windStyleOf), or "" for none. */
    var look by mutableStateOf("")

    /** Under the wind's colors the chart is plain; not under barbs alone. */
    val plain get() = look.isNotEmpty() && look != "barbs"
    val fade = MapFade()
}

/**
 * The wind from one of the core's answers, ready to draw as `style` says. `any`: there's some (none
 * where there's no forecast).
 */
private class WindPicture(val style: String, val points: String, val info: JSONObject?, val colors: Bitmap?, val any: Boolean)

/**
 * Draws the wind on a chart: `answer` is the core's for its `view` (state.weather_barbs), `wanted`
 * whether to show it. `style` is null until it's loaded.
 */
@Composable
internal fun WindOnMap(
    show: WindShow, mapView: MapView, map: MapLibreMap?, style: Style?, core: Core?, view: String, answer: JSONObject?,
    wanted: Boolean, windStyle: String, bandKn: Double,
) {
    var picture by remember { mutableStateOf<WindPicture?>(null) }
    // The picture is from since the wind was last turned on, not of where and when it was before.
    var fresh by remember { mutableStateOf(false) }
    LaunchedEffect(style, answer?.optLong("seq"), wanted, windStyle, bandKn) {
        if (!wanted) fresh = false
        val a = answer?.takeIf { wanted } ?: return@LaunchedEffect
        // Worked out off the screen's thread (a slow tablet felt it); a newer answer cancels this one.
        val points = withContext(Dispatchers.IO) { core?.weatherBarbsJson(view) }.orEmpty()
        // The core has dropped it (off, or a new forecast): the old one stays until the next.
        if (points.isEmpty()) return@LaunchedEffect
        val info = a.optJSONObject("speeds")?.takeIf { windStyle != "barbs" }
        val bytes = info?.let { withContext(Dispatchers.IO) { core?.weatherSpeeds(view) } }
        val colors = withContext(Dispatchers.Default) { windColorsPicture(info, bytes, bandKn) }
        picture = WindPicture(windStyle, points, info, colors, if (windStyle == "barbs") a.optInt("count") > 0 else colors != null)
        fresh = true
    }
    val ready = picture?.takeIf { fresh && it.style == windStyle }
    // Once shown it stays, even where there's no forecast, until it's turned off.
    val next = when {
        !wanted -> ""
        ready != null && (ready.any || show.look.isNotEmpty()) -> windStyle
        else -> show.look
    }
    val nextNow by rememberUpdatedState(next)
    val mapNow by rememberUpdatedState(map.takeIf { style != null })
    LaunchedEffect(show) {
        // One change at a time: snapshotFlow looks again only when the last is done, and then at
        // what's wanted by then.
        snapshotFlow { nextNow }.collect { to ->
            val m = mapNow
            if (to == show.look) return@collect
            if (m == null) show.look = to else show.fade.across(mapView, m) { show.look = to }
        }
    }
    LaunchedEffect(style, picture, show.look) {
        val s = style ?: return@LaunchedEffect
        val p = picture
        if (show.look.isEmpty()) {
            showWindBarbs(s, null, windStyle)
            showWindColors(s, null, null)
        } else if (p != null && p.style == show.look) {
            showWindBarbs(s, p.points, p.style)
            showWindColors(s, p.info, p.colors)
        }
    }
}
