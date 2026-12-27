package com.openwaterplotter.chartplotter

import android.graphics.PointF
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import org.json.JSONObject
import org.maplibre.android.geometry.LatLng
import org.maplibre.android.maps.MapLibreMap
import org.maplibre.android.maps.Style
import org.maplibre.android.style.expressions.Expression
import org.maplibre.android.style.layers.FillLayer
import org.maplibre.android.style.layers.LineLayer
import org.maplibre.android.style.layers.PropertyFactory
import org.maplibre.android.style.sources.GeoJsonSource
import java.util.Locale
import kotlin.math.cos
import kotlin.math.max
import kotlin.math.min

// The chart manager (FR-ACQ-013), as the desktop's ChartManager.qml: which charts cover an area,
// which are on this device, and a button to get the rest. The area follows the map:
// zoomed out so that 100 × 100 nm or more is in view, it's a 100 × 100 nm box in the
// middle of the visible map, and the user pans to put another place under it; zoomed in further,
// it's everything visible. On the map, charts on this device are outlined in one color and those
// not downloaded yet shaded gray. Everything is done from the map: the bar at the bottom says
// what's here and has Get (or Update, or Stop); the list behind "List" has the details, Check now,
// Update all and Remove. All the work is the core's (chart_manager.rs).

private val Accent get() = tc(0xFF1D4ED8)
/** The same as text or an outline on a card. */
private val AccentInk get() = tt(0xFF1D4ED8)
private val MissingInk get() = tc(0xFF6B7280)
private val Danger get() = tc(0xFFB42318)
private val TextInk get() = tc(0xFF1B1F24)
private val DimInk get() = tc(0xFF5B6670)
private val Line get() = tc(0xFFD5DBE0)

/** The box's size when zoomed out. */
private const val BoxNm = 100.0

@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun ChartManager(
    map: MapLibreMap,
    style: Style?,
    charts: JSONObject,
    coverage: () -> String,
    cameraTick: Int,
    idleTick: Int,
    send: (JSONObject) -> Unit,
) {
    val density = LocalDensity.current
    var listOpen by remember { mutableStateOf(false) }
    var confirmRemove by remember { mutableStateOf(false) }
    var barHeight by remember { mutableStateOf(0f) }
    val job = charts.optJSONObject("job")
    val busy = job != null

    // The outlines, while this is open.
    DisposableEffect(style) {
        val s = style?.takeIf { it.isFullyLoaded }
        if (s != null && s.getSource("chart-coverage") == null) {
            s.addSource(GeoJsonSource("chart-coverage"))
            // Only charts not downloaded are shaded: installed ones overlap a lot and stacked
            // shading would tint everything.
            s.addLayer(FillLayer("chart-coverage-fill", "chart-coverage").withProperties(
                PropertyFactory.fillColor(Theme.hex("#6b7280")),
                PropertyFactory.fillOpacity(Expression.raw("""["case", ["get", "installed"], 0, 0.15]""")),
            ))
            s.addLayer(LineLayer("chart-coverage-line", "chart-coverage").withProperties(
                PropertyFactory.lineColor(Expression.raw(Theme.hexes("""["case", ["get", "installed"], "#1d4ed8", "#6b7280"]"""))),
                PropertyFactory.lineWidth(Expression.raw("""["case", ["get", "installed"], 2, 1.2]""")),
            ))
        }
        onDispose {
            if (s != null && s.isFullyLoaded) {
                s.removeLayer("chart-coverage-line")
                s.removeLayer("chart-coverage-fill")
                s.removeSource("chart-coverage")
            }
        }
    }
    LaunchedEffect(style, charts.optLong("coverage_version")) {
        val json = withContext(Dispatchers.Default) { coverage() }
        // Looked at after reading: it may have been replaced meanwhile.
        val s = style?.takeIf { it.isFullyLoaded } ?: return@LaunchedEffect
        s.getSourceAs<GeoJsonSource>("chart-coverage")?.setGeoJson(json)
    }

    BoxWithConstraints(Modifier.fillMaxSize()) {
        val w = with(density) { maxWidth.toPx() }
        val h = with(density) { maxHeight.toPx() }
        // Landscape: the list is a panel on the right; portrait: a sheet over the lower part.
        val side = maxWidth > maxHeight
        val panelW = if (side) min(420.dp.value, max(300.dp.value, maxWidth.value * 0.38f)).dp else maxWidth
        val panelH = if (side) maxHeight else maxHeight * 0.5f
        // The part of the map the user sees: not under the list, nor under the bar.
        val visW = w - if (listOpen && side) with(density) { panelW.toPx() } else 0f
        val visH = h - barHeight - with(density) { 24.dp.toPx() } - if (listOpen && !side) with(density) { panelH.toPx() } else 0f

        // The area: the box when zoomed out enough for it, else what's visible. Read the camera
        // tick, so it follows the map as it moves.
        val area: DoubleArray? = run {
            if (cameraTick < 0 || visW <= 0 || visH <= 0) return@run null
            val nw = map.projection.fromScreenLocation(PointF(0f, 0f))
            val se = map.projection.fromScreenLocation(PointF(visW, visH))
            var a = doubleArrayOf(nw.longitude, se.latitude, se.longitude, nw.latitude)
            val midLat = (a[1] + a[3]) / 2
            val ewNm = (a[2] - a[0]) * 60 * cos(Math.toRadians(midLat))
            val nsNm = (a[3] - a[1]) * 60
            if (ewNm >= BoxNm && nsNm >= BoxNm) {
                val c = map.projection.fromScreenLocation(PointF(visW / 2, visH / 2))
                val halfLat = BoxNm / 2 / 60
                val halfLon = BoxNm / 2 / 60 / max(0.01, cos(Math.toRadians(c.latitude)))
                a = doubleArrayOf(c.longitude - halfLon, c.latitude - halfLat, c.longitude + halfLon, c.latitude + halfLat)
            }
            // Kept on the globe: the core takes nothing else.
            doubleArrayOf(max(-180.0, a[0]), max(-85.0, a[1]), min(180.0, a[2]), min(85.0, a[3]))
        }
        val boxed = area != null && run {
            val ew = (area[2] - area[0]) * 60 * cos(Math.toRadians((area[1] + area[3]) / 2))
            ew >= BoxNm - 0.5 && (area[3] - area[1]) * 60 >= BoxNm - 0.5
        }
        // The core works out the area's charts once the map has stopped for half a second.
        var sent by remember { mutableStateOf("") }
        fun sendArea() {
            val a = area ?: return
            val key = a.joinToString(",") { "%.5f".format(Locale.US, it) }
            if (key == sent) return
            sent = key
            confirmRemove = false
            send(JSONObject().put("cmd", "charts_set_area").put("west", a[0]).put("south", a[1]).put("east", a[2]).put("north", a[3]))
        }
        LaunchedEffect(idleTick, listOpen, barHeight) {
            delay(500)
            sendArea()
        }

        // The box, while zoomed out.
        if (boxed && area != null) {
            val nw = map.projection.toScreenLocation(LatLng(area[3], area[0]))
            val se = map.projection.toScreenLocation(LatLng(area[1], area[2]))
            Canvas(Modifier.fillMaxSize()) {
                drawRect(tm(0xFF1D4ED8), Offset(nw.x, nw.y), Size(se.x - nw.x, se.y - nw.y), style = Stroke(3.dp.toPx()))
            }
        }

        // ---- The bar: what's here, List, and Get / Update / Stop ----
        val roomW = if (listOpen && side) maxWidth - panelW else maxWidth
        Box(
            Modifier.width(roomW).fillMaxHeight().padding(bottom = if (listOpen && !side) panelH else 0.dp),
            contentAlignment = Alignment.BottomCenter,
        ) {
            Column(
                Modifier.padding(12.dp).width(min(680f, roomW.value - 24).dp)
                    .background(tc(0xFFFFFFFF), RoundedCornerShape(12.dp)).border(1.dp, Line, RoundedCornerShape(12.dp))
                    // The bar takes the touches over it, so they don't move the map underneath: being
                    // hit is enough. Not consumed: a finger's tap always moves a little, and a button
                    // whose touch was consumed by its parent drops the tap (List, Get and Done didn't
                    // answer a finger, only adb's taps, which don't move).
                    .pointerInput(Unit) { awaitPointerEventScope { while (true) awaitPointerEvent() } }
                    .onGloballyPositioned { barHeight = it.size.height.toFloat() }
                    .padding(12.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Text(hereText(charts, busy), fontSize = 16.sp, fontWeight = FontWeight.Bold, color = TextInk, maxLines = 2, overflow = TextOverflow.Ellipsis)
                if (busy && job != null) {
                    val total = job.optDouble("bytes_total", 0.0)
                    val done = if (total > 0) (job.optDouble("bytes_done", 0.0) / total).coerceIn(0.0, 1.0).toFloat() else 0.05f
                    Box(Modifier.fillMaxWidth().height(6.dp).background(tc(0xFFE4E8EB), RoundedCornerShape(3.dp))) {
                        Box(Modifier.fillMaxWidth(done).height(6.dp).background(Accent, RoundedCornerShape(3.dp)))
                    }
                } else {
                    val err = charts.optString("last_error").takeIf { !charts.isNull("last_error") && it.isNotEmpty() }
                    Text(
                        err ?: ((if (boxed) "In the 100 × 100 nm box" else "On the screen") +
                            if (boxed) ". Move the map to move the box; zoom in for less." else ". Zoom out for more."),
                        fontSize = 13.sp, color = if (err != null) tc(0xFFD92D20) else DimInk,
                    )
                }
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    BarButton(if (listOpen) "Hide list" else "List", null, AccentInk, { listOpen = !listOpen })
                    val getCount = charts.optInt("get_count")
                    val updates = charts.optInt("updates")
                    if (busy || getCount > 0) {
                        BarButton(
                            if (busy) "Stop" else if (updates > 0 && updates == getCount) "Update" else "Get", Accent, tk(0xFFFFFFFF),
                            {
                                if (busy) send(JSONObject().put("cmd", "charts_cancel"))
                                else { sendArea(); send(JSONObject().put("cmd", "charts_get")) }
                            },
                        )
                    }
                }
            }
        }

        // ---- The list ----
        if (listOpen) {
            Box(Modifier.fillMaxSize(), contentAlignment = if (side) Alignment.TopEnd else Alignment.BottomCenter) {
                Column(
                    Modifier.width(panelW).height(panelH).background(tc(0xFFFFFFFF), if (side) RoundedCornerShape(0.dp) else RoundedCornerShape(topStart = 12.dp, topEnd = 12.dp))
                        .pointerInput(Unit) { awaitPointerEventScope { while (true) awaitPointerEvent() } }
                        .verticalScroll(rememberScrollState()).padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    ChartList(charts, busy, confirmRemove, { confirmRemove = it }, send)
                }
            }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun ChartList(charts: JSONObject, busy: Boolean, confirmRemove: Boolean, setConfirm: (Boolean) -> Unit, send: (JSONObject) -> Unit) {
    Text("Charts", fontSize = 22.sp, fontWeight = FontWeight.Bold, color = TextInk)
    // How the charts are (FR-CUR-003), with Check now beside it.
    Row(verticalAlignment = Alignment.CenterVertically) {
        val ind = charts.optString("indicator")
        Box(Modifier.size(12.dp).background(when (ind) { "green" -> tk(0xFF2F9E44); "yellow" -> tk(0xFFE0A100); else -> tk(0xFFD92D20) }, CircleShape))
        Spacer(Modifier.width(8.dp))
        Text(charts.optString("indicator_text"), Modifier.weight(1f), fontSize = 14.sp, color = TextInk)
        if (!busy) BarButton("Check now", null, AccentInk, { send(JSONObject().put("cmd", "charts_refresh")) }, bold = false)
    }
    // Updates for charts anywhere, not only here (FR-CUR-004).
    if (!busy && charts.optInt("updates") > 0) BarButton("Update all charts", null, AccentInk, { send(JSONObject().put("cmd", "charts_update_all")) })
    // The map's two looks.
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Box(Modifier.size(width = 22.dp, height = 14.dp).border(2.dp, tm(0xFF1D4ED8)))
        Text("On this device", fontSize = 13.sp, color = DimInk)
        Spacer(Modifier.width(8.dp))
        Box(Modifier.size(width = 22.dp, height = 14.dp).background(MissingInk.copy(alpha = 0.15f)).border(1.dp, MissingInk))
        Text("Not downloaded", fontSize = 13.sp, color = DimInk)
    }
    // The area's charts, by purpose (overview first), grouped by title.
    val groups = charts.optJSONArray("groups").objects()
    // Until NOAA's list has been downloaded once, an empty list means not known yet.
    if (groups.isEmpty()) Text(if (charts.optBoolean("listed")) "No charts here. NOAA charts cover US waters." else NOT_CHECKED, fontSize = 15.sp, color = DimInk)
    for (g in groups) {
        Text(g.optString("purpose"), Modifier.padding(top = 6.dp), fontSize = 16.sp, fontWeight = FontWeight.Bold, color = TextInk)
        for (e in g.optJSONArray("entries").objects()) {
            val status = e.optString("status")
            Row(verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text(e.optString("title"), fontSize = 15.sp, color = TextInk)
                    Text(
                        chartsText(e.optInt("charts")) + " · " + when (status) {
                            "current" -> "On this device"
                            "missing" -> "Not downloaded"
                            "update" -> "Update available"
                            else -> "Withdrawn: don't rely on it"
                        },
                        fontSize = 13.sp,
                        color = when (status) { "current" -> AccentInk; "missing" -> DimInk; "update" -> tc(0xFFB7791F); else -> Danger },
                    )
                }
                if (e.optLong("get_size") > 0) Text(sizeText(e.optLong("get_size")), fontSize = 13.sp, color = DimInk)
            }
        }
    }
    // Freeing space: one button for the charts here, asked once more before anything goes.
    val removeCount = charts.optInt("remove_count")
    if (!busy && removeCount > 0) {
        Spacer(Modifier.height(6.dp))
        if (!confirmRemove) BarButton("Remove these charts", null, Danger, { setConfirm(true) })
        else {
            Text(
                "Remove ${chartsText(removeCount)} from this device? It frees ${sizeText(charts.optLong("remove_size"))}.",
                fontSize = 15.sp, color = TextInk,
            )
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                BarButton("Cancel", null, TextInk, { setConfirm(false) })
                BarButton("Remove", tk(0xFFB42318), tk(0xFFFFFFFF), { send(JSONObject().put("cmd", "charts_remove_area")); setConfirm(false) })
            }
        }
    }
    Text(
        "On this device: ${chartsText(charts.optInt("installed_count"))}, ${sizeText(charts.optLong("installed_size"))}.",
        fontSize = 13.sp, color = DimInk,
    )
}

private fun sizeText(bytes: Long): String {
    val mb = bytes / 1e6
    if (mb < 0.1) return "under 0.1 MB"
    return (if (mb < 10) "%.1f".format(Locale.US, mb) else Math.round(mb).toString()) + " MB"
}

private fun chartsText(n: Int) = if (n == 1) "1 chart" else "$n charts"

internal fun jobText(job: JSONObject): String {
    val phase = job.optString("phase")
    val kind = job.optString("kind")
    if (phase == "checking") return "Checking NOAA for new charts…"
    val total = job.optDouble("bytes_total", 0.0)
    val pct = if (total > 0) " " + (100 * job.optDouble("bytes_done", 0.0) / total).toInt() + "%" else ""
    if (kind == "upgrade") return "Updating your charts to show more detail…$pct"
    if (kind == "remove" && phase != "building") return "Removing charts…"
    if (phase == "building") return "Preparing the charts for the map…$pct"
    val n = "${job.optInt("done") + 1} of ${job.optInt("total")}"
    return (if (phase == "installing") "Installing " else "Downloading ") + job.optString("current") + " ($n)"
}

private const val NOT_CHECKED = "Not checked for charts yet. Check now needs the internet."

/** The bar's line: what's here, in plain words. */
private fun hereText(cs: JSONObject, busy: Boolean): String {
    cs.optJSONObject("job")?.let { if (busy) return jobText(it) }
    val get = cs.optInt("get_count")
    val updates = cs.optInt("updates")
    if (get > 0) {
        val what = if (updates > 0 && updates == get) (if (updates == 1) "1 update" else "$updates updates") else chartsText(get) + " to get"
        return "$what · ${sizeText(cs.optLong("get_size"))}"
    }
    if (cs.optJSONArray("groups")?.length() == 0) return if (cs.optBoolean("listed")) "No charts here: NOAA charts cover US waters" else NOT_CHECKED
    return "All charts here are on this device"
}
