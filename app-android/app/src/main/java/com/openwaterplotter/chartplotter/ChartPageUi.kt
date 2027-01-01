package com.openwaterplotter.chartplotter

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import org.json.JSONObject
import org.maplibre.android.camera.CameraUpdateFactory
import org.maplibre.android.geometry.LatLng
import kotlin.math.floor
import kotlinx.coroutines.delay
import java.util.Locale

// The Chart page over the map: its buttons, the helm strip, the wind's chip, the alarms,
// and the drawer with the route, the messages and whatever was asked for (Layers, the wind, a
// tap's card, a suggested route). AppScreen places it over the map when the page shows.

/**
 * The zoom as the chart's label and the bug report show it: rounded down, as the desktop's, since
 * the tiles shown are the level below until a level is reached, so 8.99 is "8.9".
 */
internal fun zoomShown(zoom: Double): String = "%.1f".format(Locale.US, floor(zoom * 10) / 10)

/**
 * `helm`, `askedCard`, `timeBar` and `alarms` are the shared panels (ChartPanels.kt; null: not
 * shown); `lag`, what's still catching up with the time shown (ChartEffects.kt).
 */
@Composable
internal fun ChartPageUi(
    feed: CoreFeed, mapState: ChartMapState, card: TapCardState, timeline: TimelineState, routeEdit: RouteEditState,
    drawer: DrawerState, trackSave: TrackSaveState, prefs: ChartPrefs, small: Boolean, phone: Boolean,
    room: PaddingValues, lightTop: Boolean, lag: Lag, units: Units,
    helm: (@Composable (Modifier, Boolean) -> Unit)?, askedCard: (@Composable () -> Unit)?,
    timeBar: @Composable (Boolean, Boolean) -> Unit, alarms: (@Composable () -> Unit)?,
    send: (JSONObject) -> Unit, onMapTap: (LatLng, Int, Int) -> Unit, closeCard: () -> Unit,
    bannerAction: () -> Unit, answerOffer: (Boolean) -> Unit, chartsAround: (Double, Double) -> Unit,
    windUsed: (() -> JSONObject?) -> Unit,
    openCharts: () -> Unit, pressMob: () -> Unit,
) {
    val settings by feed::settings
    val charts by feed::charts
    val trackRecording by feed::trackRecording
    val ships by feed::ships
    val weather by feed::weather
    val chartTide by feed::chartTide
    val suggest by feed::suggest
    val route by feed::route
    val plan by feed::plan
    val boat by feed::boat
    val ahead by feed::ahead
    val map by mapState::map
    var following by mapState::following
    var coveredNow by mapState::coveredNow
    val windShow = mapState.windShow
    var tideDismissed by card::tideDismissed
    var coverChecked by card::coverChecked
    var cardRect by card::cardRect
    val timeOffset by timeline::offset
    var timelineOpen by timeline::open
    val planShift by timeline::planShift
    var touched by timeline::touched
    val selectedHazard by routeEdit::selectedHazard
    var suggestReview by routeEdit::suggestReview
    var routeSettingsOpen by routeEdit::settingsOpen
    var barRect by routeEdit::barRect
    var layersOpen by drawer::layersOpen
    var windBoxOpen by drawer::windBoxOpen
    var drawerOpen by drawer::open
    var drawerFull by drawer::full
    var bannerDismissed by drawer::bannerDismissed
    val watchedShips by drawer::watchedShips
    var openWatch by drawer::openWatch
    var trackStopAsked by trackSave::stopAsked
    val courseUp = settings.settingText("map.orientation") == "course_up"
    val updatingWords = lag.words
    val windUpdating = lag.wind
    fun set(key: String, value: Any) = send(JSONObject().put("cmd", "settings_set").put("key", key).put("value", value))
    val windOn = windShown(settings)
    val windSheet = windBoxOpen && windOn
    // The suggested route's card, while nothing else is asked (FR-NAV-015).
    val suggestCard = suggestStage(suggest) == "done" && !route.following && route.points.isNotEmpty()
    val askedKey = if (layersOpen) "layers" else if (windSheet) "wind" else if (askedCard == null && suggestCard) "suggest" else "card"
    val inDrawer = if (layersOpen || windSheet || askedCard != null || suggestCard) askedKey else if (drawerOpen) DrawerHome else null
    // Closed, or something else in it: the next thing opens at its usual size.
    LaunchedEffect(inDrawer) { if (drawerFull != null && drawerFull != inDrawer) drawerFull = null }
    // Somebody overboard: the way back at the top of the drawer, over an alarm, and under its
    // own while that sounds. Short while something else is open in it, which a tap on it closes.
    val mob = mobOf(feed.alarm)
    val alarmsHere: (@Composable () -> Unit)? = if (mob == null) alarms else ({
        val over = layersOpen || windSheet || askedCard != null
        Column(Modifier.verticalScroll(rememberScrollState())) {
            mobQuietIn(mob)?.let { MobAlarmRow(it, titled = false) { send(JSONObject().put("cmd", "mob_silence")) } }
            MobPanel(
                mob, units, onCancel = { send(JSONObject().put("cmd", "mob_cancel")) },
                onBack = if (over) ({ layersOpen = false; windBoxOpen = false; if (askedCard != null) closeCard() }) else null,
            )
            alarms?.invoke()
        }
    })
    // The drawer's messages, what matters most first: the chart's status and the offer of charts
    // (both; the desktop's banners show one at a time), neither while somebody is overboard.
    val messages = buildList {
        val status = charts.takeIf {
            mob == null && !it.isNull("action") && it.optString("action").isNotEmpty() && it.isNull("job") && bannerKey(it) != bannerDismissed
        }
        val offer = charts.optJSONObject("offer").takeIf { mob == null }
        if (status != null) {
            val id = "status:" + bannerKey(status)
            add(DrawerMessage("status", id, listOf(id)) { ChartStatusRow(status, bannerAction) { bannerDismissed = bannerKey(status) } })
        }
        if (offer != null) {
            // A new area is an offer for another place (not each mile on through the same one).
            val id = "offer:" + offer.optLong("area")
            add(DrawerMessage("offer", id, listOf(id)) { ChartOfferRow(offer, answerOffer) })
        }
        // Not under the offer, which says the same, nor while charts download.
        aheadChartsWords(ahead)?.takeIf { mob == null && offer == null && charts.isNull("job") }?.let { words ->
            val at = ahead?.optJSONObject("charts")?.optJSONArray("download")
            // One message whatever its words: near the charts' edge they change with the heading, and
            // a new `id` each time would keep opening the drawer.
            add(DrawerMessage("ahead-charts") {
                AheadChartsRow(words, at?.let { { chartsAround(it.optDouble(0), it.optDouble(1)) } })
            })
        }
        charts.optJSONObject("job")?.let { job ->
            add(DrawerMessage("charts", "charts:" + job.optString("kind")) {
                WordsMessage(jobText(job), onClick = { closeCard(); openCharts() }) { RowIcon(AppIcons.Chart, tc(0xFFEA580C)) }
            })
        }
        trackRecording?.takeIf { it.opt("start_unix") is Number }?.let { rec ->
            add(DrawerMessage("recording", "recording:" + rec.opt("start_unix")) {
                RecordingRow(rec, units, trackStopAsked) {
                    if (!trackStopAsked) trackStopAsked = true
                    else {
                        send(JSONObject().put("cmd", "track_stop").put("utc_offset_min", utcOffsetMin()))
                        trackStopAsked = false
                    }
                }
            })
        }
        ships.objects().filter { settings.settingOn("map.ais") && it.optLong("mmsi") in watchedShips }.takeIf { it.isNotEmpty() }?.let { views ->
            val mmsis = views.map { it.optLong("mmsi") }
            add(DrawerMessage("watch", "watch:" + mmsis.sorted().joinToString(","), mmsis.map { "ship:$it" }) {
                WatchRows(
                    views, openWatch, units, settings.settingNumber("alarms.ships_distance"),
                    onTap = { mmsi ->
                        if (openWatch == mmsi) openWatch = 0L else {
                            openWatch = mmsi
                            // Into view, if it's off the screen.
                            views.firstOrNull { it.optLong("mmsi") == mmsi }?.optJSONObject("position")?.let { p ->
                                val at = LatLng(p.optDouble("lat"), p.optDouble("lon"))
                                map?.let { mm -> if (!mm.projection.visibleRegion.latLngBounds.contains(at)) mm.animateCamera(CameraUpdateFactory.newLatLng(at), 400) }
                            }
                        }
                    },
                    onWatch = drawer::setWatching,
                    modifier = Modifier.padding(horizontal = 12.dp, vertical = 6.dp),
                )
            })
        }
        windMessage(settings, weather, units, timeOffset)?.let { words ->
            // By what's wrong, not the words: those count parts and hours as they change.
            val state = when {
                weather.optJSONArray("downloading") != null -> "downloading"
                weather.optBoolean("newer_likely") -> "newer"
                else -> "none"
            }
            add(DrawerMessage("wind", "wind:$state") {
                WordsMessage(words, onClick = { layersOpen = false; closeCard(); windBoxOpen = true }) { RowIcon(AppIcons.Wind, LookSoft) }
            })
        }
        updatingWords?.let { words ->
            // One message however its words change (a time, the layers still catching up).
            add(DrawerMessage("updating") {
                WordsMessage(words) { CircularProgressIndicator(Modifier.size(18.dp), color = tc(0xFF8A5A12), strokeWidth = 2.5.dp) }
            })
        }
        chartTide?.takeIf { !tideDismissed && tideInSoundings(settings, map) && purpleDepthsShown(it) && !windShow.plain }?.let { tide ->
            // Opens the drawer the first time this run, so it's seen behind a route too.
            add(DrawerMessage("tide", opens = listOf("tide")) { TideMessage(tide, units) { tideDismissed = true } })
        }
    }
    // What asks the sailor for something (a chart status with a button, an offer of charts, a
    // watched ship coming into range, the tide in purple depths the first time) opens the drawer,
    // which stays open until closed: folded behind a route's row or a count it was missed (#62).
    // Not while something else is in use (a card, Layers, the wind, the timeline, an alarm, a
    // dialog, a finger on the map): it opens once that's done. The sailor closing it marks what
    // it showed as seen (DrawerState.closeBySailor).
    val opens = messages.flatMap { it.opens }
    val toOpen = opens.filter { it !in drawer.closedOn }
    val dialogUp = drawer.askedOver || routeSettingsOpen || card.markerSpot != null || trackSave.namedId.isNotEmpty() ||
        (suggest != null && suggestStage(suggest) in setOf("ask", "working", "failed"))
    val busy = askedCard != null || layersOpen || windSheet || suggestCard || timelineOpen || alarmsHere != null || dialogUp ||
        mapState.fingerOnMap
    LaunchedEffect(toOpen, busy) {
        if (toOpen.isEmpty() || busy) return@LaunchedEffect
        // A moment after the last move, so it doesn't open under a finger about to touch it.
        delay(600)
        drawerOpen = true
    }
    SideEffect { if (inDrawer == DrawerHome) drawer.opensSeen += opens }
    // Nothing left in it: closed (shown so at once, and kept so for when something comes).
    val drawerEmpty = messages.isEmpty() && route.points.isEmpty()
    LaunchedEffect(drawerEmpty) { if (drawerEmpty) drawerOpen = false }
    ChartOverlays(
        small = small,
        room = room,
        lightTop = lightTop,
        haze = timeOffset != 0.0,
        helm = helm,
        tools = {
            MapButton(AppIcons.Layers, "Layers", {
                if (!layersOpen) { windBoxOpen = false; closeCard() }
                layersOpen = !layersOpen
            }, selected = layersOpen)
            MapButton(AppIcons.Time, "Time", {
                if (timelineOpen) timeline.close(send) else { timelineOpen = true; drawerOpen = false; touched++ }
            }, selected = timelineOpen)
        },
        zoomButtons = prefs.zoomButtonsShown(phone),
        onZoom = { by -> mapState.mobFit = false; map?.animateCamera(if (by > 0) CameraUpdateFactory.zoomIn() else CameraUpdateFactory.zoomOut(), 250) },
        onBoat = boat?.let { b -> { following = true; map?.animateCamera(CameraUpdateFactory.newLatLng(LatLng(b.lat, b.lon)), 400) } },
        following = following,
        courseUp = courseUp,
        onOrientation = { up -> set("map.orientation", up) },
        windChip = { modifier ->
            WindChip(windOn, settings, weather, units, windUpdating, { on ->
                if (!on) windBoxOpen = false else windUsed { map?.let(::windDownload) }
                set("map.wind", on)
            }, {
                windUsed { map?.let(::windDownload) }
                layersOpen = false
                closeCard()
                windBoxOpen = !windBoxOpen
            }, modifier)
        },
        alarms = alarmsHere,
        asked = when {
            layersOpen -> ({ LayersSheet(settings, ::set) { layersOpen = false } })
            windSheet -> ({
                WindSheet(
                    settings, weather, units, timeOffset, ::set,
                    onDownload = { map?.let { send(windDownload(it)) } },
                    onCancel = { send(JSONObject().put("cmd", "weather_cancel")) },
                    onClose = { windBoxOpen = false },
                )
            })
            askedCard != null -> askedCard
            suggestCard -> ({
                SuggestCard(
                    suggest ?: JSONObject(), route, units, selectedHazard, suggestReview, { suggestReview = it },
                    onHazard = { h -> onMapTap(LatLng(h.optDouble("lat"), h.optDouble("lon")), -1, h.optInt("id")) },
                    send = send,
                )
            })
            else -> null
        },
        askedKey = askedKey,
        onAskedClose = {
            if (layersOpen) layersOpen = false else if (windSheet) windBoxOpen = false
            else if (askedCard == null && suggestCard) send(JSONObject().put("cmd", "suggest_route_close"))
            else closeCard()
        },
        route = if (route.points.isNotEmpty()) ({
            RouteRow(
                route, units, plan, timelineOpen, planShift,
                messages = messages.size, onMessages = { if (drawerOpen) drawer.closeBySailor() else drawerOpen = true },
                onFollow = { on ->
                    send(JSONObject().put("cmd", "route_follow").put("on", on))
                    // Starting: to the boat, as the desktop's Follow does.
                    if (on) boat?.let { b -> following = true; map?.animateCamera(CameraUpdateFactory.newLatLng(LatLng(b.lat, b.lon)), 400) }
                },
            )
        }) else null,
        routeMore = if (route.points.isNotEmpty()) ({ RouteMore(route, units) { routeSettingsOpen = true } }) else null,
        messages = messages,
        open = drawerOpen && !drawerEmpty,
        full = drawerFull != null && drawerFull == inDrawer,
        onStop = { stop ->
            val what = if (layersOpen || windSheet || askedCard != null || suggestCard) askedKey else DrawerHome
            if (what == DrawerHome) { if (stop == DrawerStop.Folded) drawer.closeBySailor() else drawerOpen = true }
            drawerFull = if (stop == DrawerStop.Full) what else null
        },
        // The sailor has moved the drawer: the map stays where it is.
        onHeld = { coverChecked = true },
        timeline = if (timelineOpen) ({ timeBar(false, windOn) }) else null,
        onCardRect = { cardRect = it },
        onBarRect = { barRect = it },
        onCovered = { if (it != coveredNow) coveredNow = it },
        mapBearing = mapState.bearing,
        // Once a chart is shown and the map has come to rest (before that its zoom is 0).
        zoomText = if (settings.settingOn("display.show_zoom") && feed.chartsetName != null && mapState.camera != null) "Zoom " + zoomShown(mapState.zoom) else null,
        enlarged = enlargedWords(feed.enlarged?.optJSONObject(HomeView)),
        mob = { MobButton(mob != null, pressMob) },
    )
}
