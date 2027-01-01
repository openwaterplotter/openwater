package com.openwaterplotter.chartplotter

import android.util.Log
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import uniffi.chartcore_uniffi.Core

// The core's state as the app's screens use it. Read five times a second and
// parsed once, off the main thread; each part becomes Compose state only when its JSON changed,
// so a part that stays the same costs no recomposition, and the map no frame. What the screens
// do with an answer (the tap card's spot, the route point selected) stays in AppScreen.
internal class CoreFeed(private val core: Core) {
    /** The values graphed on the dashboards, from the core. */
    val graphs = GraphHistory(core)

    /**
     * The parts only some screens need, passed on only while one of them shows: set by AppScreen
     * as it composes, read by the poll (another thread).
     */
    class Wants(
        val storage: Boolean = false,
        val dashboard: Boolean = false,
        val settings: Boolean = false,
        val boatValues: Boolean = false,
    )

    @Volatile
    var wants = Wants()

    /**
     * A notice from the core ("Exported 3 routes to ..."): a new seq is a new one; text null
     * takes the last one away.
     */
    class Notice(val seq: Long, val text: String?)

    var boat by mutableStateOf<Boat?>(null); private set
    /**
     * Our boat as the map draws it (state.map_own_ship), for the chart and the dashboard's tiles.
     */
    var ownJson by mutableStateOf<String?>(null); private set
    var boatInfo by mutableStateOf<BoatState?>(null); private set
    /** The settings' values (state.settings.values); kept when a state comes without them. */
    var settings by mutableStateOf(JSONObject()); private set
    // Storage's page (ADR-0009), only while it shows.
    var storageState by mutableStateOf(JSONObject()); private set
    var trackRecording by mutableStateOf<JSONObject?>(null); private set
    var trackList by mutableStateOf(JSONArray()); private set
    /** What became of the last Stop of a recording (state.track_stopped): a new seq per Stop. */
    var trackStopped by mutableStateOf<JSONObject?>(null); private set
    /** The tracks drawn (core.tracksJson), read again when tracks_version changes. */
    var tracksJson by mutableStateOf<String?>(null); private set
    /**
     * Null until the first new notice after the app started: one from before isn't shown again.
     */
    var notice by mutableStateOf<Notice?>(null); private set
    var boatValues by mutableStateOf(JSONArray()); private set
    // The Dashboard page's, only while it shows: every view's tide, current, arrows and wind
    // (each tile asks as a view of its own), the timer, the boat, pictures and the sky.
    var vesselJson by mutableStateOf<JSONObject?>(null); private set
    var dashTides by mutableStateOf<JSONObject?>(null); private set
    var dashCurrents by mutableStateOf<JSONObject?>(null); private set
    var dashTimer by mutableStateOf<JSONObject?>(null); private set
    var dashArrows by mutableStateOf<JSONObject?>(null); private set
    var dashBarbs by mutableStateOf<JSONObject?>(null); private set
    var picturesDir by mutableStateOf<String?>(null); private set
    var pictureAdded by mutableStateOf<JSONObject?>(null); private set
    var dashSky by mutableStateOf<JSONObject?>(null); private set
    /**
     * What Settings (and the first run) shows beside the settings: connections, network,
     * Find's results and the rest (ADR-0008), only while it shows.
     */
    var settingsState by mutableStateOf(JSONObject()); private set
    /**
     * The chart manager (state.charts, FR-ACQ-013), and the chart set shown (null: none, the
     * world map only). The set is read at once: the map's first style depends on it.
     */
    var charts by mutableStateOf(JSONObject()); private set
    var chartsetName by mutableStateOf(chartsetOf(runCatching { JSONObject(core.stateJson()).optJSONObject("charts") }.getOrNull())); private set
    var route by mutableStateOf(RouteInfo.None); private set
    /** The forecast kept (state.weather); kept when a state comes without it. */
    var weather by mutableStateOf(JSONObject()); private set
    var plan by mutableStateOf<JSONObject?>(null); private set
    var ghost by mutableStateOf<JSONObject?>(null); private set
    // The Chart page's (view HomeView) tide in the soundings, current arrows and wind barbs.
    var chartTide by mutableStateOf<JSONObject?>(null); private set
    var currents by mutableStateOf<JSONObject?>(null); private set
    /** How much each chart enlarges its charts (the state's `enlarged`), by view: for [stripesOn]. */
    var enlarged by mutableStateOf<JSONObject?>(null); private set
    /**
     * The wind's answer. When the core drops it (a new piece of forecast arrived: every chart
     * asks again), the old one stays drawn until the new one comes.
     */
    var barbs by mutableStateOf<JSONObject?>(null); private set
    /** Goes up when the core dropped the wind's answer: ask for it again at once. */
    var barbsDropped by mutableStateOf(0); private set
    var alongSeq by mutableStateOf(0L); private set
    /** The ships as the map draws them (state.map_ships). */
    var shipsMap by mutableStateOf<String?>(null); private set
    var ships by mutableStateOf<JSONArray?>(null); private set
    /** The connections, the network and why there's no position, in plain words. */
    var connInfo by mutableStateOf(JSONObject()); private set
    // The alarms (FR-DAT-010, FR-NAV-011, FR-NAV-012), and when the dangers ahead last came
    // (their countdown runs between the core's looks).
    var alarm by mutableStateOf<JSONObject?>(null); private set
    var ahead by mutableStateOf<JSONObject?>(null); private set
    var aheadAtMs by mutableStateOf(0L); private set
    var timerState by mutableStateOf<JSONObject?>(null); private set
    /**
     * Where there are charts (core.chartsVeilJson), read again when charts.veil_version changes.
     */
    var veilJson by mutableStateOf<String?>(null); private set
    var markers by mutableStateOf<JSONArray?>(null); private set
    /** The rest the route needs: from the boat to the tapped spot, its speed, the saved routes. */
    var routeExtras by mutableStateOf(JSONObject()); private set
    var suggest by mutableStateOf<JSONObject?>(null); private set
    // The core's latest answers for a tapped spot, by seq; AppScreen takes the ones for its spot.
    var explain by mutableStateOf<JSONObject?>(null); private set
    var tide by mutableStateOf<JSONObject?>(null); private set
    var wind by mutableStateOf<JSONObject?>(null); private set
    var current by mutableStateOf<JSONObject?>(null); private set

    // The poll's own, touched only on its thread: each part's JSON as last passed on, and
    // what this read passes on, kept apart until the whole read has worked: a read that
    // fails partway passes nothing on, so nothing it saw may count as passed on.
    private val last = HashMap<String, String?>()
    private val reading = HashMap<String, String?>()
    private var hadBarbs = false
    private var barbsAsked = false

    /**
     * Runs for the app's life (AppViewModel's scope), reading only while the app is on screen:
     * the service watches the alarms off screen, so nothing here needs the state then.
     */
    suspend fun run() {
        while (true) {
            AppVisible.awaitShown()
            val apply = withContext(Dispatchers.Default) {
                reading.clear()
                runCatching { read() }
                    .onSuccess { last.putAll(reading) }
                    .getOrElse { Log.e("OpenWater", "couldn't read the core's state", it); emptyList() }
            }
            apply.forEach { it() }
            delay(200)
        }
    }

    private fun changed(key: String, text: String?): Boolean {
        if (last.containsKey(key) && last[key] == text) return false
        reading[key] = text
        return true
    }

    /** Reads and parses the state; gives what to set on the main thread. */
    private fun read(): List<() -> Unit> {
        val json = JSONObject(core.stateJson())
        val out = ArrayList<() -> Unit>()
        fun obj(key: String, o: JSONObject?, set: (JSONObject?) -> Unit) {
            if (changed(key, o?.toString())) out += { set(o) }
        }
        fun picked(keys: List<String>): JSONObject {
            val o = JSONObject()
            for (k in keys) o.put(k, json.opt(k) ?: JSONObject.NULL)
            return o
        }

        boatOf(json).let { b -> if (changed("boat", b?.toString())) out += { boat = b } }
        ownShipGeoJson(json).let { o -> if (changed("own", o)) out += { ownJson = o } }
        boatState(json).let { b -> if (changed("boatInfo", b?.toString())) out += { boatInfo = b } }
        json.optJSONObject("settings")?.optJSONObject("values")?.let { v -> obj("settings", v) { settings = it ?: JSONObject() } }
        // The values graphed on any dashboard: the core samples them (graphs.rs).
        val graphTick = json.optLong("graph_tick")
        out += { graphs.seen(graphTick) }

        val wants = wants
        if (wants.storage) {
            val ss = picked(listOf("saved_routes", "tracks", "markers", "import", "saved_error", "route_unsaved", "route_suggested_name", "track_recording", "charts"))
            obj("storage", ss) { storageState = it ?: JSONObject() }
        }
        obj("trackRecording", json.optJSONObject("track_recording")) { trackRecording = it }
        val tl = json.optJSONArray("tracks") ?: JSONArray()
        if (changed("trackList", tl.toString())) out += { trackList = tl }
        obj("trackStopped", json.optJSONObject("track_stopped")) { trackStopped = it }
        if (changed("tracksVersion", json.optLong("tracks_version", -1L).toString())) {
            val tj = runCatching { core.tracksJson() }.getOrNull()
            out += { tracksJson = tj }
        }
        val n = json.optJSONObject("notice")
        val seq = n?.optLong("seq", 0L) ?: 0L
        // The notice showing when the app starts is old news: only a new one is passed on.
        val firstRead = !last.containsKey("notice")
        if (changed("notice", seq.toString()) && !firstRead) {
            val note = Notice(seq, n?.optString("text")?.takeIf { it.isNotEmpty() })
            out += { notice = note }
        }
        if (wants.boatValues) {
            val bv = json.optJSONArray("boat_values") ?: JSONArray()
            if (changed("boatValues", bv.toString())) out += { boatValues = bv }
        }
        if (wants.dashboard) {
            obj("vessel", json.optJSONObject("vessel")) { vesselJson = it }
            obj("dashTides", json.optJSONObject("chart_tide")) { dashTides = it }
            obj("dashCurrents", json.optJSONObject("current_views")) { dashCurrents = it }
            obj("dashTimer", json.optJSONObject("timer")) { dashTimer = it }
            obj("dashArrows", json.optJSONObject("current_arrows")) { dashArrows = it }
            obj("dashBarbs", json.optJSONObject("weather_barbs")) { dashBarbs = it }
            val pd = json.optString("pictures_dir").takeIf { it.isNotEmpty() && it != "null" }
            if (changed("picturesDir", pd)) out += { picturesDir = pd }
            obj("pictureAdded", json.optJSONObject("picture_added")) { pictureAdded = it }
            obj("sky", json.optJSONObject("sky")) { dashSky = it }
        }
        if (wants.settings) {
            val ss = picked(listOf("connections", "connection_list", "network", "find", "charts", "background", "timer", "ais_heard", "alarm_test", "system", "position_source", "vessel"))
            obj("settingsState", ss) { settingsState = it ?: JSONObject() }
        }
        val cs = json.optJSONObject("charts") ?: JSONObject()
        obj("charts", cs) { charts = it ?: JSONObject() }
        val name = chartsetOf(cs)
        if (changed("chartset", name)) out += { chartsetName = name }
        val r = json.optJSONObject("route") ?: JSONObject()
        if (changed("route", r.toString())) {
            val info = RouteInfo(r)
            out += { route = info }
        }
        json.optJSONObject("weather")?.let { w -> obj("weather", w) { weather = it ?: JSONObject() } }
        obj("plan", json.optJSONObject("route_plan")) { plan = it }
        obj("ghost", json.optJSONObject("ghost")) { ghost = it }
        obj("chartTide", json.optJSONObject("chart_tide")?.optJSONObject(HomeView)) { chartTide = it }
        obj("enlarged", json.optJSONObject("enlarged")) { enlarged = it }
        val ca = json.optJSONObject("current_arrows")?.optJSONObject(HomeView)
        if (changed("currents", ca?.optLong("seq")?.toString())) out += { currents = ca }
        val wb = json.optJSONObject("weather_barbs")?.optJSONObject(HomeView)
        if (wb == null) {
            if (hadBarbs && !barbsAsked) { barbsAsked = true; out += { barbsDropped++ } }
        } else {
            barbsAsked = false
            hadBarbs = true
            if (changed("barbs", wb.optLong("seq").toString())) out += { barbs = wb }
        }
        json.optJSONObject("wind_along")?.optLong("seq")?.let { s -> if (changed("alongSeq", s.toString())) out += { alongSeq = s } }
        val sm = json.optJSONObject("map_ships")?.toString()
        if (changed("shipsMap", sm)) out += { shipsMap = sm }
        val sh = json.optJSONArray("ships")
        if (changed("ships", sh?.toString())) out += { ships = sh }
        val ci = JSONObject().put("connections", json.optJSONArray("connections") ?: JSONArray())
            .put("network", json.optJSONObject("network") ?: JSONObject())
            .put("no_position", json.optString("no_position").takeIf { !json.isNull("no_position") } ?: "")
        obj("connInfo", ci) { connInfo = it ?: JSONObject() }
        obj("alarm", json.optJSONObject("alarm")) { alarm = it }
        val ah = json.optJSONObject("ahead")
        if (changed("ahead", ah?.toString())) {
            val at = System.currentTimeMillis()
            out += { ahead = ah; aheadAtMs = at }
        }
        obj("timer", json.optJSONObject("timer")) { timerState = it }
        if (changed("veilVersion", cs.optLong("veil_version", -1L).toString())) {
            val vj = runCatching { core.chartsVeilJson() }.getOrNull()
            out += { veilJson = vj }
        }
        val ms = json.optJSONArray("markers") ?: JSONArray()
        if (changed("markers", ms.toString())) out += { markers = ms }
        val extras = picked(listOf("tap_from_boat", "saved_routes", "route_unsaved", "saved_error", "route_suggested_name"))
        extras.put("sog_knots", json.optJSONObject("vessel")?.optJSONObject("sog_knots")?.opt("value") ?: JSONObject.NULL)
        obj("routeExtras", extras) { routeExtras = it ?: JSONObject() }
        obj("suggest", json.optJSONObject("suggested_route")) { suggest = it }
        for ((key, set) in listOf<Pair<String, (JSONObject?) -> Unit>>(
            "explain" to { explain = it }, "tide" to { tide = it }, "wind" to { wind = it }, "current" to { current = it },
        )) {
            val o = json.optJSONObject(key) ?: continue
            if (changed(key, o.optLong("seq").toString())) out += { set(o) }
        }
        return out
    }

    private fun chartsetOf(charts: JSONObject?): String? =
        charts?.optString("chartset")?.takeIf { it.isNotEmpty() && it != "null" && !charts.isNull("chartset") }
}
