package com.openwaterplotter.chartplotter

import kotlinx.coroutines.flow.first
import android.content.Intent
import android.content.res.Configuration
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import kotlinx.coroutines.flow.first
import org.json.JSONArray
import org.json.JSONObject
import org.maplibre.android.MapLibre
import org.maplibre.android.maps.MapView
import java.io.File

// The Rust core (UniFFI), the charts in MapLibre, the boat on them from the boat's data; the
// screens in AppScreen. Charts come from the chart manager (Get charts) into the app's external
// files folder; the map fonts and the world map are in the app.
class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        readDarkMode(resources.configuration)
        Theme.darkMode = ChartPrefs(this).darkMode
        MapLibre.getInstance(this)
        val core = CoreHolder.get(this)
        readOpen(intent)
        setContent { MaterialTheme(colorScheme = appColors()) { AppScreen(core, openAsked) } }
        // The GPS and the notification need asking for; the service starts either way, in
        // onStart (without the GPS, it still keeps the network data coming with the screen off).
        // On the first run, its second step says why, then asks (StartScreens). After it, Android
        // is asked here once: an answer, even no, is kept, and Settings can ask again.
        val wanted = permissionsWanted(this)
        val prefs = getSharedPreferences("permissions", MODE_PRIVATE)
        if (FirstRun.step == 0 && wanted.isNotEmpty() && !prefs.getBoolean(ASKED_AT_START, false)) {
            prefs.edit().putBoolean(ASKED_AT_START, true).apply()
            askPermissions.launch(wanted.toTypedArray())
        }
    }

    // The phone going into or out of dark mode (at sunset, say) changes the colors in place: the
    // app isn't started again (the manifest's configChanges), so the chart stays where it is.
    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        readDarkMode(newConfig)
    }

    private fun readDarkMode(c: Configuration) {
        Theme.phoneDark = (c.uiMode and Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES
    }

    private val askPermissions =
        registerForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) { startCoreService(this) }

    // On screen or not: the service notifies an alarm only while the app is out of sight (on
    // screen, its red card says it).
    override fun onStart() {
        super.onStart()
        AppVisible.shown = true
        // The service stops off screen when nothing needs it (CoreService): back on screen, it
        // starts again. (Not during the first run's first steps: they ask, then start it.)
        if (FirstRun.step !in 1..2) startCoreService(this)
    }

    // The notification's Settings: Settings, Alarms (the app may be open already).
    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        readOpen(intent)
    }

    private val openAsked = OpenAsked()

    private fun readOpen(intent: Intent?) {
        intent?.getStringExtra(OPEN)?.let { openAsked.section = it }
        intent?.removeExtra(OPEN)
    }

    companion object {
        const val OPEN = "open"
        const val OPEN_ALARMS = "alarms"
        private const val ASKED_AT_START = "asked_at_start"
    }

    override fun onStop() {
        AppVisible.shown = false
        super.onStop()
    }
}

/**
 * A page asked for from outside the app (the notification's Settings): Settings' section, taken
 * by the app as it's shown (AppScreen), then cleared.
 */
class OpenAsked {
    var section by androidx.compose.runtime.mutableStateOf<String?>(null)
}

/**
 * Whether the app is on screen (MainActivity started), for the service. A fact about the whole
 * process, which the activity and the service share: no other owner has both.
 */
internal object AppVisible {
    private val now = kotlinx.coroutines.flow.MutableStateFlow(false)
    var shown: Boolean
        get() = now.value
        set(value) { now.value = value }

    /** Returns at once while the app is on screen, else when it comes back. */
    suspend fun awaitShown() { now.first { it } }
}

/** The boat's position from the core's state: vessel.position.value {lat, lon}. */
internal data class Boat(val lat: Double, val lon: Double, val cog: Double?, val source: String)

internal fun boatOf(state: JSONObject): Boat? = runCatching {
    val vessel = state.getJSONObject("vessel")
    val at = vessel.optJSONObject("position")?.optJSONObject("value") ?: return null
    val cog = vessel.optJSONObject("cog_true_deg")?.opt("value") as? Number
    Boat(at.getDouble("lat"), at.getDouble("lon"), cog?.toDouble(), state.optString("position_source"))
}.getOrNull()

/**
 * The map's style: the chart set `name` (charts.chartset) as compiled, with its folders filled
 * in and its symbols the sprite the compiler drew next to the tiles (enc::compile::write_sprites);
 * in `palette`; without one, a gray "no chart here" background. Either way with the built-in world map under
 * it (the desktop's addWorldMap, FR-ACQ-001) and the fonts the app carries (assets, put there by
 * the build, app/build.gradle.kts).
 */
internal fun chartStyle(files: File, name: String?, palette: String = "day"): String {
    val charts = File(files, "charts")
    val styleFile = name?.let { File(charts, "$it.style.json") }?.takeIf { it.exists() }
    val root = if (styleFile != null) {
        JSONObject(
            styleFile.readText()
                .replace("{TILES_DIR}", charts.absolutePath)
                .replace("{CHARTS_DIR}", charts.absolutePath)
                .replace("{DATA_DIR}", files.absolutePath)
                // The symbols of this palette: the compiler draws a sprite for each (-sprite-day,
                // -sprite-dusk, -sprite-night), as the desktop's chart_styles.cpp.
                .replace("-sprite-day", "-sprite-$palette")
        )
    } else {
        JSONObject().put("version", 8).put("sources", JSONObject()).put(
            "layers", JSONArray().put(
                JSONObject().put("id", "background").put("type", "background")
                    .put("paint", JSONObject().put("background-color", "#d3d6d9"))
            )
        )
    }
    root.put("glyphs", "asset://fonts/{fontstack}/{range}.pbf")
    addWorldMap(root)
    // No fades (as the desktop's noTransitions): a transition keeps MapLibre drawing frames after
    // every change, so a moving boat kept the map drawing all the time.
    return root.put("transition", JSONObject().put("duration", 0).put("delay", 0)).toString()
}

/**
 * The world map just above the style's background (as the desktop's chart_styles.cpp): sea, land,
 * the big lakes and the main cities, fading out between zoom 8 and 9. A rough outline, not for
 * navigation; charts draw over it wherever they cover.
 */
private fun addWorldMap(root: JSONObject) {
    val fade = JSONArray("""["interpolate", ["linear"], ["zoom"], 8, 1, 9, 0]""")
    val sources = root.optJSONObject("sources") ?: JSONObject().also { root.put("sources", it) }
    for (part in listOf("land", "lakes", "places")) {
        sources.put("world-$part", JSONObject().put("type", "geojson").put("data", "asset://basemap/world-$part.geojson"))
    }
    val world = listOf(
        JSONObject().put("id", "world-sea").put("type", "background").put("maxzoom", 9)
            .put("paint", JSONObject().put("background-color", "#a6cbe6").put("background-opacity", fade)),
        JSONObject().put("id", "world-land").put("type", "fill").put("source", "world-land").put("maxzoom", 9)
            .put("paint", JSONObject().put("fill-color", "#efe2bf").put("fill-outline-color", "#b8a77c").put("fill-opacity", fade)),
        JSONObject().put("id", "world-lakes").put("type", "fill").put("source", "world-lakes").put("maxzoom", 9)
            .put("paint", JSONObject().put("fill-color", "#a6cbe6").put("fill-outline-color", "#b8a77c").put("fill-opacity", fade)),
        // The big lakes' names (scalerank 0-2), so they can be found zoomed out.
        JSONObject().put("id", "world-lake-names").put("type", "symbol").put("source", "world-lakes")
            .put("minzoom", 3).put("maxzoom", 9).put("filter", JSONArray("""["<=", ["get", "scalerank"], 2]"""))
            .put("layout", JSONObject().put("text-field", JSONArray("""["get", "name"]""")).put("text-font", JSONArray().put("Noto Sans Italic"))
                .put("text-size", 12).put("symbol-sort-key", JSONArray("""["get", "scalerank"]""")))
            .put("paint", JSONObject().put("text-color", "#2f5f8a").put("text-halo-color", "#d8e8f4").put("text-halo-width", 1.2).put("text-opacity", fade)),
        // City names, more important cities placed first (Natural Earth's scalerank: 0 = most).
        JSONObject().put("id", "world-places").put("type", "symbol").put("source", "world-places")
            .put("minzoom", 2).put("maxzoom", 9)
            .put("layout", JSONObject().put("text-field", JSONArray("""["get", "name"]""")).put("text-font", JSONArray().put("Noto Sans Regular"))
                .put("text-size", 12).put("symbol-sort-key", JSONArray("""["get", "scalerank"]""")))
            .put("paint", JSONObject().put("text-color", "#4f4637").put("text-halo-color", "#f4f1ea").put("text-halo-width", 1.5).put("text-opacity", fade)),
    )
    val layers = root.optJSONArray("layers") ?: JSONArray()
    val at = if (layers.length() > 0 && layers.getJSONObject(0).optString("type") == "background") 1 else 0
    val out = JSONArray()
    for (i in 0 until at) out.put(layers.get(i))
    world.forEach { out.put(it) }
    for (i in at until layers.length()) out.put(layers.get(i))
    root.put("layers", out)
}

/**
 * The frame count: the frames MapLibre drew in each second with any, in the log
 * (`adb logcat -s OpenWater`); nothing while the map is still.
 */
internal fun countFrames(view: MapView) {
    var frames = 0
    var since = android.os.SystemClock.uptimeMillis()
    view.addOnDidFinishRenderingFrameListener { _, _, _ ->
        frames++
        val now = android.os.SystemClock.uptimeMillis()
        if (now - since >= 1000) {
            android.util.Log.i("OpenWater", "fps $frames")
            frames = 0
            since = now
        }
    }
}
