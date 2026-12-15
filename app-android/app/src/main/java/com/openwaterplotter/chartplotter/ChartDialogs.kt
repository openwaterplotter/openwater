package com.openwaterplotter.chartplotter

import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import org.json.JSONObject

// The dialogs AppScreen shows over any page: the track just saved, a marker's kind and
// name, a suggested route being made, and the route's settings.

@Composable
internal fun ChartDialogs(
    feed: CoreFeed, card: TapCardState, routeEdit: RouteEditState, trackSave: TrackSaveState, place: Place,
    send: (JSONObject) -> Unit, closeCard: () -> Unit,
) {
    val settings by feed::settings
    val units = Units(settings, LocalContext.current)
    val trackList by feed::trackList
    val suggest by feed::suggest
    val route by feed::route
    val routeExtras by feed::routeExtras
    var trackNamedId by trackSave::namedId
    var markerSpot by card::markerSpot
    var selectedWp by routeEdit::selectedWp
    var routeSettingsOpen by routeEdit::settingsOpen
    // The track just saved: its name to keep or change.
    trackList.objects().firstOrNull { it.optString("id") == trackNamedId && trackNamedId.isNotEmpty() }?.let { t ->
        TrackSavedDialog(t, units, onRename = { name ->
            send(JSONObject().put("cmd", "track_rename").put("id", t.optString("id")).put("name", name))
            trackNamedId = ""
        }) { trackNamedId = "" }
    }
    markerSpot?.let { spot ->
        MarkerPickDialog(
            onDrop = { icon, name ->
                send(
                    JSONObject().put("cmd", "marker_add").put("lat", spot.latitude).put("lon", spot.longitude)
                        .put("icon", icon).put("name", name)
                )
                markerSpot = null
                closeCard()
            },
            onCancel = { markerSpot = null },
        )
    }
    suggest?.takeIf { place == Place.Chart && suggestStage(it) in setOf("ask", "working", "failed") }?.let { sg ->
        SuggestDialog(sg, units, settings, route.points.size, send)
    }
    if (routeSettingsOpen && route.points.isNotEmpty()) {
        val saved = routeExtras.optJSONArray("saved_routes").objects()
        val linkedId = settings.settingText("nav.route_saved")
        RouteSettingsDialog(
            route, units, settings,
            linked = saved.firstOrNull { it.optString("id") == linkedId && linkedId.isNotEmpty() },
            unsaved = routeExtras.optBoolean("route_unsaved"),
            savedError = routeExtras.optString("saved_error").takeIf { !routeExtras.isNull("saved_error") },
            suggestedName = routeExtras.optString("route_suggested_name").takeIf { !routeExtras.isNull("route_suggested_name") },
            send = send,
            onCleared = { selectedWp = -1; closeCard() },
            onClose = { routeSettingsOpen = false },
        )
    }
}
