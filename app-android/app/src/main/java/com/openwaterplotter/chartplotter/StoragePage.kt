package com.openwaterplotter.chartplotter

import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.calculateStartPadding
import androidx.compose.ui.platform.LocalLayoutDirection
import android.content.Context
import android.net.Uri
import android.os.StatFs
import android.provider.DocumentsContract
import android.util.Log
import android.provider.OpenableColumns
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.zIndex
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.layout.offset
import kotlin.math.roundToInt
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.time.LocalDate
import java.util.Locale

// ---- Storage (ADR-0009): what's kept on this device, as the desktop's
// StoragePage.qml. Sections down the left (or a list, then a page, on a phone): saved routes,
// tracks (FR-NAV-005), markers (FR-NAV-014) and charts (FR-CHM-004). A row picked shows its
// buttons: Load puts it on the chart, Clear takes it off (it's kept), Rename, Delete (asked
// first). The "On the chart" badge goes to it there. Search by name, sort by date or name (charts
// by size or name); under the sections, the space used and free.
//
// Import and Export (FR-NAV-007, ADR-0009 §4): each section its own kind of GPX. Android's own
// file picker chooses the file (Downloads, a drive, cloud storage...): an import is copied to the
// app's cache for the core to read; an export is written there by the core, then copied to the
// place picked. Dashboards come with the dashboards (not on Android yet). ----

private val PageBg get() = tc(0xFFF4F6F8)
private val ListBg get() = tc(0xFFE9EDF0)
private val Ink get() = tc(0xFF1B1F24)
private val Soft get() = tc(0xFF5B6670)
private val Dark get() = tc(0xFF1E2A33)
private val Danger get() = tc(0xFFB42318)
private val Accent get() = tk(0xFF1D4ED8)

private fun JSONObject.text(key: String): String? = optString(key).takeIf { !isNull(key) && it.isNotEmpty() }
private fun JSONObject.num(key: String): Double? = (opt(key) as? Number)?.toDouble()

private fun counted(n: Int, what: String) = if (n == 1) "1 $what" else "$n ${what}s"

private fun sizeText(bytes: Long): String {
    if (bytes >= 1_000_000_000) return "%.1f GB".format(Locale.US, bytes / 1e9)
    val mb = bytes / 1e6
    if (mb < 0.1) return "under 0.1 MB"
    return (if (mb < 10) "%.1f".format(Locale.US, mb) else Math.round(mb).toString()) + " MB"
}

private class StoreSection(val id: String, val title: String)

private val StoreSections = listOf(
    StoreSection("routes", "Routes"), StoreSection("tracks", "Tracks"), StoreSection("markers", "Markers"),
    StoreSection("dashboards", "Dashboards"), StoreSection("charts", "Charts"),
)

/** What Storage needs from the core's state (the chart page passes it on while Storage shows). */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun StoragePage(
    state: JSONObject,
    settings: JSONObject,
    route: RouteInfo,
    units: Units,
    send: (JSONObject) -> Unit,
    // What the phone's bars take of the page's edges.
    room: PaddingValues,
    onGetCharts: () -> Unit,
    onShowRoute: () -> Unit,
    onShowTrack: (String) -> Unit,
    onShowMarker: (Int) -> Unit,
    onShowDash: (String) -> Unit,
    // The dashboards the Dashboard page made while none is saved (AppViewModel.dashMade).
    dashMade: List<JSONObject> = emptyList(),
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var section by rememberSaveable { mutableStateOf("routes") }
    var open by rememberSaveable { mutableStateOf(false) }
    // The row picked ("route:<id>", "track:<id>", "marker:<index>", "chart:<title>"), renaming it,
    // its Delete asked; exporting (ticked keys); the search and the sort.
    var picked by remember { mutableStateOf("") }
    var renaming by remember { mutableStateOf(false) }
    var deleteAsked by remember { mutableStateOf(false) }
    var exporting by remember { mutableStateOf(false) }
    var chosen by remember { mutableStateOf(emptyList<String>()) }
    var searching by remember { mutableStateOf(false) }
    var search by remember { mutableStateOf("") }
    var sortBy by remember { mutableStateOf("date") }
    var sortUp by remember { mutableStateOf(false) }
    var chartSortBy by remember { mutableStateOf("size") }
    var chartSortUp by remember { mutableStateOf(false) }
    // A route to load or clear while the one on the chart has changes not saved: asked first.
    var routePending by remember { mutableStateOf<String?>(null) }
    fun pick(key: String) { picked = if (picked == key) "" else key; renaming = false; deleteAsked = false }
    fun choose(id: String) {
        section = id; open = true
        picked = ""; exporting = false; search = ""; searching = false
    }

    val routes = state.optJSONArray("saved_routes").objects()
    val tracks = state.optJSONArray("tracks").objects()
    val markers = state.optJSONArray("markers").objects()
    val charts = state.optJSONObject("charts") ?: JSONObject()
    val onDevice = charts.optJSONArray("on_device").objects()
    // The dashboards (setting "dashboards.list"), in their swipe order; while none is saved, the
    // ones the Dashboard page made for this screen.
    val dashSaved = settings.settingArray("dashboards.list").objects()
    val allDashes = dashSaved.ifEmpty { dashMade }
    fun set(key: String, value: Any) = send(JSONObject().put("cmd", "settings_set").put("key", key).put("value", value))
    fun saveDashList(list: List<JSONObject>) {
        val out = JSONArray()
        list.forEach { out.put(JSONObject(it.toString()).apply { remove("made") }) }
        set("dashboards.list", out)
    }
    // The one the Dashboard page shows, kept on one that swipes when that one goes or is hidden.
    fun showNext(list: List<JSONObject>, gone: String) {
        if (settings.settingText("dashboards.shown").let { it.isNotEmpty() && it != gone }) return
        list.firstOrNull { !it.optBoolean("hidden") && it.optString("id") != gone }?.let { set("dashboards.shown", it.optString("id")) }
    }
    // After adding dashboards from a file: what was added, or what there was no room for.
    var importNote by remember { mutableStateOf("") }
    // Dragging a dashboard by its grip: it follows the finger at once (no long press), the others
    // slide aside to show where it will go, and the order changes when it's let go.
    var dragFrom by remember { mutableIntStateOf(-1) }
    var dragTo by remember { mutableIntStateOf(-1) }
    var dragDy by remember { mutableFloatStateOf(0f) }
    var dragAwait by remember { mutableStateOf(false) }
    val rowHeights = remember { mutableStateMapOf<Int, Int>() }
    val dashOrder = allDashes.joinToString(",") { it.optString("id") }
    // The new order arrived (or never will): the rows go back to their places.
    LaunchedEffect(dashOrder) { dragFrom = -1; dragTo = -1; dragDy = 0f; dragAwait = false }
    LaunchedEffect(dragAwait) { if (dragAwait) { delay(1500); dragFrom = -1; dragTo = -1; dragDy = 0f; dragAwait = false } }
    val counts = mapOf(
        "dashboards" to allDashes.size,
        "routes" to routes.size, "tracks" to tracks.size, "markers" to markers.size,
        "charts" to onDevice.sumOf { it.optInt("charts") },
    )
    val linkedId = settings.settingText("nav.route_saved")
    val recording = state.optJSONObject("track_recording")?.num("start_unix") != null

    fun <T> arrange(items: List<T>, name: (T) -> String, date: (T) -> Double): List<T> {
        val q = search.trim().lowercase()
        val out = items.filter { q.isEmpty() || name(it).lowercase().contains(q) }
        return if (sortBy == "name") {
            out.sortedWith(compareBy<T, String>(String.CASE_INSENSITIVE_ORDER) { name(it) }.let { if (sortUp) it else it.reversed() })
        } else out.sortedBy { date(it) }.let { if (sortUp) it else it.reversed() }
    }
    fun sortOn(by: String) { if (sortBy == by) sortUp = !sortUp else { sortBy = by; sortUp = by == "name" } }
    fun chartSortOn(by: String) { if (chartSortBy == by) chartSortUp = !chartSortUp else { chartSortBy = by; chartSortUp = by == "name" } }

    val routeRows = arrange(routes, { it.optString("name") }, { it.num("saved_unix") ?: 0.0 })
    val trackRows = arrange(tracks, { it.optString("name") }, { it.num("start_unix") ?: 0.0 })
    val markerRows = arrange(markers.withIndex().toList(), { markerName(it.value) }, { (it.value.num("at_unix") ?: 0.0) + it.index * 1e-6 })
    val chartRows = run {
        val q = search.trim().lowercase()
        val out = onDevice.filter { q.isEmpty() || it.optString("title").lowercase().contains(q) }
        val sorted = if (chartSortBy == "name") out.sortedBy { it.optString("title").lowercase() } else out.sortedBy { it.optLong("size") }
        if (chartSortUp) sorted else sorted.reversed()
    }
    val sectionKeys = when (section) {
        "routes" -> routeRows.map { "route:" + it.optString("id") }
        "tracks" -> trackRows.map { "track:" + it.optString("id") }
        "markers" -> markerRows.map { "marker:" + it.index }
        "dashboards" -> allDashes.map { "dashboard:" + it.optString("id") }
        else -> emptyList()
    }
    val kind = section.dropLast(1)
    val total = counts[section] ?: 0

    // ---- The space used and free, counted when shown and after changes. ----
    var use by remember { mutableStateOf<LongArray?>(null) }
    LaunchedEffect(routes.size, tracks.size, markers.size, onDevice.size, charts.optString("chartset")) {
        delay(300)
        use = withContext(Dispatchers.IO) { diskUse(context, charts.optString("chartset")) }
    }

    // ---- Import: Android's picker, a copy in the cache, the core reads it. ----
    val importer = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        scope.launch {
            val path = withContext(Dispatchers.IO) { runCatching { copyIn(context, uri) }.getOrNull() }
            if (path != null) send(JSONObject().put("cmd", "import_read").put("path", path))
        }
    }
    // ---- Export: the core writes the file in the cache (whole, then renamed into place), then it's
    // copied to the place picked. ----
    // Dashboards go in a file of their own (.owdash), for another screen with this app.
    val dashFile = section == "dashboards"
    val exportName = "OpenWater $section ${LocalDate.now()}" + if (dashFile) ".owdash" else ".gpx"
    // Why the last export to the place picked failed ("" for none); the core's own errors are
    // its saved_error, shown beside it.
    var exportError by remember { mutableStateOf("") }
    val stateNow by rememberUpdatedState(state)
    fun exportTo(uri: Uri) {
        val keys = chosen
        exporting = false
        exportError = ""
        val doneBefore = stateNow.optLong("exports_done")
        scope.launch {
            val ext = if (dashFile) ".owdash" else ".gpx"
            val name = withContext(Dispatchers.IO) { displayName(context, uri) } ?: exportName
            val file = File(File(context.cacheDir, "export").apply { mkdirs() }, name.let { if (it.endsWith(ext)) it else it.substringBeforeLast('.') + ext })
            file.delete()
            fun of(prefix: String) = JSONArray(keys.filter { it.startsWith(prefix) }.map { it.removePrefix(prefix) })
            // The dashboards ticked, whole, in their order.
            val dashes = JSONArray()
            allDashes.filter { "dashboard:" + it.optString("id") in keys }.forEach { dashes.put(JSONObject(it.toString()).apply { remove("made") }) }
            send(
                JSONObject().put("cmd", "export").put("path", file.absolutePath)
                    .put("routes", of("route:")).put("tracks", of("track:"))
                    .put("markers", JSONArray(keys.filter { it.startsWith("marker:") }.map { it.removePrefix("marker:").toInt() }))
                    .put("dashboards", dashes)
            )
            // The core writes the file whole and then renames it into place (saved::write_whole),
            // and counts the export done either way (exports_done), its saved_error saying why one
            // failed. Only then is the document the picker made written; otherwise it's removed,
            // not left empty.
            var waited = 0
            while (stateNow.optLong("exports_done") == doneBefore && waited < 30_000) {
                delay(100)
                waited += 100
            }
            val finished = stateNow.optLong("exports_done") != doneBefore
            val written = finished && file.exists()
            val copied = withContext(Dispatchers.IO) {
                val result = if (!written) Result.failure(IllegalStateException("not written"))
                else runCatching {
                    val out = context.contentResolver.openOutputStream(uri, "wt") ?: error("can't open")
                    out.use { o -> file.inputStream().use { it.copyTo(o) } }
                }
                file.delete()
                if (result.isFailure) runCatching { DocumentsContract.deleteDocument(context.contentResolver, uri) }
                result
            }
            if (copied.isFailure) {
                Log.w("Storage", "export to $uri failed", copied.exceptionOrNull())
                exportError = when {
                    written -> "Couldn't save the file there. Try another place."
                    finished -> "" // its saved_error says why
                    else -> "Couldn't export: it took too long. Try again."
                }
            }
        }
    }
    val exporter = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/gpx+xml")) { uri -> if (uri != null) exportTo(uri) }
    val dashExporter = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/octet-stream")) { uri -> if (uri != null) exportTo(uri) }

    BoxWithConstraintsPage { wide ->
        BackHandler(enabled = !wide && open) { open = false }
        val list: @Composable (Modifier) -> Unit = { mod ->
            Column(mod.background(ListBg).padding(room.part(end = !wide)).padding(top = 12.dp)) {
                Text("Storage", Modifier.padding(start = 16.dp, bottom = 8.dp), fontSize = 22.sp, fontWeight = FontWeight.Bold, color = Ink)
                for (s in StoreSections) {
                    val current = wide && section == s.id
                    Row(
                        Modifier.fillMaxWidth().height(56.dp).background(if (current) tc(0xFFFFFFFF) else Color.Transparent)
                            .clickable { choose(s.id) }.padding(horizontal = 16.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(s.title, Modifier.weight(1f), fontSize = 17.sp, fontWeight = if (current) FontWeight.Bold else null, color = Ink)
                        counts[s.id]?.takeIf { it > 0 }?.let { Text("$it", fontSize = 15.sp, color = Soft) }
                    }
                }
                Spacer(Modifier.weight(1f))
                // The space used and free on this device.
                Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    Text("On this device", fontSize = 14.sp, fontWeight = FontWeight.Bold, color = Soft)
                    val u = use
                    for ((label, i) in listOf("Charts" to 0, "Saved" to 1, "Weather" to 2, "Free" to 3)) {
                        Row {
                            Text(label, Modifier.weight(1f), fontSize = 15.sp, color = Ink)
                            Text(u?.get(i)?.takeIf { it >= 0 }?.let { sizeText(it) } ?: "—", fontSize = 15.sp, fontWeight = FontWeight.Bold, color = Ink)
                        }
                    }
                }
            }
        }
        val content: @Composable (Modifier) -> Unit = { mod ->
            Column(
                mod.padding(room.part(start = !wide, bottom = false)).verticalScroll(rememberScrollState()).padding(horizontal = 20.dp, vertical = 16.dp)
                    .padding(bottom = room.calculateBottomPadding()),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    if (!wide) IconButton(onClick = { open = false }) { Icon(AppIcons.Back, contentDescription = "Back", tint = Ink) }
                    Text(StoreSections.first { it.id == section }.title, fontSize = 22.sp, fontWeight = FontWeight.Bold, color = Ink)
                }
                Column(Modifier.widthIn(max = 640.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    // Import and Export (while exporting, what to do with the rows ticked), the
                    // search and the sort.
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        if (section == "charts") BarButton("Get charts", null, Ink, onGetCharts, bold = false)
                        else if (!exporting) {
                            BarButton("Import", null, Ink, { importer.launch(arrayOf("*/*")) }, bold = false)
                            BarButton("Export", null, Ink, { picked = ""; chosen = sectionKeys; exporting = true }, bold = false)
                        }
                        if (total > 1 && !exporting && section != "dashboards") {
                            SearchButton(searching) { searching = !searching; if (!searching) search = "" }
                            if (section == "charts") {
                                SortButton("Size", chartSortBy == "size", chartSortUp) { chartSortOn("size") }
                                SortButton("Name", chartSortBy == "name", chartSortUp) { chartSortOn("name") }
                            } else {
                                SortButton("Date", sortBy == "date", sortUp) { sortOn("date") }
                                SortButton("Name", sortBy == "name", sortUp) { sortOn("name") }
                            }
                        }
                    }
                    if (searching) {
                        OutlinedTextField(
                            search, { search = it }, label = { Text("Search by name") }, singleLine = true,
                            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                            modifier = Modifier.fillMaxWidth(),
                        )
                    }
                    if (exporting) {
                        Text(
                            if (dashFile) "Check the dashboards to put in the file. Another screen with this app can import it."
                            else "Check the $section to put in the file. Other apps and chartplotters can open it (GPX).",
                            fontSize = 15.sp, color = Soft,
                        )
                        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            BarButton(
                                if (chosen.isNotEmpty()) "Export " + counted(chosen.size, kind) else "Export",
                                if (chosen.isNotEmpty()) Dark else tc(0xFF9AA5AE), tc(0xFFFFFFFF),
                                { if (chosen.isNotEmpty()) (if (dashFile) dashExporter else exporter).launch(exportName) },
                            )
                            BarButton("Cancel", null, Ink, { exporting = false }, bold = false)
                        }
                        TickAllRow(if (search.isNotBlank()) "All $section shown" else "All $section", sectionKeys, chosen) { chosen = it }
                    }
                    state.text("saved_error")?.let { Text(it, fontSize = 15.sp, color = Danger) }
                    if (exportError.isNotEmpty()) Text(exportError, fontSize = 15.sp, color = Danger)
                    if (total > 0 && search.isNotBlank() && (if (section == "charts") chartRows.isEmpty() else sectionKeys.isEmpty())) {
                        Text("No $section named like “${search.trim()}”.", fontSize = 15.sp, color = Soft)
                    }
                    fun rowState(key: String) = RowState(key, picked == key && !exporting, exporting, key in chosen)
                    val tick = { key: String -> chosen = if (key in chosen) chosen - key else chosen + key }
                    when (section) {
                        "routes" -> {
                            val note = when {
                                routes.isEmpty() -> "No saved routes yet. Make a route on the chart, then save it from the route's Settings."
                                route.following -> "Stop following the route on the chart to load another."
                                route.points.isEmpty() -> ""
                                else -> "Loading one replaces the route on the chart."
                            }
                            if (note.isNotEmpty() && !exporting) Text(note, fontSize = 15.sp, color = Soft)
                            for (r in routeRows) {
                                val id = r.optString("id")
                                val onChart = id == linkedId
                                val rs = rowState("route:$id")
                                ListRow(rs, onChart, tk(0xFF1D4ED8), null, onShowRoute, { pick(rs.key) }, tick) {
                                    Text(r.optString("name"), fontSize = 17.sp, fontWeight = FontWeight.Bold, color = Ink)
                                    Text(
                                        listOfNotNull(
                                            units.distance(r.optDouble("length_m", 0.0)),
                                            counted(r.optInt("points"), "route point"),
                                            r.num("saved_unix")?.let { "saved " + units.pastTime(it) },
                                        ).joinToString(" · "),
                                        fontSize = 14.sp, color = Soft,
                                    )
                                    if (rs.picked) RowActions(
                                        load = if (route.following) null else (if (onChart) "Clear" else "Load"),
                                        onLoad = {
                                            val what = if (onChart) "clear" else "load:$id"
                                            if (state.optBoolean("route_unsaved") && route.points.isNotEmpty()) routePending = what
                                            else { routeDo(what, send); picked = "" }
                                        },
                                        name = r.optString("name"), what = "saved route",
                                        renaming = renaming, deleteAsked = deleteAsked,
                                        setRenaming = { renaming = it }, setDeleteAsked = { deleteAsked = it },
                                        onRename = { n -> send(JSONObject().put("cmd", "route_saved_rename").put("id", id).put("name", n)); picked = "" },
                                        onDelete = { send(JSONObject().put("cmd", "route_saved_delete").put("id", id)); picked = "" },
                                    )
                                }
                            }
                        }
                        "tracks" -> {
                            if (tracks.isEmpty()) {
                                Text(
                                    if (recording) "The track being recorded is added here when you stop it."
                                    else "No tracks yet. Tap your boat on the chart and choose Record track.",
                                    fontSize = 15.sp, color = Soft,
                                )
                            }
                            for (t in trackRows) {
                                val id = t.optString("id")
                                val shown = t.optBoolean("shown")
                                val rs = rowState("track:$id")
                                ListRow(rs, shown, tk(0xFFFACC15), tk(0xFF713F12), { onShowTrack(id) }, { pick(rs.key) }, tick) {
                                    Text(t.optString("name"), fontSize = 17.sp, fontWeight = FontWeight.Bold, color = Ink)
                                    val start = t.num("start_unix")
                                    val end = t.num("end_unix")
                                    Text(
                                        listOfNotNull(
                                            units.distance(t.optDouble("length_m", 0.0)),
                                            if (start != null && end != null) units.duration(end - start) else null,
                                            start?.let { units.pastTime(it) },
                                        ).joinToString(" · "),
                                        fontSize = 14.sp, color = Soft,
                                    )
                                    if (rs.picked) RowActions(
                                        load = if (shown) "Clear" else "Load",
                                        onLoad = { send(JSONObject().put("cmd", "track_show").put("id", id).put("on", !shown)) },
                                        name = t.optString("name"), what = "track",
                                        renaming = renaming, deleteAsked = deleteAsked,
                                        setRenaming = { renaming = it }, setDeleteAsked = { deleteAsked = it },
                                        onRename = { n -> send(JSONObject().put("cmd", "track_rename").put("id", id).put("name", n)); picked = "" },
                                        onDelete = { send(JSONObject().put("cmd", "track_delete").put("id", id)); picked = "" },
                                    )
                                }
                            }
                        }
                        "markers" -> {
                            if (markers.isEmpty()) {
                                Text("No markers yet. Tap the chart or your boat and choose Marker.", fontSize = 15.sp, color = Soft)
                            }
                            val density = LocalDensity.current.density
                            for ((i, m) in markerRows) {
                                val shown = m.opt("shown") != false
                                val rs = rowState("marker:$i")
                                ListRow(rs, shown, null, null, { onShowMarker(i) }, { pick(rs.key) }, tick) {
                                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                                        val icon = remember(m.optString("icon"), Theme.palette) { markerBitmap(m.optString("icon"), density, 36f).asImageBitmap() }
                                        Image(icon, contentDescription = null, Modifier.size(36.dp))
                                        Column {
                                            Text(markerName(m), fontSize = 17.sp, fontWeight = FontWeight.Bold, color = Ink, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                            Text(
                                                listOfNotNull(
                                                    markerLabel(m.optString("icon")).takeIf { it != markerName(m) },
                                                    m.num("at_unix")?.let { units.pastTime(it) },
                                                    positionText(m.optDouble("lat"), m.optDouble("lon")),
                                                ).joinToString(" · "),
                                                fontSize = 14.sp, color = Soft,
                                            )
                                        }
                                    }
                                    if (rs.picked) RowActions(
                                        load = if (shown) "Clear" else "Load",
                                        onLoad = { send(JSONObject().put("cmd", "marker_show").put("index", i).put("at", m.optDouble("at_unix")).put("shown", !shown)) },
                                        name = markerName(m), what = "marker",
                                        renaming = renaming, deleteAsked = deleteAsked,
                                        setRenaming = { renaming = it }, setDeleteAsked = { deleteAsked = it },
                                        onRename = { n -> send(JSONObject().put("cmd", "marker_rename").put("index", i).put("at", m.optDouble("at_unix")).put("name", n)); picked = "" },
                                        onDelete = { send(JSONObject().put("cmd", "marker_delete").put("index", i).put("at", m.optDouble("at_unix"))); picked = "" },
                                    )
                                }
                            }
                        }
                        "dashboards" -> {
                            if (importNote.isNotEmpty() && !exporting) Text(importNote, fontSize = 15.sp, color = Soft)
                            if (!exporting && allDashes.size > 1) {
                                Text("In the order they swipe on the Dashboard page. Drag one by the dots on its left to change the order.", fontSize = 15.sp, color = Soft)
                            }
                            val shownCount = allDashes.count { !it.optBoolean("hidden") }
                            val gapPx = with(LocalDensity.current) { 10.dp.toPx() }
                            // The row the dragged one's middle is past: where it would go.
                            fun target(): Int {
                                val tops = allDashes.indices.runningFold(0f) { y, j -> y + (rowHeights[j] ?: 0) + gapPx }
                                val middle = tops[dragFrom] + (rowHeights[dragFrom] ?: 0) / 2f + dragDy
                                var to = dragFrom
                                for (j in allDashes.indices) {
                                    if (j == dragFrom) continue
                                    val mid = tops[j] + (rowHeights[j] ?: 0) / 2f
                                    if (j > dragFrom && middle > mid) to = j
                                    if (j < dragFrom && middle < mid && to == dragFrom) to = j
                                }
                                return to
                            }
                            val step = if (dragFrom >= 0) (rowHeights[dragFrom] ?: 0) + gapPx else 0f
                            for ((i, d) in allDashes.withIndex()) {
                                val id = d.optString("id")
                                val hidden = d.optBoolean("hidden")
                                val rs = rowState("dashboard:$id")
                                val made = DashLayout.madeOn(d)
                                val shift = when {
                                    dragFrom < 0 -> 0f
                                    i == dragFrom -> dragDy
                                    dragFrom < dragTo && i in dragFrom + 1..dragTo -> -step
                                    dragTo < dragFrom && i in dragTo until dragFrom -> step
                                    else -> 0f
                                }
                                Row(
                                    Modifier.offset { IntOffset(0, shift.roundToInt()) }.zIndex(if (i == dragFrom) 1f else 0f)
                                        .onSizeChanged { rowHeights[i] = it.height },
                                    verticalAlignment = Alignment.CenterVertically,
                                ) {
                                    if (allDashes.size > 1 && !exporting && !renaming) {
                                        Grip(Modifier.pointerInput(i, dashOrder) {
                                            detectDragGestures(
                                                onDragStart = { dragFrom = i; dragTo = i; dragDy = 0f; dragAwait = false },
                                                onDrag = { change, by -> change.consume(); dragDy += by.y; dragTo = target() },
                                                onDragEnd = {
                                                    if (dragTo >= 0 && dragTo != dragFrom) {
                                                        // Stays where it was dropped until the new order arrives.
                                                        saveDashList(DashLayout.moved(allDashes, id, dragTo - dragFrom))
                                                        dragAwait = true
                                                    } else { dragFrom = -1; dragTo = -1; dragDy = 0f }
                                                },
                                                onDragCancel = { dragFrom = -1; dragTo = -1; dragDy = 0f },
                                            )
                                        })
                                    }
                                    Box(Modifier.weight(1f)) {
                                        // Shown on the Dashboard page (it swipes there).
                                        ListRow(rs, !hidden, null, null, { onShowDash(id) }, { pick(rs.key) }, tick, badge = "Shown") {
                                            Text(d.optString("name"), fontSize = 17.sp, fontWeight = FontWeight.Bold, color = Ink)
                                            if (made != null) Text(
                                                (if (d.optBoolean("made")) "Made for this screen"
                                                else "Built on a ${made.cols} × ${made.rows} grid (about a ${made.inches}″ screen)") +
                                                    " · " + counted(made.tiles, "tile") + if (hidden) " · Hidden" else "",
                                                fontSize = 14.sp, color = Soft,
                                            )
                                            if (rs.picked) RowActions(
                                                load = null, onLoad = {}, name = d.optString("name"), what = "dashboard",
                                                renaming = renaming, deleteAsked = deleteAsked,
                                                setRenaming = { renaming = it }, setDeleteAsked = { deleteAsked = it },
                                                onRename = { n ->
                                                    saveDashList(allDashes.map { if (it.optString("id") == id) JSONObject(it.toString()).put("name", n.take(40)) else it })
                                                    picked = ""
                                                },
                                                onDelete = {
                                                    val rest = allDashes.filter { it.optString("id") != id }
                                                    saveDashList(rest)
                                                    showNext(rest, id)
                                                    picked = ""
                                                },
                                            ) {
                                                if (!hidden) BarButton("Show", null, Ink, { onShowDash(id) }, bold = false)
                                                // Hidden: kept here, left out of the Dashboard page's
                                                // swipe. The last one shown stays.
                                                if (hidden || shownCount > 1) BarButton(if (hidden) "Unhide" else "Hide", null, Ink, {
                                                    val list = allDashes.map {
                                                        if (it.optString("id") != id) it
                                                        else JSONObject(it.toString()).apply { if (hidden) remove("hidden") else put("hidden", true) }
                                                    }
                                                    saveDashList(list)
                                                    if (!hidden) showNext(list, id)
                                                }, bold = false)
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        "charts" -> {
                            val job = charts.optJSONObject("job")
                            val err = charts.text("last_error")
                            if (job != null || err != null) {
                                Text(
                                    if (job == null) err!! else if (job.optString("kind") == "remove") "Removing charts…" else "Working on the charts…",
                                    fontSize = 15.sp, color = if (job != null) Soft else Danger,
                                )
                            }
                            if (onDevice.isEmpty()) {
                                Text("No charts on this device yet. Get charts opens the chart manager, where you pick the area on the map.", fontSize = 15.sp, color = Soft)
                            }
                            for (c in chartRows) {
                                val title = c.optString("title")
                                val n = c.optInt("charts")
                                val rs = rowState("chart:$title")
                                ListRow(rs, false, null, null, {}, { pick(rs.key) }, tick) {
                                    Text(title, fontSize = 17.sp, fontWeight = FontWeight.Bold, color = Ink)
                                    Text(counted(n, "chart") + " · " + sizeText(c.optLong("size")), fontSize = 14.sp, color = Soft)
                                    if (rs.picked) {
                                        if (deleteAsked) {
                                            Text(
                                                (if (n == 1) "Remove this chart" else "Remove these $n charts") + " from this device? They can be downloaded again later.",
                                                fontSize = 15.sp, fontWeight = FontWeight.Bold, color = Danger,
                                            )
                                        }
                                        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                            if (deleteAsked) BarButton("Keep them", null, Ink, { deleteAsked = false }, bold = false)
                                            BarButton(if (deleteAsked) "Confirm" else "Remove", null, if (job != null) tc(0xFF9AA5AE) else Danger, {
                                                if (job == null) {
                                                    if (!deleteAsked) deleteAsked = true
                                                    else { send(JSONObject().put("cmd", "charts_remove_titled").put("title", title)); picked = "" }
                                                }
                                            }, bold = false)
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        if (wide) {
            Row(Modifier.fillMaxSize()) {
                list(Modifier.width(220.dp + room.calculateStartPadding(LocalLayoutDirection.current)).fillMaxHeight())
                content(Modifier.weight(1f).fillMaxHeight())
            }
        } else if (open) content(Modifier.fillMaxSize()) else list(Modifier.fillMaxSize())
    }

    // ---- What a file read for importing holds, of this section's kind: ticked to add. ----
    state.optJSONObject("import")?.takeIf { it.has("file_name") }?.let { file ->
        if (section == "dashboards") DashImportDialog(file, onAdd = { picked ->
            val r = DashLayout.withImported(allDashes, picked)
            if (r.second > 0) saveDashList(r.first)
            importNote = if (r.third > 0) "Added " + counted(r.second, "dashboard") + ". There's room for " + DashLayout.MOST_DASHBOARDS +
                " dashboards: " + counted(r.third, "dashboard") + " couldn't be added." else "Added " + counted(r.second, "dashboard") + "."
            send(JSONObject().put("cmd", "import_close"))
        }, onClose = { send(JSONObject().put("cmd", "import_close")) })
        else ImportDialog(file, section, units, send)
    }
    // ---- Loading or clearing a route with changes not saved: Save first, Don't save, Cancel. ----
    routePending?.let { what ->
        val linked = routes.firstOrNull { it.optString("id") == linkedId && linkedId.isNotEmpty() }
        RouteSaveDialog(what, linked, state.optString("route_suggested_name"), onSave = { name ->
            send(JSONObject().put("cmd", "route_save").put("utc_offset_min", utcOffsetMin()).apply { if (linked == null) put("name", name) })
            routeDo(what, send)
            routePending = null
            picked = ""
        }, onDont = { routeDo(what, send); routePending = null; picked = "" }, onCancel = { routePending = null })
    }
}

/** Load a saved route ("load:<id>") or clear the one on the chart ("clear"). */
private fun routeDo(what: String, send: (JSONObject) -> Unit) {
    if (what == "clear") send(JSONObject().put("cmd", "route_clear"))
    else send(JSONObject().put("cmd", "route_open").put("id", what.removePrefix("load:")))
}

@Composable
private fun BoxWithConstraintsPage(content: @Composable (wide: Boolean) -> Unit) {
    androidx.compose.foundation.layout.BoxWithConstraints(Modifier.fillMaxSize().background(PageBg)) {
        content(maxWidth >= 600.dp)
    }
}

private class RowState(val key: String, val picked: Boolean, val exporting: Boolean, val ticked: Boolean)

/**
 * A row of the list: white, gray when picked; a tap picks it or puts it back. While exporting, a
 * tick box on the right instead, which a tap turns on or off. "On the chart" at its top right
 * (with a piece of its line, `swatch`), a tap on which goes to it on the chart.
 */
@Composable
private fun ListRow(
    s: RowState,
    onChart: Boolean,
    swatch: Color?,
    casing: Color?,
    onBadge: () -> Unit,
    onPick: () -> Unit,
    onTick: (String) -> Unit,
    badge: String = "On the chart",
    content: @Composable () -> Unit,
) {
    Row(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(10.dp))
            .background(if (s.picked) tc(0xFFE3EAF0) else tc(0xFFFFFFFF))
            .border(1.dp, if (s.picked) tc(0xFF8C96A0) else tc(0xFFDDE3E8), RoundedCornerShape(10.dp))
            .clickable { if (s.exporting) onTick(s.key) else onPick() }.padding(12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(6.dp)) { content() }
        if (s.exporting) {
            Spacer(Modifier.width(12.dp))
            TickBox(s.ticked, false)
        } else if (onChart) {
            Spacer(Modifier.width(8.dp))
            Row(
                Modifier.align(Alignment.Top).clip(RoundedCornerShape(13.dp)).background(tc(0xFFE6F4EA))
                    .border(1.dp, tc(0xFF8CC79F), RoundedCornerShape(13.dp)).clickable(onClick = onBadge)
                    .heightIn(min = 32.dp).padding(horizontal = 10.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                if (swatch != null) {
                    Box(Modifier.size(width = 16.dp, height = 6.dp).clip(RoundedCornerShape(3.dp)).background(swatch)
                        .border(1.dp, casing ?: Color.Transparent, RoundedCornerShape(3.dp)))
                }
                Text(badge, fontSize = 13.sp, color = tc(0xFF14532D))
            }
        }
    }
}

/**
 * A picked row's buttons: Load or Clear, Rename (the name in a box, Save name or Cancel), Delete
 * (asked first: Confirm or Keep it).
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun RowActions(
    load: String?,
    onLoad: () -> Unit,
    name: String,
    what: String,
    renaming: Boolean,
    deleteAsked: Boolean,
    setRenaming: (Boolean) -> Unit,
    setDeleteAsked: (Boolean) -> Unit,
    onRename: (String) -> Unit,
    onDelete: () -> Unit,
    more: @Composable () -> Unit = {},
) {
    var text by remember(renaming) { mutableStateOf(name) }
    fun rename() {
        val n = text.trim()
        if (n.isNotEmpty() && n != name) onRename(n) else setRenaming(false)
    }
    if (renaming) {
        OutlinedTextField(
            text, { text = it }, singleLine = true,
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
            keyboardActions = KeyboardActions(onDone = { rename() }),
            modifier = Modifier.fillMaxWidth(),
        )
    }
    if (deleteAsked) Text("Delete this $what? This can't be undone.", fontSize = 15.sp, fontWeight = FontWeight.Bold, color = Danger)
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        if (load != null && !renaming && !deleteAsked) BarButton(load, null, Ink, onLoad, bold = false)
        if (!renaming && !deleteAsked) more()
        if (!deleteAsked) BarButton(if (renaming) "Save name" else "Rename", null, Ink, { if (renaming) rename() else setRenaming(true) }, bold = false)
        if (renaming || deleteAsked) BarButton(if (deleteAsked) "Keep it" else "Cancel", null, Ink, { setRenaming(false); setDeleteAsked(false) }, bold = false)
        if (!renaming) BarButton(if (deleteAsked) "Confirm" else "Delete", null, Danger, { if (deleteAsked) onDelete() else setDeleteAsked(true) }, bold = false)
    }
}

/** A tick box: ticked, or (`partly`) a dash. */
@Composable
private fun TickBox(ticked: Boolean, partly: Boolean) {
    Box(
        Modifier.size(26.dp).clip(RoundedCornerShape(6.dp)).background(if (ticked || partly) Accent else tc(0xFFFFFFFF))
            .border(2.dp, if (ticked || partly) Accent else tc(0xFF8C96A0), RoundedCornerShape(6.dp)),
        contentAlignment = Alignment.Center,
    ) {
        if (ticked) {
            val white = tk(0xFFFFFFFF)
            Canvas(Modifier.size(26.dp)) {
                val u = size.width / 26f
                drawLine(white, Offset(6.5f * u, 13.5f * u), Offset(11f * u, 18f * u), 3f * u, StrokeCap.Round)
                drawLine(white, Offset(11f * u, 18f * u), Offset(19.5f * u, 8.5f * u), 3f * u, StrokeCap.Round)
            }
        } else if (partly) Box(Modifier.size(width = 12.dp, height = 3.dp).background(tk(0xFFFFFFFF)))
    }
}

/** A tick box for all of a list: ticked when they all are, a dash when some are. */
@Composable
private fun TickAllRow(text: String, keys: List<String>, ticked: List<String>, onChange: (List<String>) -> Unit) {
    val count = keys.count { it in ticked }
    val all = keys.isNotEmpty() && count == keys.size
    Row(
        Modifier.fillMaxWidth().heightIn(min = 48.dp).clickable(enabled = keys.isNotEmpty()) { onChange(if (all) emptyList() else keys) }
            .padding(horizontal = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(text, Modifier.weight(1f), fontSize = 16.sp, color = Ink)
        TickBox(all, count > 0)
    }
}

/** The spyglass: opens the search box (closing it clears it). */
@Composable
private fun SearchButton(on: Boolean, onClick: () -> Unit) {
    val ink = Ink
    Box(
        Modifier.size(48.dp).clip(RoundedCornerShape(8.dp)).background(if (on) tc(0xFFDDE3E8) else Color.Transparent).clickable(onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        Canvas(Modifier.size(24.dp)) {
            val u = size.width / 24f
            drawCircle(ink, 7f * u, Offset(10f * u, 10f * u), style = Stroke(2.5f * u))
            drawLine(ink, Offset(15.2f * u, 15.2f * u), Offset(21.5f * u, 21.5f * u), 2.5f * u, StrokeCap.Round)
        }
    }
}

/** A sort button: its name, and on the one sorting an arrow (up: oldest, smallest or A first). */
@Composable
private fun SortButton(text: String, on: Boolean, up: Boolean, onClick: () -> Unit) {
    val ink = Ink
    Row(
        Modifier.heightIn(min = 48.dp).clip(RoundedCornerShape(8.dp)).clickable(onClick = onClick).padding(horizontal = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Text(text, fontSize = 16.sp, fontWeight = if (on) FontWeight.Bold else null, color = ink)
        Canvas(Modifier.size(width = 14.dp, height = 18.dp)) {
            if (!on) return@Canvas
            val u = size.width / 14f
            val tip = if (up) 2f else 16f
            val tail = if (up) 16f else 2f
            val wing = if (up) 7f else 11f
            drawLine(ink, Offset(7f * u, tail * u), Offset(7f * u, tip * u), 2.2f * u, StrokeCap.Round)
            drawLine(ink, Offset(2f * u, wing * u), Offset(7f * u, tip * u), 2.2f * u, StrokeCap.Round)
            drawLine(ink, Offset(12f * u, wing * u), Offset(7f * u, tip * u), 2.2f * u, StrokeCap.Round)
        }
    }
}

/**
 * Import: what the file holds of the section's kind, each ticked to add (all that can be, at
 * first): routes and tracks of two points or more, markers not here already.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun ImportDialog(file: JSONObject, section: String, units: Units, send: (JSONObject) -> Unit) {
    val kind = if (section == "charts") "routes" else section
    val items = file.optJSONArray(kind).objects()
    fun addable(i: Int) = if (kind == "markers") !items[i].optBoolean("here") else items[i].optInt("points") >= 2
    val keys = items.indices.filter(::addable)
    var chosen by remember(file.toString(), kind) { mutableStateOf(keys) }
    val close = { send(JSONObject().put("cmd", "import_close")) }
    val error = file.text("error")
    val density = LocalDensity.current.density
    Dialog(onDismissRequest = close) {
        Column(
            Modifier.fillMaxWidth().background(tc(0xFFFFFFFF), RoundedCornerShape(16.dp)).verticalScroll(rememberScrollState()).padding(20.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            Text("Import $kind", fontSize = 22.sp, fontWeight = FontWeight.Bold, color = Ink)
            Text(file.optString("file_name"), fontSize = 15.sp, color = Soft)
            if (error != null || items.isEmpty()) {
                Text(error ?: "There are no $kind in this file.", fontSize = 16.sp, color = if (error != null) Danger else Ink)
            }
            if (items.size > 1) TickAllRow("All $kind", keys.map { "$it" }, chosen.map { "$it" }) { l -> chosen = l.map { it.toInt() } }
            for ((i, x) in items.withIndex()) {
                val can = addable(i)
                Row(
                    Modifier.fillMaxWidth().heightIn(min = 48.dp).clickable(enabled = can) { chosen = if (i in chosen) chosen - i else chosen + i }
                        .padding(horizontal = 12.dp, vertical = 6.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    Box(Modifier.then(if (can) Modifier else Modifier.background(Color.Transparent))) { TickBox(can && i in chosen, false) }
                    if (kind == "markers") {
                        val icon = remember(x.optString("icon")) { markerBitmap(x.optString("icon"), density, 32f).asImageBitmap() }
                        Image(icon, contentDescription = null, Modifier.size(32.dp))
                    }
                    Column(Modifier.weight(1f)) {
                        Text(if (kind == "markers") markerName(x) else x.optString("name"), fontSize = 16.sp, color = if (can) Ink else Soft)
                        Text(
                            when {
                                kind == "markers" && !can -> "Here already"
                                kind == "markers" -> listOfNotNull(markerLabel(x.optString("icon")).takeIf { it != markerName(x) }, positionText(x.optDouble("lat"), x.optDouble("lon"))).joinToString(" · ")
                                !can -> "Too short to add"
                                else -> units.distance(x.optDouble("length_m", 0.0)) + if (kind == "routes") " · " + counted(x.optInt("points"), "route point") else ""
                            },
                            fontSize = 14.sp, color = Soft,
                        )
                    }
                }
            }
            Spacer(Modifier.height(8.dp))
            FlowRow(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                if (error == null && items.isNotEmpty()) {
                    val picked = chosen.filter { it in keys }
                    BarButton(
                        if (picked.isNotEmpty()) "Add " + counted(picked.size, kind.dropLast(1)) else "Add",
                        if (picked.isNotEmpty()) Dark else tc(0xFF9AA5AE), tc(0xFFFFFFFF),
                        {
                            if (picked.isNotEmpty()) {
                                fun of(k: String) = JSONArray(if (k == kind) picked else emptyList())
                                send(JSONObject().put("cmd", "import_add").put("routes", of("routes")).put("tracks", of("tracks"))
                                    .put("markers", of("markers")).put("utc_offset_min", utcOffsetMin()))
                            }
                        },
                    )
                }
                BarButton(if (error != null || items.isEmpty()) "Close" else "Cancel", null, Ink, close, bold = false)
            }
        }
    }
}

/**
 * Save the route on the chart before loading another or clearing it: Save (a route never saved
 * gets a name here), Don't save, or Cancel.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun RouteSaveDialog(
    what: String,
    linked: JSONObject?,
    suggested: String,
    onSave: (String) -> Unit,
    onDont: () -> Unit,
    onCancel: () -> Unit,
) {
    var name by remember { mutableStateOf(suggested) }
    val canSave = linked != null || name.isNotBlank()
    Dialog(onDismissRequest = onCancel) {
        Column(
            Modifier.fillMaxWidth().background(tc(0xFFFFFFFF), RoundedCornerShape(16.dp)).padding(20.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Text("Save the route on the chart?", fontSize = 22.sp, fontWeight = FontWeight.Bold, color = Ink)
            Text(
                if (linked != null) "“${linked.optString("name")}” has changes that aren't saved." +
                    (if (what == "clear") " Clearing it loses them." else " Loading another route replaces it.")
                else "It isn't saved yet. Save it under this name:",
                fontSize = 16.sp, color = Ink,
            )
            if (linked == null) {
                OutlinedTextField(
                    name, { name = it }, singleLine = true,
                    keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
                    keyboardActions = KeyboardActions(onDone = { if (canSave) onSave(name.trim()) }),
                    modifier = Modifier.fillMaxWidth(),
                )
            }
            FlowRow(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                BarButton("Save", if (canSave) Dark else tc(0xFF9AA5AE), tc(0xFFFFFFFF), { if (canSave) onSave(name.trim()) })
                BarButton("Don't save", null, Danger, onDont, bold = false)
                BarButton("Cancel", null, Ink, onCancel, bold = false)
            }
        }
    }
}

// ---- Files ----

/** The name Android gives a picked document ("Trip.gpx"). */
private fun displayName(context: Context, uri: Uri): String? =
    context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
        if (c.moveToFirst()) c.getString(0) else null
    }

/** A picked file copied into the cache under its own name, for the core to read; its path. */
private fun copyIn(context: Context, uri: Uri): String {
    val dir = File(context.cacheDir, "import").apply { mkdirs() }
    dir.listFiles()?.forEach { it.delete() }
    val name = displayName(context, uri)?.replace('/', '_')?.takeIf { it.isNotBlank() } ?: "import.gpx"
    val file = File(dir, name)
    context.contentResolver.openInputStream(uri)?.use { input -> file.outputStream().use { input.copyTo(it) } }
    return file.absolutePath
}

/**
 * Bytes used by charts, saved things and weather, and free on the device (the desktop's diskUse):
 * of the compiled chart sets, only the one shown (an older one waits to be deleted).
 */
private fun diskUse(context: Context, chartset: String): LongArray {
    fun bytes(dir: File?, skip: (File) -> Boolean = { false }): Long =
        if (dir == null || !dir.exists()) 0 else dir.walkTopDown().filter { it.isFile && !skip(it) }.sumOf { it.length() }
    val files = context.getExternalFilesDir(null)
    val charts = bytes(files?.let { File(it, "charts") }) { f ->
        f.name.startsWith("chartset-") && chartset.isNotEmpty() && !f.name.startsWith("$chartset.") && !f.name.startsWith("$chartset-")
    }
    val free = runCatching { StatFs((files ?: context.filesDir).path).availableBytes }.getOrDefault(-1L)
    return longArrayOf(charts, bytes(File(context.filesDir, "saved")), bytes(File(context.filesDir, "weather")), free)
}

// ---- Recording a track (FR-NAV-005): a chip while it goes, with Stop, which asks first
// (Confirm), as Clear route does; then the track saved, to name. ----

@Composable
internal fun RecordingRow(rec: JSONObject, units: Units, stopAsked: Boolean, onStop: () -> Unit) {
    // The time recording, a little behind (a minute at most): counted from its start.
    var now by remember { mutableStateOf(System.currentTimeMillis() / 1000.0) }
    LaunchedEffect(Unit) { while (true) { now = System.currentTimeMillis() / 1000.0; delay(10_000) } }
    DrawerRow(
        if (stopAsked) "Stop and save?" else "Recording track",
        sub = units.distance(rec.optDouble("length_m", 0.0)) + " · " +
            units.duration(kotlin.math.max(0.0, now - rec.optDouble("start_unix", now))),
        icon = { Box(Modifier.size(14.dp).clip(RoundedCornerShape(7.dp)).background(tk(0xFFDC2626))) },
    ) { DrawerButton(if (stopAsked) "Confirm" else "Stop", ButtonLook.Stop, onStop) }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun TrackSavedDialog(t: JSONObject, units: Units, onRename: (String) -> Unit, onKeep: () -> Unit) {
    var name by remember(t.optString("id")) { mutableStateOf(t.optString("name")) }
    val changed = name.isNotBlank() && name.trim() != t.optString("name")
    Dialog(onDismissRequest = onKeep) {
        Column(
            Modifier.fillMaxWidth().background(tc(0xFFFFFFFF), RoundedCornerShape(16.dp)).padding(20.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Text("Track saved", fontSize = 22.sp, fontWeight = FontWeight.Bold, color = Ink)
            val start = t.num("start_unix")
            val end = t.num("end_unix")
            Text(
                units.distance(t.optDouble("length_m", 0.0)) +
                    (if (start != null && end != null) " · " + units.duration(end - start) else "") + ". It's in Storage, under this name:",
                fontSize = 15.sp, color = Soft,
            )
            OutlinedTextField(
                name, { name = it }, singleLine = true,
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
                keyboardActions = KeyboardActions(onDone = { if (changed) onRename(name.trim()) else onKeep() }),
                modifier = Modifier.fillMaxWidth(),
            )
            FlowRow(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                BarButton("Rename", if (changed) Dark else tc(0xFF9AA5AE), tc(0xFFFFFFFF), { if (changed) onRename(name.trim()) })
                BarButton("Keep this name", null, Ink, onKeep, bold = false)
            }
        }
    }
}

/** The core's notice ("Exported 3 routes to Trip.gpx"), a moment. */
@Composable
internal fun NoticeChip(text: String, modifier: Modifier = Modifier) {
    Text(
        text,
        modifier.clip(RoundedCornerShape(22.dp)).background(tk(0xFF1E2A33)).padding(horizontal = 18.dp, vertical = 12.dp),
        fontSize = 16.sp, color = tk(0xFFFFFFFF),
    )
}

/**
 * The dots a row is dragged by (as Settings → Connections' grip): a finger on them moves it at once.
 */
@Composable
private fun Grip(modifier: Modifier) {
    val ink = Soft
    Box(modifier.size(width = 36.dp, height = 56.dp), contentAlignment = Alignment.Center) {
        Canvas(Modifier.size(width = 14.dp, height = 22.dp)) {
            val r = 2.2.dp.toPx()
            for (cx in listOf(r, size.width - r)) for (cy in listOf(r, size.height / 2, size.height - r)) drawCircle(ink, r, Offset(cx, cy))
        }
    }
}

/**
 * Import from a dashboards file: its dashboards, each with the grid it was made on, ticked to
 * add (all of them, at first). The page adds them to the list (it alone keeps it).
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun DashImportDialog(file: JSONObject, onAdd: (List<JSONObject>) -> Unit, onClose: () -> Unit) {
    val items = file.optJSONArray("dashboards").objects()
    var chosen by remember(file.toString()) { mutableStateOf(items.indices.toList()) }
    val error = file.text("error")
    Dialog(onDismissRequest = onClose) {
        Column(
            Modifier.fillMaxWidth().background(tc(0xFFFFFFFF), RoundedCornerShape(16.dp)).verticalScroll(rememberScrollState()).padding(20.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            Text("Import dashboards", fontSize = 22.sp, fontWeight = FontWeight.Bold, color = Ink)
            Text(file.optString("file_name"), fontSize = 15.sp, color = Soft)
            if (error != null || items.isEmpty()) {
                Text(error ?: "There are no dashboards in this file.", fontSize = 16.sp, color = if (error != null) Danger else Ink)
            }
            if (items.size > 1) TickAllRow("All dashboards", items.indices.map { "$it" }, chosen.map { "$it" }) { l -> chosen = l.map { it.toInt() } }
            for ((i, d) in items.withIndex()) {
                val made = DashLayout.madeOn(d)
                Row(
                    Modifier.fillMaxWidth().heightIn(min = 48.dp).clickable { chosen = if (i in chosen) chosen - i else chosen + i }
                        .padding(horizontal = 12.dp, vertical = 6.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    TickBox(i in chosen, false)
                    Column(Modifier.weight(1f)) {
                        Text(d.optString("name"), fontSize = 16.sp, color = Ink)
                        if (made != null) Text(
                            "Built on a ${made.cols} × ${made.rows} grid (about a ${made.inches}″ screen) · " + counted(made.tiles, "tile"),
                            fontSize = 14.sp, color = Soft,
                        )
                    }
                }
            }
            val left = file.optInt("dashboards_left_out", 0)
            if (left > 0) Text(counted(left, "dashboard") + " in this file couldn't be read and won't be added.", fontSize = 14.sp, color = Soft)
            Spacer(Modifier.height(8.dp))
            FlowRow(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                if (error == null && items.isNotEmpty()) {
                    BarButton(
                        if (chosen.isNotEmpty()) "Add " + counted(chosen.size, "dashboard") else "Add",
                        if (chosen.isNotEmpty()) Dark else tc(0xFF9AA5AE), tc(0xFFFFFFFF),
                        { if (chosen.isNotEmpty()) onAdd(chosen.sorted().map { items[it] }) },
                    )
                }
                BarButton(if (error != null || items.isEmpty()) "Close" else "Cancel", null, Ink, onClose, bold = false)
            }
        }
    }
}
