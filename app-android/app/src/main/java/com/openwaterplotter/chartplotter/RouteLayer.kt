package com.openwaterplotter.chartplotter

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import android.graphics.PointF
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChange
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import org.json.JSONArray
import org.json.JSONObject
import org.maplibre.android.geometry.LatLng
import org.maplibre.android.maps.MapLibreMap
import org.maplibre.android.maps.Style
import org.maplibre.android.style.expressions.Expression
import org.maplibre.android.style.layers.CircleLayer
import org.maplibre.android.style.layers.LineLayer
import org.maplibre.android.style.layers.Property
import org.maplibre.android.style.layers.PropertyFactory
import org.maplibre.android.style.layers.SymbolLayer
import org.maplibre.android.style.sources.GeoJsonSource
import org.maplibre.geojson.Feature
import org.maplibre.geojson.FeatureCollection
import org.maplibre.geojson.LineString
import org.maplibre.geojson.Point
import kotlin.math.hypot
import kotlin.math.roundToInt

// The route on the chart (as on the desktop): numbered route points joined by
// a thick line, drawn by MapLibre so they move with the map; invisible finger-sized handles over
// them in Compose take the touches. Editing, while not following: drag a point to move it; the
// "+" in the middle of each leg adds a point there (tap it, or drag it to where it should go);
// the end point, selected, grows a short dashed line with a "+" at its tip to carry on (the first
// point, the same backwards). Following locks it, and the next point is larger and amber.

internal const val RouteBlue = 0xFF1D4ED8

/**
 * Below this zoom the route is only shown (FR-NAV-013): a thinner line with small dots, no
 * numbers, "+" or handles. The 64 dp handles would cover the map there, and a small slip of a
 * drag would move a route point by kilometres.
 */
internal const val RouteDetailZoom = 8f
private const val RouteBlueHex = "#1d4ed8"
private const val NextAmberHex = "#f59e0b"

/** What the core says about the route (state.route, route::RouteView). */
internal class RouteInfo(val json: JSONObject) {
    val points: List<LatLng> = json.optJSONArray("waypoints").latLngs()
    val following = json.optBoolean("following")
    val next: Int? = if (json.isNull("next")) null else json.optInt("next")
    val hazards: List<JSONObject> = json.optJSONArray("hazards").objects()
    val editable get() = points.isNotEmpty() && !following

    fun num(key: String): Double? = if (json.isNull(key)) null else json.optDouble(key).takeIf { it.isFinite() }
    val legsMetres: Double get() = json.optJSONArray("legs").objects().sumOf { it.optDouble("distance_m") }

    companion object {
        val None = RouteInfo(JSONObject())
    }
}

internal fun JSONArray?.objects(): List<JSONObject> =
    if (this == null) emptyList() else (0 until length()).mapNotNull { optJSONObject(it) }

private fun JSONArray?.latLngs(): List<LatLng> =
    if (this == null) emptyList() else (0 until length()).mapNotNull { i ->
        optJSONArray(i)?.let { LatLng(it.optDouble(0), it.optDouble(1)) }
    }

/**
 * A route handle being dragged: "move" point `index`, "insert" one before `index`, or "add" one
 * at the end; where it is now on the screen (the map's pixels).
 */
internal class RouteDrag(val kind: String, val index: Int, val at: PointF)

/** The route's sources and layers, under the tap ring and the boat; and the marks they use. */
internal fun addRouteLayers(style: Style, context: Context) {
    val density = context.resources.displayMetrics.density
    style.addImage("route-plus", plusMark(density, 22f))
    style.addImage("route-hazard", hazardMark(density, 32f))
    for (id in listOf("route-line", "route-stub", "route-plus", "route-hazards", "route-points")) {
        style.addSource(GeoJsonSource(id))
    }
    val round = arrayOf(PropertyFactory.lineCap(Property.LINE_CAP_ROUND), PropertyFactory.lineJoin(Property.LINE_JOIN_ROUND))
    // Zoomed in, from RouteDetailZoom: `near`; further out `far`.
    fun byZoom(far: Any, near: Any): Expression =
        Expression.step(Expression.zoom(), Expression.literal(far), Expression.stop(RouteDetailZoom, near))
    style.addLayer(LineLayer("route-halo", "route-line").withProperties(*round,
        PropertyFactory.lineColor(Theme.hex("#ffffff")), PropertyFactory.lineWidth(byZoom(5f, 9f))))
    style.addLayer(LineLayer("route-line", "route-line").withProperties(*round,
        PropertyFactory.lineColor(Theme.hex(RouteBlueHex)), PropertyFactory.lineWidth(byZoom(2.5f, 5f))))
    style.addLayer(LineLayer("route-stub", "route-stub").withProperties(
        PropertyFactory.lineColor(Theme.hex(RouteBlueHex)), PropertyFactory.lineWidth(3f),
        PropertyFactory.lineDasharray(arrayOf(2f, 2f))).also { it.minZoom = RouteDetailZoom })
    val free = arrayOf(
        PropertyFactory.iconAllowOverlap(true), PropertyFactory.iconIgnorePlacement(true),
        PropertyFactory.textAllowOverlap(true), PropertyFactory.textIgnorePlacement(true),
    )
    style.addLayer(SymbolLayer("route-plus", "route-plus").withProperties(*free, PropertyFactory.iconImage("route-plus"))
        .also { it.minZoom = RouteDetailZoom })
    // A hazard to verify (FR-NAV-015): a yellow triangle where the route passes it; the one
    // being looked at larger. Zoomed out, route-hazards-far instead.
    style.addLayer(SymbolLayer("route-hazards", "route-hazards").also { it.minZoom = RouteDetailZoom }.withProperties(*free,
        PropertyFactory.iconImage("route-hazard"),
        PropertyFactory.iconSize(Expression.switchCase(Expression.get("picked"), Expression.literal(1.0), Expression.literal(0.75)))))
    val isNext = Expression.get("next")
    style.addLayer(CircleLayer("route-points", "route-points").withProperties(
        PropertyFactory.circleRadius(byZoom(4.5f, Expression.switchCase(isNext, Expression.literal(17f), Expression.literal(14f)))),
        PropertyFactory.circleColor(Expression.switchCase(isNext, Expression.literal(Theme.hex(NextAmberHex)), Expression.literal(Theme.hex(RouteBlueHex)))),
        PropertyFactory.circleStrokeColor(byZoom(Theme.hex("#ffffff"),
            Expression.switchCase(Expression.get("selected"), Expression.literal(Theme.hex("#1b1f24")), Expression.literal(Theme.hex("#ffffff"))))),
        PropertyFactory.circleStrokeWidth(byZoom(1.5f, Expression.switchCase(Expression.get("selected"), Expression.literal(3.5f), Expression.literal(2.5f)))),
    ))
    style.addLayer(SymbolLayer("route-numbers", "route-points").also { it.minZoom = RouteDetailZoom }.withProperties(*free,
        PropertyFactory.textField(Expression.get("label")),
        PropertyFactory.textFont(arrayOf("Noto Sans Bold")),
        PropertyFactory.textSize(14f),
        PropertyFactory.textColor(Expression.switchCase(isNext, Expression.literal(Theme.hex("#1b1f24")), Expression.literal(Theme.hex("#ffffff")))),
    ))
    // Zoomed out, the hazards at the route points' size and over them, so one at a point shows;
    // the one being looked at still larger, as the list is used with the whole route in view.
    style.addLayer(SymbolLayer("route-hazards-far", "route-hazards").also { it.maxZoom = RouteDetailZoom }.withProperties(*free,
        PropertyFactory.iconImage("route-hazard"),
        PropertyFactory.iconSize(Expression.switchCase(Expression.get("picked"), Expression.literal(0.6), Expression.literal(0.33)))))
}

/**
 * Where the "+" handles are: one in the middle of each leg (inserting before the leg's end), and
 * the end one at the stub's tip while an end point is selected.
 */
internal class Plus(val kind: String, val index: Int, val at: PointF)

internal fun routePluses(route: RouteInfo, pts: List<PointF>, selected: Int, stubPx: Float): Pair<List<Plus>, Pair<PointF, PointF>?> {
    if (!route.editable) return emptyList<Plus>() to null
    val list = (0 until pts.size - 1).map { i ->
        Plus("insert", i + 1, PointF((pts[i].x + pts[i + 1].x) / 2, (pts[i].y + pts[i + 1].y) / 2))
    }.toMutableList()
    val n = pts.size
    val atEnd = selected == n - 1
    val atStart = n > 1 && selected == 0
    if (!atEnd && !atStart) return list to null
    val from = pts[if (atStart) 0 else n - 1]
    val prev = if (n > 1) pts[if (atStart) 1 else n - 2] else PointF(from.x, from.y + 1)
    val dx = from.x - prev.x
    val dy = from.y - prev.y
    val len = hypot(dx, dy).coerceAtLeast(1e-6f)
    val tip = PointF(from.x + dx / len * stubPx, from.y + dy / len * stubPx)
    list += Plus(if (atStart) "insert" else "add", if (atStart) 0 else n, tip)
    return list to (from to tip)
}

/**
 * Puts the route on the map: the line and points, the "+" marks, the stub, the hazards. While
 * something is dragged, the line shows where it would go and the "+" marks hide.
 */
internal fun showRoute(style: Style, map: MapLibreMap, route: RouteInfo, selected: Int, hazard: Int, drag: RouteDrag?, stubPx: Float) {
    val proj = map.projection
    val shown = route.points.toMutableList()
    if (drag != null) {
        val at = proj.fromScreenLocation(drag.at)
        when (drag.kind) {
            "move" -> if (drag.index in shown.indices) shown[drag.index] = at
            "insert" -> shown.add(drag.index.coerceIn(0, shown.size), at)
            else -> shown.add(at)
        }
    }
    fun pt(p: LatLng) = Point.fromLngLat(p.longitude, p.latitude)
    fun set(id: String, features: List<Feature>) =
        style.getSourceAs<GeoJsonSource>(id)?.setGeoJson(FeatureCollection.fromFeatures(features))
    set("route-line", if (shown.size > 1) listOf(Feature.fromGeometry(LineString.fromLngLats(shown.map(::pt)))) else emptyList())
    set("route-points", route.points.mapIndexed { i, p ->
        val at = if (drag?.kind == "move" && drag.index == i) shown[i] else p
        Feature.fromGeometry(pt(at)).apply {
            addStringProperty("label", (i + 1).toString())
            addBooleanProperty("next", route.following && route.next == i)
            addBooleanProperty("selected", selected == i)
        }
    })
    val (pluses, stub) = if (drag == null) routePluses(route, route.points.map(proj::toScreenLocation), selected, stubPx)
        else emptyList<Plus>() to null
    set("route-plus", pluses.map { Feature.fromGeometry(pt(proj.fromScreenLocation(it.at))) })
    set("route-stub", stub?.let { (a, b) ->
        listOf(Feature.fromGeometry(LineString.fromLngLats(listOf(pt(proj.fromScreenLocation(a)), pt(proj.fromScreenLocation(b))))))
    } ?: emptyList())
    set("route-hazards", route.hazards.map { h ->
        val at = h.optJSONArray("at")
        Feature.fromGeometry(Point.fromLngLat(at?.optDouble(1) ?: h.optDouble("lon"), at?.optDouble(0) ?: h.optDouble("lat")))
            .apply { addBooleanProperty("picked", h.optInt("id") == hazard) }
    })
}

/**
 * The handles over the route: finger-sized (64 dp, as the desktop's, since a touch lands a
 * little off where it's aimed), invisible, at the points, the "+" marks and the hazards. A tap
 * on a point or a hazard opens its card; a drag (editing) moves a point or places a new one
 * where it's let go. `tick` changes as the map moves, so they follow it.
 */
@Composable
internal fun RouteHandles(
    map: MapLibreMap,
    route: RouteInfo,
    selected: Int,
    tick: () -> Int,
    stubPx: Float,
    onPoint: (Int) -> Unit,
    onHazard: (JSONObject) -> Unit,
    onDrag: (RouteDrag?) -> Unit,
    onCommit: (RouteDrag) -> Unit,
) {
    tick() // read here, so only the handles recompose as the map moves
    if (map.cameraPosition.zoom < RouteDetailZoom) return
    val proj = map.projection
    val pts = route.points.map(proj::toScreenLocation)
    val (pluses, _) = routePluses(route, pts, selected, stubPx)
    val half = with(LocalDensity.current) { 32.dp.toPx() }
    Box(Modifier.fillMaxSize()) {
        @Composable
        fun Handle(at: PointF, key: Any, onTap: () -> Unit, drag: ((PointF) -> RouteDrag)?) {
            // The gesture outlives a recomposition (the map moved, the route changed): it reads
            // the handle's latest place and actions.
            val now = rememberUpdatedState(Triple(at, onTap, drag))
            Box(
                Modifier.offset { IntOffset((at.x - half).roundToInt(), (at.y - half).roundToInt()) }
                    .size(64.dp)
                    .pointerInput(key, drag != null) { handleGesture({ now.value }, onDrag, onCommit, map) }
            )
        }
        for (p in pluses) Handle(p.at, "plus-${p.kind}-${p.index}", { onCommit(RouteDrag(p.kind, p.index, p.at)) }) { RouteDrag(p.kind, p.index, it) }
        for (h in route.hazards) {
            val a = h.optJSONArray("at") ?: continue
            Handle(proj.toScreenLocation(LatLng(a.optDouble(0), a.optDouble(1))), "hazard-${h.optInt("id")}", { onHazard(h) }, null)
        }
        pts.forEachIndexed { i, p ->
            Handle(p, "point-$i", { onPoint(i) }, if (route.editable) ({ RouteDrag("move", i, it) }) else null)
        }
    }
}

/**
 * One finger on a handle: a tap, or (with `drag`) a drag past the touch slop, placed where the
 * finger lets go. A second finger, or the map moving under it, calls it off.
 */
private suspend fun androidx.compose.ui.input.pointer.PointerInputScope.handleGesture(
    handle: () -> Triple<PointF, () -> Unit, ((PointF) -> RouteDrag)?>,
    onDrag: (RouteDrag?) -> Unit,
    onCommit: (RouteDrag) -> Unit,
    map: MapLibreMap,
) {
    awaitEachGesture {
        val down = awaitFirstDown()
        down.consume()
        val (at, onTap, drag) = handle()
        val camera = map.cameraPosition
        var total = Offset.Zero
        var dragging = false
        // The handles go when the map zooms out past RouteDetailZoom (a camera move mid-drag):
        // the gesture is cancelled then, and its half-done drag mustn't stay drawn.
        try {
            while (true) {
                val event = awaitPointerEvent()
                val change = event.changes.firstOrNull { it.id == down.id }
                if (change == null || event.changes.count { it.pressed } > 1) return@awaitEachGesture
                if (!change.pressed) {
                    if (dragging) {
                        dragging = false
                        onDrag(null)
                        if (map.cameraPosition == camera) onCommit(drag!!(PointF(at.x + total.x, at.y + total.y)))
                    } else {
                        onTap()
                    }
                    return@awaitEachGesture
                }
                total += change.positionChange()
                change.consume()
                if (!dragging && drag != null && total.getDistance() > viewConfiguration.touchSlop) dragging = true
                if (dragging) onDrag(drag!!(PointF(at.x + total.x, at.y + total.y)))
            }
        } finally {
            if (dragging) onDrag(null)
        }
    }
}

/** The "+" mark (the desktop's AddMark): a white disc ringed in the route's blue, with a plus. */
private fun plusMark(density: Float, sizeDp: Float): Bitmap {
    val px = (sizeDp * density).roundToInt()
    val b = Bitmap.createBitmap(px, px, Bitmap.Config.ARGB_8888)
    b.density = (density * 160).roundToInt()
    val c = Canvas(b)
    val stroke = (sizeDp / 11f).coerceAtLeast(1.5f) * density
    val blue = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = ti(RouteBlue.toInt()); strokeWidth = stroke; style = Paint.Style.STROKE }
    val white = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = ti(0xFFFFFFFF.toInt()) }
    val r = px / 2f
    c.drawCircle(r, r, r - stroke / 2, white)
    c.drawCircle(r, r, r - stroke / 2, blue)
    val arm = px * 0.55f / 2
    c.drawLine(r - arm, r, r + arm, r, blue)
    c.drawLine(r, r - arm, r, r + arm, blue)
    return b
}

/** The hazard mark (the desktop's HazardMark): a yellow triangle with "!", in a white halo. */
private fun hazardMark(density: Float, sizeDp: Float): Bitmap {
    val px = (sizeDp * density).roundToInt()
    val b = Bitmap.createBitmap(px, px, Bitmap.Config.ARGB_8888)
    b.density = (density * 160).roundToInt()
    val c = Canvas(b)
    val s = px / 24f
    c.scale(s, s)
    c.translate(1f, 1f)
    val tri = Path().apply { moveTo(11f, 2f); lineTo(21f, 20f); lineTo(1f, 20f); close() }
    val join = Paint.Join.ROUND
    c.drawPath(tri, Paint(Paint.ANTI_ALIAS_FLAG).apply { color = ti(0xFFFFFFFF.toInt()); style = Paint.Style.STROKE; strokeWidth = 4f; strokeJoin = join })
    c.drawPath(tri, Paint(Paint.ANTI_ALIAS_FLAG).apply { color = ti(0xFFF5C518.toInt()) })
    c.drawPath(tri, Paint(Paint.ANTI_ALIAS_FLAG).apply { color = ti(0xFF7A4A00.toInt()); style = Paint.Style.STROKE; strokeWidth = 1.2f; strokeJoin = join })
    val ink = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = ti(0xFF141A21.toInt()); strokeWidth = 2f; strokeCap = Paint.Cap.ROUND }
    c.drawLine(11f, 8f, 11f, 14f, ink)
    c.drawLine(11f, 16.5f, 11f, 17.5f, ink)
    return b
}
