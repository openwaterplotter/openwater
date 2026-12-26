package com.openwaterplotter.chartplotter

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.launch
import org.json.JSONObject
import uniffi.chartcore_uniffi.Core

// The app screen's state, kept while Android makes the activity again (a fold, a split screen): the core's state and its poll, the page shown, and the Chart page's state groups.
// The map's objects (ChartMapState) are held only while its MapView is in the composition:
// dropped in the MapView's onDispose (FollowLifecycle, ChartMapState.dropView), which runs
// whenever the activity goes, so an old activity is never kept.
internal class AppViewModel(core: Core) : ViewModel() {
    val feed = CoreFeed(core)
    val mapState = ChartMapState()
    val card = TapCardState()
    val timeline = TimelineState()
    val routeEdit = RouteEditState()
    val drawer = DrawerState()
    val trackSave = TrackSaveState()
    val strip = StripState()
    var place by mutableStateOf(Place.Chart)
    /** Get charts (the chart manager) open over the Chart page. */
    var chartsOpen by mutableStateOf(false)
    /** The page AppScreen last saw shown (read and set there; not Compose state). */
    var placeSeen = Place.Chart
    /**
     * The dashboards as the Dashboard page last made them while none is saved (the Default made
     * for this screen, and Anchoring), so Storage lists the same ones and saving from there keeps
     * them. Not Compose state: Storage reads it as it opens.
     */
    var dashMade: List<JSONObject> = emptyList()
    val tileViews = TileViews()
    /**
     * The crew overboard the Chart page was last opened for (its time; 0: none), so a new activity
     * doesn't open it again. Not Compose state.
     */
    var mobSeen = 0.0

    init {
        viewModelScope.launch { feed.run() }
    }
}
