package com.openwaterplotter.chartplotter

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import android.graphics.PointF
import android.graphics.RectF
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import org.json.JSONArray
import org.json.JSONObject
import org.maplibre.android.geometry.LatLng
import org.maplibre.android.maps.MapLibreMap
import org.maplibre.android.maps.Style
import org.maplibre.android.style.expressions.Expression
import org.maplibre.android.style.layers.PropertyFactory
import org.maplibre.android.style.layers.SymbolLayer
import org.maplibre.android.style.sources.GeoJsonSource
import org.maplibre.geojson.Feature
import org.maplibre.geojson.FeatureCollection
import org.maplibre.geojson.Point
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.hypot
import kotlin.math.roundToInt
import kotlin.math.sin

// Markers (FR-NAV-014), as the desktop's: tap the chart, Drop
// marker, pick what it marks (its name is that until something else is typed), and it's kept in
// the core's saved markers. Tapping one shows when and where it was dropped, with "Clear from the
// chart" (kept in Storage) and Delete.

/** What a marker can mark: the core's markers::ICONS, with the words the desktop shows. */
internal val MarkerKinds = listOf(
    "marker" to "Marker",
    "fish" to "Fish",
    "crab_pot" to "Crab pots",
    "rock" to "Rock",
    "obstruction" to "Obstruction",
    "anchorage" to "Anchorage",
    "favorite" to "Favorite",
    "dive" to "Dive site",
)

internal fun markerLabel(icon: String) = MarkerKinds.firstOrNull { it.first == icon }?.second ?: "Marker"

/** A marker's name: its own, else what it marks. */
internal fun markerName(m: JSONObject) = m.optString("name").ifEmpty { markerLabel(m.optString("icon")) }

/**
 * Shown from this zoom, as the desktop (and the tide stations): further out they'd crowd the chart.
 */
private const val MarkerMinZoom = 10.0

/**
 * The markers' icons as MapLibre images, their source, and their layer (under the route, so the
 * route's points stay on top to be dragged).
 */
internal fun addMarkerLayers(style: Style, context: Context) {
    val density = context.resources.displayMetrics.density
    for ((id, _) in MarkerKinds) style.addImage("marker-$id", markerBitmap(id, density, 30f))
    style.addSource(GeoJsonSource("markers"))
    style.addLayer(
        SymbolLayer("markers-icon", "markers").withProperties(
            PropertyFactory.iconImage(Expression.concat(Expression.literal("marker-"), Expression.get("icon"))),
            PropertyFactory.iconAllowOverlap(true),
            PropertyFactory.iconIgnorePlacement(true),
        ).apply { minZoom = MarkerMinZoom.toFloat() }
    )
}

/** The markers shown on the chart (those cleared from it are kept, not drawn). */
internal fun showMarkers(style: Style, markers: JSONArray?) {
    val source = style.getSourceAs<GeoJsonSource>("markers") ?: return
    val features = markers.objects().filter { it.optBoolean("shown", true) }.map { m ->
        Feature.fromGeometry(Point.fromLngLat(m.optDouble("lon"), m.optDouble("lat"))).apply {
            addStringProperty("icon", m.optString("icon").ifEmpty { "marker" })
        }
    }
    source.setGeoJson(FeatureCollection.fromFeatures(features))
}

/**
 * The marker under a tap: its index in the state's markers, the nearest within a finger's
 * reach; -1 for none (or while they're hidden, zoomed out).
 */
internal fun markerAt(map: MapLibreMap, markers: JSONArray?, at: PointF, reachPx: Float): Int {
    if (map.cameraPosition.zoom < MarkerMinZoom) return -1
    var best = -1
    var bestD = reachPx
    markers.objects().forEachIndexed { i, m ->
        if (!m.optBoolean("shown", true)) return@forEachIndexed
        val p = map.projection.toScreenLocation(LatLng(m.optDouble("lat"), m.optDouble("lon")))
        val d = hypot(p.x - at.x, p.y - at.y)
        if (d < bestD) {
            best = i
            bestD = d
        }
    }
    return best
}

/**
 * A marker's icon (the desktop's ChartStyles::markerIcon): an orange badge with a white edge,
 * the same for every kind so a marker is told from the chart's own symbols, and the picture on it.
 * Drawn on a 64-unit grid.
 */
internal fun markerBitmap(kind: String, density: Float, sizeDp: Float): Bitmap {
    val px = (sizeDp * density).roundToInt()
    val b = Bitmap.createBitmap(px, px, Bitmap.Config.ARGB_8888)
    // So MapLibre shows it at sizeDp, not at its pixels.
    b.density = (density * 160).roundToInt()
    val c = Canvas(b)
    c.scale(px / 64f, px / 64f)
    val fill = 0xFFF08C00.toInt()
    val ink = 0xFF1E2A33.toInt()
    val white = 0xFFFFFFFF.toInt()
    fun solid(color: Int) = Paint(Paint.ANTI_ALIAS_FLAG).apply { this.color = ti(color, keep = (color and 0xFFFFFF) != 0xFFFFFF); style = Paint.Style.FILL }
    fun line(color: Int, w: Float) = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        this.color = ti(color, keep = (color and 0xFFFFFF) != 0xFFFFFF); style = Paint.Style.STROKE; strokeWidth = w
        strokeCap = Paint.Cap.ROUND; strokeJoin = Paint.Join.ROUND
    }
    c.drawCircle(32f, 32f, 27f, solid(fill))
    c.drawCircle(32f, 32f, 27f, line(white, 5f))
    val pen = line(ink, 3.5f)
    val inkFill = solid(ink)
    fun path(vararg pts: Float) = Path().apply {
        moveTo(pts[0], pts[1])
        for (i in 2 until pts.size step 2) lineTo(pts[i], pts[i + 1])
        close()
    }
    when (kind) {
        "fish" -> {
            // Body pointing left, tail on the right, an eye.
            val body = RectF(16f, 25f, 40f, 39f)
            c.drawOval(body, inkFill); c.drawOval(body, pen)
            val tail = path(38f, 32f, 48f, 24f, 48f, 40f)
            c.drawPath(tail, inkFill); c.drawPath(tail, pen)
            c.drawCircle(22f, 30f, 2.2f, solid(fill))
        }
        "crab_pot" -> {
            // A trap: a box with its mesh, and the float line above it.
            c.drawRect(19f, 27f, 45f, 44f, pen)
            c.drawLine(28f, 27f, 28f, 44f, pen)
            c.drawLine(36f, 27f, 36f, 44f, pen)
            c.drawLine(19f, 35.5f, 45f, 35.5f, pen)
            c.drawLine(32f, 27f, 32f, 20f, pen)
            c.drawCircle(32f, 18f, 3.5f, inkFill); c.drawCircle(32f, 18f, 3.5f, pen)
        }
        "rock" -> {
            // A lumpy stone, filled.
            val rock = path(17f, 42f, 21f, 30f, 28f, 23f, 37f, 25f, 44f, 32f, 47f, 42f)
            c.drawPath(rock, inkFill); c.drawPath(rock, pen)
        }
        "obstruction" -> {
            // A warning triangle with "!".
            c.drawPath(path(32f, 17f, 47f, 44f, 17f, 44f), pen)
            c.drawLine(32f, 26f, 32f, 35f, pen)
            c.drawCircle(32f, 40f, 2.2f, inkFill)
        }
        "anchorage" -> {
            // An anchor: ring, shank, stock, arms.
            c.drawCircle(32f, 19f, 3.5f, pen)
            c.drawLine(32f, 23f, 32f, 46f, pen)
            c.drawLine(25f, 28f, 39f, 28f, pen)
            c.drawArc(RectF(19f, 30f, 45f, 46f), 0f, 180f, false, pen)
        }
        "favorite" -> {
            // A five-pointed star, filled.
            val star = Path()
            for (i in 0 until 10) {
                val r = if (i % 2 == 0) 15.0 else 6.5
                val a = -PI / 2 + i * PI / 5
                val x = (32 + r * cos(a)).toFloat()
                val y = (33 + r * sin(a)).toFloat()
                if (i == 0) star.moveTo(x, y) else star.lineTo(x, y)
            }
            star.close()
            c.drawPath(star, inkFill); c.drawPath(star, pen)
        }
        "dive" -> {
            // The diver-down flag: red with a white diagonal, in any palette (it's a flag).
            val flag = RectF(18f, 21f, 46f, 43f)
            c.drawRect(flag, solid(0xFFD92D20.toInt()))
            c.save()
            c.clipRect(flag)
            c.drawLine(flag.left, flag.top, flag.right, flag.bottom, Paint(Paint.ANTI_ALIAS_FLAG).apply {
                color = white; style = Paint.Style.STROKE; strokeWidth = 5f
            })
            c.restore()
            c.drawRect(flag, line(ink, 2.5f))
        }
        // A plain marker: a dot.
        else -> c.drawCircle(32f, 32f, 6f, inkFill)
    }
    return b
}

private val Dark get() = tc(0xFF1B1F24)
private val Gray get() = tc(0xFF5B6670)

/**
 * "What are you marking?" (one step): a grid of what it can mark
 * and its name, which follows the pick until something is typed. Drop marker (or Enter) drops
 * it; Cancel, Back or a tap beside it drops nothing.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun MarkerPickDialog(onDrop: (icon: String, name: String) -> Unit, onCancel: () -> Unit) {
    val context = LocalContext.current
    val density = context.resources.displayMetrics.density
    val pictures = remember { MarkerKinds.associate { (id, _) -> id to markerBitmap(id, density, 40f).asImageBitmap() } }
    var icon by remember { mutableStateOf("marker") }
    var name by remember { mutableStateOf(markerLabel("marker")) }
    var typed by remember { mutableStateOf(false) }
    fun drop() = onDrop(icon, name.trim())
    Dialog(onDismissRequest = onCancel) {
        Surface(shape = RoundedCornerShape(16.dp), color = tc(0xFFFFFFFF), modifier = Modifier.widthIn(max = 440.dp)) {
            Column(
                Modifier.verticalScroll(rememberScrollState()).padding(20.dp),
                verticalArrangement = Arrangement.spacedBy(14.dp),
            ) {
                Text("What are you marking?", fontSize = 19.sp, fontWeight = FontWeight.Bold, color = Dark)
                // Four across, as the desktop's grid.
                FlowRow(
                    Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                    maxItemsInEachRow = 4,
                ) {
                    for ((id, label) in MarkerKinds) {
                        val chosen = icon == id
                        Surface(
                            onClick = {
                                icon = id
                                if (!typed) name = label
                            },
                            shape = RoundedCornerShape(10.dp),
                            color = if (chosen) tc(0xFFDBE7FF) else tc(0xFFEEF1F3),
                            border = if (chosen) BorderStroke(2.dp, tc(0xFF1D4ED8)) else null,
                            modifier = Modifier.weight(1f).height(88.dp),
                        ) {
                            Column(
                                horizontalAlignment = Alignment.CenterHorizontally,
                                verticalArrangement = Arrangement.Center,
                            ) {
                                Image(pictures.getValue(id), contentDescription = null, Modifier.size(40.dp))
                                Text(
                                    label, Modifier.padding(top = 6.dp), fontSize = 13.sp, maxLines = 1,
                                    fontWeight = if (chosen) FontWeight.Bold else null, color = Dark,
                                )
                            }
                        }
                    }
                }
                Text("Name", fontSize = 15.sp, color = Gray)
                OutlinedTextField(
                    value = name,
                    onValueChange = { name = it.take(200); typed = true },
                    singleLine = true,
                    colors = androidx.compose.material3.OutlinedTextFieldDefaults.colors(
                        focusedBorderColor = Dark, cursorColor = Dark,
                        selectionColors = androidx.compose.foundation.text.selection.TextSelectionColors(Dark, tc(0x403B82F6)),
                    ),
                    keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
                    keyboardActions = KeyboardActions(onDone = { drop() }),
                    modifier = Modifier.fillMaxWidth(),
                )
                Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    BarButton("Drop marker", tc(0xFF1E2A33), tc(0xFFFFFFFF), ::drop, bold = false)
                    BarButton("Cancel", null, Dark, onCancel, bold = false)
                }
            }
        }
    }
}

/**
 * A marker tapped, on the card: its name, what it marks (when the name doesn't say), when and
 * where it was dropped, "Clear from the chart" (it stays in Storage) and Delete.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun MarkerBox(marker: JSONObject, units: Units, onClear: () -> Unit, onDelete: () -> Unit) {
    val name = markerName(marker)
    val label = markerLabel(marker.optString("icon"))
    Column(
        Modifier.fillMaxWidth().background(tc(0xFFEEF3F8), RoundedCornerShape(8.dp)).padding(10.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Text(name, fontSize = 19.sp, fontWeight = FontWeight.Bold, color = Dark)
        Text(
            (if (name != label) "$label. " else "") + "Dropped " + units.pastTime(marker.optDouble("at_unix")) +
                " at " + positionText(marker.optDouble("lat"), marker.optDouble("lon")),
            fontSize = 15.sp, color = Dark,
        )
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            BarButton("Clear from the chart", null, Dark, onClear, bold = false)
            BarButton("Delete", null, Dark, onDelete, bold = false)
        }
    }
}

/** A position as the desktop writes it: 47°40.800′ N  122°25.200′ W. */
internal fun positionText(lat: Double, lon: Double): String {
    fun part(v: Double, pos: String, neg: String, width: Int): String {
        val a = kotlin.math.abs(v)
        var deg = a.toInt()
        var min = Math.round((a - deg) * 60000) / 1000.0
        if (min >= 60) {
            deg += 1
            min -= 60
        }
        // A no-break space: the letter stays with its number when the line wraps.
        return deg.toString().padStart(width, '0') + "°" + "%06.3f".format(java.util.Locale.US, min) + "′ " + if (v < 0) neg else pos
    }
    return part(lat, "N", "S", 2) + "  " + part(lon, "E", "W", 3)
}
