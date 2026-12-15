package com.openwaterplotter.chartplotter

import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Density
import org.json.JSONObject
import org.maplibre.android.geometry.LatLng

// The Chart page's panels that dashboards show too: the time slider, the helm strip and
// the tap card's content. AppScreen places them; their state is ChartStates.kt's and CoreFeed's.

/**
 * The time slider: along the Chart page's bottom, or filling a dashboard's timeline tile
 * (`inTile`: no close button, it stays). Both move the one time shown. `wind`: whether the chart
 * it's for shows the wind (or one on its dashboard). `onTap` opens a spot's card, as a tap on the
 * chart does.
 */
@Composable
internal fun ChartTimeBar(
    feed: CoreFeed, timeline: TimelineState, routeEdit: RouteEditState, card: TapCardState, place: Place,
    inTile: Boolean, wind: Boolean, send: (JSONObject) -> Unit, onTap: (LatLng, Int, Int) -> Unit,
) {
    val context = LocalContext.current
    val settings by feed::settings
    val weather by feed::weather
    val ships by feed::ships
    val plan by feed::plan
    val route by feed::route
    val selectedWp by routeEdit::selectedWp
    val timeOffset by timeline::offset
    var timeFine by timeline::fine
    var planShift by timeline::planShift
    var touched by timeline::touched
    val windAlong by timeline::windAlong
    var tappedShips by card::tappedShips
    val earliest = if (place == Place.Dashboard) -feed.graphs.back else 0.0
    fun setTimeOffset(seconds: Double) = timeline.set(seconds, earliest, send)
    fun scrubTo(seconds: Double) = timeline.scrub(seconds, earliest, send)
    fun closeTimeline() = timeline.close(send)
    fun onMapTap(at: LatLng, wp: Int, hazard: Int) = onTap(at, wp, hazard)
    val units = Units(settings, context)
    val forecast = weather.optJSONObject("forecast")
    val nowS = System.currentTimeMillis() / 1000.0
    val limit = settings.settingNumber("alarms.ships_distance")
    // Ships passing close within the alarm's distance and the next hour.
    val passes = ships.objects().mapNotNull { s ->
        val cpa = s.opt("cpa_m") as? Number ?: return@mapNotNull null
        val tcpa = s.opt("tcpa_s") as? Number ?: return@mapNotNull null
        if (cpa.toDouble() > limit || tcpa.toDouble() > 3600 || s.opt("aton") is Number) return@mapNotNull null
        Pass(nowS + tcpa.toDouble(), (!s.isNull("alarm") && s.optString("alarm").isNotEmpty()) || s.opt("alarm_in_s") is Number, s.optLong("mmsi"))
    }.sortedBy { it.at }
    // Its rows have fixed heights: its text grows only as far as they have room for (at 200%
    // its buttons and numbers were cut off).
    val sizes = LocalDensity.current
    CompositionLocalProvider(LocalDensity provides Density(sizes.density, minOf(sizes.fontScale, 1.2f))) { TimeBar(
        offset = timeOffset,
        closable = !inTile,
        earliest = if (place == Place.Dashboard) -feed.graphs.back else 0.0,
        inTile = inTile,
        fine = timeFine,
        units = units,
        plan = plan,
        selectedWp = selectedWp,
        passes = passes,
        windTimes = if (wind) forecast?.optJSONArray("times").let { t -> (0 until (t?.length() ?: 0)).map { t!!.optDouble(it) } } else emptyList(),
        windAlong = if (wind) windAlong else null,
        windBandKn = units.windBandKn,
        // While the wind is shown, play stops at the end of its forecast.
        playEnd = if (wind && forecast != null) (forecast.optDouble("last_unix") - nowS).coerceIn(0.0, 365 * 86400.0) else 365 * 86400.0,
        onScrub = ::scrubTo,
        onSet = ::setTimeOffset,
        onFine = { timeFine = it },
        onPick = { i ->
            // That place at the time the boat arrives: the time moves there and its card opens.
            val arrival = plan?.optJSONArray("arrivals")?.opt(i) as? Number
            val p = route.points.getOrNull(i)
            if (arrival != null && p != null) {
                setTimeOffset(arrival.toDouble() - System.currentTimeMillis() / 1000.0)
                // On a dashboard, only the time (no card to open there).
                if (!inTile) onMapTap(p, i, -1)
            }
        },
        // That time, and the ship's card, where it is (as the desktop's showShip).
        onPass = { p ->
            setTimeOffset(p.at - System.currentTimeMillis() / 1000.0)
            if (!inTile) ships.objects().firstOrNull { it.optLong("mmsi") == p.mmsi }?.optJSONObject("position")?.let { pos ->
                onMapTap(LatLng(pos.optDouble("lat"), pos.optDouble("lon")), -1, -1)
                tappedShips = listOf(p.mmsi)
            }
        },
        onLeave = { unix -> send(JSONObject().put("cmd", "route_leave").put("unix", unix)) },
        onPlanShift = { planShift = it },
        onTouch = { touched++ },
        onClose = ::closeTimeline,
    ) }
}

/**
 * The helm strip: the speed while the position is fresh, else why there's none; and the route's.
 * On the Chart page, and following a route in a chart tile. `stripIds`: what it shows, in order
 * (null: the defaults); `starting`: just started, no warning yet; `stripStill`: sitting still.
 */
@Composable
internal fun ChartHelmStrip(
    modifier: Modifier, wide: Boolean, feed: CoreFeed, strip: StripState, stripIds: List<String>?,
    starting: Boolean, stripStill: Boolean, chooseStrip: (List<String>) -> Unit,
) {
    val context = LocalContext.current
    val settings by feed::settings
    val route by feed::route
    val boatInfo by feed::boatInfo
    val boatValues by feed::boatValues
    val connInfo by feed::connInfo
    var stripOpen by strip::open
    var stripChoosing by strip::choosing
    val units = Units(settings, context)
    val shownRoute = route.takeIf { it.points.isNotEmpty() }
    val figures = StripFigures.of(boatInfo, boatValues, units, DashUnits(settings))
    if (stripChoosing) StripEditor(
        stripIds ?: stripDefaults(wide), stripMost(wide), shownRoute, units, figures, modifier,
        onChange = chooseStrip, onDone = { stripChoosing = false },
    ) else {
        val status = if (boatInfo?.stale == false) null
            else if (starting) "Getting your position…"
            else connInfo.optString("no_position").ifEmpty { "Getting your position…" }
        // None of the chosen figures apply (the route's, not following): the speed while moving,
        // so the pill is never empty; nothing while still.
        val cells = stripCells(stripIds ?: stripDefaults(wide), shownRoute, units, figures)
            .ifEmpty { if (stripStill) emptyList() else stripCells(listOf("speed"), shownRoute, units, figures) }
        if (cells.isNotEmpty() || status != null) HelmStrip(
        cells,
        status = status,
        modifier, calm = starting,
        onTap = { stripOpen = !stripOpen },
        card = if (stripOpen) ({
            StripCard(shownRoute, units, figures)
        }) else null,
        onCardClose = { stripOpen = false },
        onChoose = { stripOpen = false; stripChoosing = true },
    )
    }
}

/**
 * The tap card's content: what's at the spot tapped, on the Chart page or a dashboard's chart
 * tile (the desktop's window draws it for whichever chart was tapped).
 */
@Composable
internal fun ChartTapCard(
    feed: CoreFeed, card: TapCardState, routeEdit: RouteEditState, timeline: TimelineState, place: Place,
    small: Boolean, watchedShips: List<Long>, setWatching: (Long, Boolean) -> Unit, send: (JSONObject) -> Unit,
    closeCard: () -> Unit, askTide: (LatLng) -> Unit,
) {
    val context = LocalContext.current
    val settings by feed::settings
    val ships by feed::ships
    val boat by feed::boat
    val boatInfo by feed::boatInfo
    val route by feed::route
    val routeExtras by feed::routeExtras
    val plan by feed::plan
    val markers by feed::markers
    val trackRecording by feed::trackRecording
    val chartsetName by feed::chartsetName
    val tapped by card::tapped
    val explain by card::explain
    val tide by card::tide
    var tideOpen by card::tideOpen
    var tideStationChosen by card::tideStationChosen
    var currentOpen by card::currentOpen
    val tappedShips by card::tappedShips
    val boatTapped by card::boatTapped
    val windHere by card::windHere
    val currentHere by card::currentHere
    val tappedMarker by card::tappedMarker
    var markerSpot by card::markerSpot
    val tileTapKey by card::tileKey
    var selectedWp by routeEdit::selectedWp
    var selectedHazard by routeEdit::selectedHazard
    var timelineOpen by timeline::open
    val timeOffset by timeline::offset
    var touched by timeline::touched
    val earliest = if (place == Place.Dashboard) -feed.graphs.back else 0.0
    fun scrubTo(seconds: Double) = timeline.scrub(seconds, earliest, send)
    val units = Units(settings, context)
    val shipViews = tappedShips.mapNotNull { mm -> ships.objects().firstOrNull { it.optLong("mmsi") == mm } }
    TapCard(
        explain, tide,
        TideActions(
            tideOpen, { tideOpen = it },
            onStation = { id -> tideStationChosen = id; tapped?.let(askTide) },
            offset = timeOffset,
            onScrub = if (place == Place.Chart) ({ t -> timelineOpen = true; touched++; scrubTo(t) }) else null,
        ),
        chartsetName, units, small, closeCard,
        top = {
            if (boatTapped) boatInfo?.let { b ->
                BoatBox(b, units, trackRecording?.opt("start_unix") is Number, onRecord = {
                    send(JSONObject().put("cmd", "track_start"))
                    closeCard()
                }) { markerSpot = LatLng(b.lat, b.lon) }
            }
            for (s in shipViews) {
                val mmsi = s.optLong("mmsi")
                ShipBox(s, units, settings.settingNumber("alarms.ships_distance"), watching = mmsi in watchedShips, onWatch = { setWatching(mmsi, it) })
            }
            currentHere?.let { CurrentBox(it, units, timeOffset, currentOpen, { currentOpen = it }) { t -> timelineOpen = true; touched++; scrubTo(t) } }
        },
        wind = windHere?.let { w -> {
            WindHereBox(w, units, tapped?.let { windArrival(route, selectedWp, it, plan) })
        } },
        // A suggested route from the boat or the route's end to here (FR-NAV-015): at
        // the end of the card, as it's always there. The Chart
        // page's, not a dashboard tile's; not on a route point, a hazard or the boat.
        bottom = if (tileTapKey.isEmpty() && !boatTapped && selectedWp < 0 && selectedHazard < 0 &&
            !route.following && (boat != null || route.points.isNotEmpty())) ({
            RouteFromButtons(boat != null, route.points.size) { fromBoat ->
                tapped?.let { at ->
                    send(JSONObject().put("cmd", "suggest_route_open").put("from_boat", fromBoat)
                        .put("lat", at.latitude).put("lon", at.longitude))
                }
                closeCard()
            }
        }) else null,
    ) {
        RouteActions(
            tapped, route, selectedWp, selectedHazard, routeExtras, units,
            onAdd = { at ->
                send(JSONObject().put("cmd", "route_add").put("lat", at.latitude).put("lon", at.longitude))
                closeCard()
                selectedWp = route.points.size
            },
            onDelete = { i ->
                send(JSONObject().put("cmd", "route_delete").put("index", i))
                closeCard()
                selectedWp = -1
            },
            onAck = { id ->
                send(JSONObject().put("cmd", "route_hazard_ack").put("id", id))
                closeCard()
                selectedHazard = -1
            },
            onDropMarker = { at -> markerSpot = at },
            dropMarker = !boatTapped,
        )
        markers?.optJSONObject(tappedMarker)?.takeIf { selectedWp < 0 && selectedHazard < 0 }?.let { mk ->
            val i = tappedMarker
            MarkerBox(
                mk, units,
                onClear = {
                    send(JSONObject().put("cmd", "marker_show").put("index", i).put("at", mk.optDouble("at_unix")).put("shown", false))
                    closeCard()
                },
                onDelete = {
                    send(JSONObject().put("cmd", "marker_delete").put("index", i).put("at", mk.optDouble("at_unix")))
                    closeCard()
                },
            )
        }
    }
}
