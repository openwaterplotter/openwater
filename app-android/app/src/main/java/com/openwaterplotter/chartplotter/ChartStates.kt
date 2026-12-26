package com.openwaterplotter.chartplotter

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.geometry.Rect
import org.json.JSONArray
import org.json.JSONObject
import org.maplibre.android.camera.CameraPosition
import org.maplibre.android.geometry.LatLng
import org.maplibre.android.maps.MapLibreMap
import org.maplibre.android.maps.Style
import org.maplibre.android.style.sources.GeoJsonSource

// The Chart page's own state, in groups: the map, the tap card, the timeline and the
// route being edited. Compose state, kept by AppScreen; the core's state is CoreFeed's.

/** The map shown on the Chart page, and how it's moved. */
internal class ChartMapState {
    /** Set once the first style has loaded (with its sources); `ready` as soon as the map is. */
    var map by mutableStateOf<MapLibreMap?>(null)
    var ready by mutableStateOf<MapLibreMap?>(null)
    var boatSource by mutableStateOf<GeoJsonSource?>(null)
    var tapSource by mutableStateOf<GeoJsonSource?>(null)
    /** The loaded chart style and its JSON (for its contours), restyled for the units. */
    var styleLoaded by mutableStateOf<Pair<Style, String>?>(null)
    /** The chart's own layers (its style's, before ours), hidden while the wind's colors show. */
    var chartLayers by mutableStateOf(emptyList<String>())
    /**
     * Following has moved the map to the boat once (at [FirstBoatZoom]; later moves keep the map's
     * zoom). Not set by a position alone: a map moved before the first one came stays where it is.
     */
    var centred by mutableStateOf(false)
    /** A finger is moving the map (from the move's start to its rest). */
    var fingerOnMap by mutableStateOf(false)
    /** Goes up with each frame of a move, and as the map comes to rest. */
    var cameraTick by mutableIntStateOf(0)
    var idleTick by mutableIntStateOf(0)
    /**
     * The map's bearing as it moves, and its zoom once at rest (degrees; MapLibre's zoom levels),
     * set by the camera's listeners.
     */
    var bearing by mutableStateOf(0.0)
    var zoom by mutableStateOf(0.0)
    /**
     * Following the boat (FR-CHT-004): a finger moving the map stops it, the sight starts it again.
     */
    var following by mutableStateOf(true)
    /**
     * The course the map is turned to, course up (it moves a third of the way at each reading).
     */
    var shownCourse by mutableStateOf<Double?>(null)
    /** What covers the map now, and once that has settled, for following the boat clear of it. */
    var coveredNow by mutableStateOf(Covered())
    var covered by mutableStateOf(Covered())
    /**
     * Ask the core again for what the layers show: the view moved, the time moved, a minute on.
     */
    var askTick by mutableIntStateOf(0)
    val windAsks = WindAsks()
    val tideAsks = TideAsks()
    /** The wind as it's drawn (it fades in and out): for this map; a new one starts again. */
    var windShow by mutableStateOf(WindShow())
        private set
    /**
     * Crew overboard (FR-NAV-010, FitMob): the boat and the mark kept in view until a finger or a
     * zoom button moves the map, or it follows the boat again; goes up each time that's asked for;
     * until when the move for it takes (elapsedRealtime, ms); and how the map was before.
     */
    var mobFit by mutableStateOf(false)
    var mobFitAsked by mutableIntStateOf(0)
    var mobMoving = 0L
    var beforeMob: BeforeMob? = null
    /**
     * Where the map was when it last came to rest: a new map (the activity made again) opens there.
     */
    var camera: CameraPosition? = null

    /**
     * The map's view is gone (the activity with it): nothing of it is kept. The rest (following,
     * the camera) is for the next one.
     */
    fun dropView() {
        map = null
        ready = null
        boatSource = null
        tapSource = null
        styleLoaded = null
        chartLayers = emptyList()
        windShow = WindShow()
        // Never at rest (no camera kept): the next map is put on the boat again.
        if (camera == null) centred = false
    }
}

/** Where the map was before crew overboard moved it (null: it hadn't been on the boat yet). */
internal class BeforeMob(val camera: CameraPosition?, val followed: Boolean)

/**
 * The tap card: the spot tapped, on the Chart page or a dashboard's chart tile, and the core's
 * answers taken for it.
 */
internal class TapCardState {
    var tapped by mutableStateOf<LatLng?>(null)
    /** The core's answer for the spot (explain_at), once its seq is past `askedSeq`. */
    var explain by mutableStateOf<JSONObject?>(null)
    var askedSeq by mutableStateOf(-1L)
    /** How the card moved the map for its spot (moved back as it closes). */
    var moved by mutableStateOf<Moved?>(null)
    /**
     * The card on the chart, in the map's pixels, and whether this tap's spot was checked against it.
     */
    var cardRect by mutableStateOf<Rect?>(null)
    var coverChecked by mutableStateOf(true)
    /**
     * The tide at the spot (state.tide, for that spot); its diagram open (it stays so from one
     * spot to the next), the station chosen ("": the nearest), and how near a station counts as
     * the one tapped (0: they aren't drawn).
     */
    var tide by mutableStateOf<JSONObject?>(null)
    var tideOpen by mutableStateOf(false)
    var tideStationChosen by mutableStateOf("")
    var tideReachM by mutableStateOf(0.0)
    /** The current's graph open, as the tide's. */
    var currentOpen by mutableStateOf(false)
    /** The message about the tide in the soundings dismissed: until Tides is turned off and on. */
    var tideDismissed by mutableStateOf(false)
    /**
     * Ships and aids tapped, by MMSI, nearest first (FR-DAT-010); the boat tapped;
     * the wind and the current at the spot (FR-ENV-002, -003), once answered for it;
     * and the tap's reach in meters, for asking again.
     */
    var tappedShips by mutableStateOf(emptyList<Long>())
    var boatTapped by mutableStateOf(false)
    var windHere by mutableStateOf<JSONObject?>(null)
    var currentHere by mutableStateOf<JSONObject?>(null)
    var tapReachM by mutableStateOf(0.0)
    /**
     * The marker tapped (its index in state.markers, or -1), and the spot a new one is being picked for.
     */
    var tappedMarker by mutableStateOf(-1)
    var markerSpot by mutableStateOf<LatLng?>(null)
    /**
     * Which tile the open card is in ("": the Chart page's), and that chart's layers (a tile's
     * own, else null: the Chart page's). A tile's may differ, and the card follows what's seen.
     */
    var tileKey by mutableStateOf("")
    var layers by mutableStateOf<JSONObject?>(null)
    /** The page the card is for: another page closes it. */
    var place by mutableStateOf(Place.Chart)

    /** A new spot, or none: the answers for the last one go. */
    fun clearAnswers() {
        explain = null
        tide = null
        windHere = null
        currentHere = null
    }

    /** Takes the core's latest answers (CoreFeed) that are for the spot shown. */
    fun take(feed: CoreFeed) {
        val at = tapped ?: return
        fun forSpot(o: JSONObject?) = o != null && kotlin.math.abs(o.optDouble("lat") - at.latitude) < 1e-9 &&
            kotlin.math.abs(o.optDouble("lon") - at.longitude) < 1e-9
        val e = feed.explain
        if (e != null && e.optLong("seq") > askedSeq && e.optLong("seq") != explain?.optLong("seq")) explain = e
        val t = feed.tide
        if (t != null && forSpot(t) && t.optLong("seq") != tide?.optLong("seq")) tide = t
        val w = feed.wind
        if (w != null && forSpot(w) && w.optLong("seq") != windHere?.optLong("seq")) windHere = w
        val c = feed.current
        if (c != null && forSpot(c) && c.optLong("seq") != currentHere?.optLong("seq")) currentHere = c
    }
}

/**
 * The timeline (FR-UI-013): open, the time shown (seconds from now), Fine, how far the plan's grip
 * has moved it, and a touch (for going back to now after some minutes without one).
 */
internal class TimelineState {
    var open by mutableStateOf(false)
    var offset by mutableStateOf(0.0)
    var fine by mutableStateOf(false)
    var planShift by mutableStateOf(0.0)
    var touched by mutableIntStateOf(0)
    /** The wind where the boat will be, for the timeline's band (core.windAlongJson). */
    var windAlong by mutableStateOf<JSONArray?>(null)

    /**
     * The time shown, from `earliest` (before now only on a dashboard with a graph) to a year
     * ahead. The core works everything out for it (clock_shift); alarms and logs keep to the real time.
     */
    fun set(seconds: Double, earliest: Double, send: (JSONObject) -> Unit) {
        val sec = seconds.coerceIn(earliest, 365 * 86400.0)
        if (sec == offset) return
        offset = sec
        send(JSONObject().put("cmd", "clock_shift").put("seconds", sec))
        touched++
    }

    /** To the nearest five minutes on the clock (Fine: the second). */
    fun scrub(seconds: Double, earliest: Double, send: (JSONObject) -> Unit) {
        if (fine) return set(Math.round(seconds).toDouble(), earliest, send)
        if (seconds <= 0 && seconds > -15) return set(0.0, earliest, send)
        val now = System.currentTimeMillis() / 1000.0
        set(Math.round((now + seconds) / 300) * 300 - now, earliest, send)
    }

    fun close(send: (JSONObject) -> Unit) {
        open = false
        set(0.0, 0.0, send)
        fine = false
    }
}

/**
 * The route being edited: the route point or hazard tapped, a handle being dragged (or just let
 * go, shown where it was dropped until the core's route has it), and its settings and suggested
 * route's hazards open.
 */
internal class RouteEditState {
    var selectedWp by mutableStateOf(-1)
    var selectedHazard by mutableStateOf(-1)
    var drag by mutableStateOf<RouteDrag?>(null)
    var dropped by mutableStateOf<RouteDrag?>(null)
    var settingsOpen by mutableStateOf(false)
    var suggestReview by mutableStateOf(false)
    /**
     * The helm strip on the chart, in the map's pixels: the card's move keeps the spot clear of it.
     */
    var barRect by mutableStateOf<Rect?>(null)

    /** The core's route changed: the drop is in it, and what's selected may be gone. */
    fun follow(route: RouteInfo) {
        dropped = null
        if (selectedWp >= route.points.size) selectedWp = -1
        if (route.hazards.none { it.optInt("id") == selectedHazard }) selectedHazard = -1
    }
}

/**
 * The speed strip's card of every figure open, and choosing what the strip shows (StripCard.kt).
 */
internal class StripState {
    var open by mutableStateOf(false)
    var choosing by mutableStateOf(false)
}

/**
 * The Chart page's drawer and what it asks for: the Layers sheet and the wind's (FR-ENV-001..004,
 * FR-DAT-010), the drawer opened to all of it (the route and the messages), what fills the screen
 * in it ("home", "card", "layers", "wind"; null: nothing), the chart banner's Later (its key),
 * and the ships being watched (for this run only) with the one whose row is open.
 */
internal class DrawerState {
    var layersOpen by mutableStateOf(false)
    var windBoxOpen by mutableStateOf(false)
    var open by mutableStateOf(false)
    var full by mutableStateOf<String?>(null)
    var bannerDismissed by mutableStateOf("")
    var watchedShips by mutableStateOf(emptyList<Long>())
    var openWatch by mutableStateOf(0L)
    /**
     * What has opened the drawer and been closed since (DrawerMessage.opens), for this run: each
     * opens it once. Plain, not Compose state: read only when deciding to open it.
     */
    val closedOn = mutableSetOf<String>()
    /** What opens it (DrawerMessage.opens) that has been on show in it, open, since it last closed. */
    val opensSeen = mutableSetOf<String>()
    /** A question over the Chart page from outside the drawer's own (the metered download's). */
    var askedOver by mutableStateOf(false)

    /**
     * The sailor closed the drawer (the bell, a swipe, Back): what it showed has been seen. Not
     * when it's closed for them (the timeline opening, the last message going), nor what came
     * while it was folded.
     */
    fun closeBySailor() {
        open = false
        closedOn += opensSeen
        opensSeen.clear()
    }

    fun setWatching(mmsi: Long, on: Boolean) {
        watchedShips = if (on) (if (mmsi in watchedShips) watchedShips else watchedShips + mmsi) else watchedShips - mmsi
        if (openWatch !in watchedShips) openWatch = 0L
    }
}

/**
 * Stopping a recording: Stop asked (it asks to confirm), the last Stop the core reported that
 * has been told (its seq), and the track just saved, to keep or rename.
 */
internal class TrackSaveState {
    var stopAsked by mutableStateOf(false)
    var stopTold = 0L
    var namedId by mutableStateOf("")
}
