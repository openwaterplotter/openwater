package com.openwaterplotter.chartplotter

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import android.graphics.PointF
import org.json.JSONArray
import org.json.JSONObject
import org.maplibre.android.geometry.LatLng
import org.maplibre.android.geometry.LatLngQuad
import org.maplibre.android.maps.MapLibreMap
import org.maplibre.android.maps.Style
import org.maplibre.android.style.expressions.Expression
import org.maplibre.android.style.layers.CircleLayer
import org.maplibre.android.style.layers.FillLayer
import org.maplibre.android.style.layers.Layer
import org.maplibre.android.style.layers.LayoutPropertyValue
import org.maplibre.android.style.layers.LineLayer
import org.maplibre.android.style.layers.PaintPropertyValue
import org.maplibre.android.style.layers.Property
import org.maplibre.android.style.layers.PropertyFactory
import org.maplibre.android.style.layers.PropertyValue
import org.maplibre.android.style.layers.RasterLayer
import org.maplibre.android.style.layers.SymbolLayer
import org.maplibre.android.style.sources.GeoJsonSource
import org.maplibre.android.style.sources.ImageSource
import kotlin.math.cos
import kotlin.math.floor
import kotlin.math.hypot
import kotlin.math.roundToInt
import kotlin.math.sin

// What the Layers button adds to the chart (docs/09 §9.3), as the
// desktop's ChartView.qml draws it: tide stations and the tide in the soundings (FR-ENV-001,
// FR-ENV-004), current arrows (FR-ENV-002), other ships by AIS (FR-DAT-010) and the wind as barbs,
// arrows and colors (FR-ENV-003). The core works out every value for the time shown; this only
// draws. The icons are the desktop's (chart_styles.cpp), drawn here with Android's Canvas: a unit
// of their grid is a dp, and the layers use the desktop's icon sizes.

/** The Home chart's view name (the core's views::HOME): its answers are kept under it. */
internal const val HomeView = "home"

/** From this zoom, as the desktop: tide stations and the tide in the soundings, current arrows. */
internal const val TideMinZoom = 10.0
internal const val CurrentArrowZoom = 10.0

private const val ShipInk = 0xFF138A3D.toInt()
private const val ShipLostInk = 0xFF8A8F98.toInt()
private const val BoatInk = 0xFFE0201B.toInt()
private const val ShipAlarmInk = 0xFFD92D20.toInt()
private const val AtonInk = 0xFFB03C95.toInt()
private const val CurrentInk = 0xFF1D4F91.toInt()
private const val CurrentMarkInk = 0xFF10151A.toInt()
private const val Ink = 0xFF1B1F24.toInt()
private const val BracketInk = 0xFF1E2A33.toInt()
private const val White = 0xFFFFFFFF.toInt()

/**
 * The wind's color bands (the desktop's kWindBands: PredictWind's), each at the
 * speed its band stands for: calm, 5, 10, ... 45 and up; mostly solid (alpha 200).
 */
internal val WindBands = intArrayOf(0x830cd7, 0x3436f3, 0x3bbd2c, 0xd2d503, 0xfc7a01, 0xfd0500, 0xc90002, 0x930101, 0x650200, 0x380000)
private const val WindAlpha = 200
private const val WindSoftPx = 2.0

/**
 * The band for a speed, as the barbs round: calm under 3 kn (three fifths of a band), else the
 * nearest (ADR-0010 §2).
 */
internal fun windBand(knots: Double, bandKn: Double): Int {
    val x = knots / bandKn
    return minOf(WindBands.size - 1, if (x < 0.6) 0 else maxOf(1, Math.round(x).toInt()))
}

// ---- Icons ----

/** A bitmap of `w` × `h` grid units, a unit a dp, drawn on that grid. */
private fun icon(w: Int, h: Int, density: Float, draw: Canvas.() -> Unit): Bitmap {
    val b = Bitmap.createBitmap((w * density).roundToInt().coerceAtLeast(1), (h * density).roundToInt().coerceAtLeast(1), Bitmap.Config.ARGB_8888)
    b.density = (density * 160).roundToInt()
    Canvas(b).apply { scale(density, density); draw() }
    return b
}

private fun fill(color: Int) = Paint(Paint.ANTI_ALIAS_FLAG).apply { this.color = ti(color, keep = color != White); style = Paint.Style.FILL }
private fun stroke(color: Int, w: Float) = Paint(Paint.ANTI_ALIAS_FLAG).apply {
    this.color = ti(color, keep = color != White); style = Paint.Style.STROKE; strokeWidth = w
    strokeCap = Paint.Cap.ROUND; strokeJoin = Paint.Join.ROUND
}
private fun poly(vararg pts: Float) = Path().apply {
    moveTo(pts[0], pts[1])
    for (i in 2 until pts.size step 2) lineTo(pts[i], pts[i + 1])
    close()
}

/** Another ship: an acute triangle pointing north; crossed out when it has missed its reports. */
private fun shipIcon(color: Int, lost: Boolean, d: Float) = icon(64, 64, d) {
    val t = poly(32f, 5f, 47f, 59f, 17f, 59f)
    drawPath(t, fill(color)); drawPath(t, stroke(White, 5f))
    if (lost) {
        for ((c, w) in listOf(White to 9f, color to 4f)) {
            drawLine(12f, 18f, 52f, 54f, stroke(c, w)); drawLine(52f, 18f, 12f, 54f, stroke(c, w))
        }
    }
}

/** A rescue beacon (IEC 62288's AIS-SART): a circle with a cross, over a white edge. */
private fun beaconIcon(d: Float) = icon(64, 64, d) {
    for ((c, w) in listOf(White to 11f, ShipAlarmInk to 5f)) {
        drawCircle(32f, 32f, 24f, stroke(c, w))
        drawLine(17f, 17f, 47f, 47f, stroke(c, w)); drawLine(47f, 17f, 17f, 47f, stroke(c, w))
    }
}

/**
 * An aid to navigation sending AIS (Chart No. 1 S 17-18): the magenta radio circle, and inside,
 * for a virtual one, what kind of mark it stands for.
 */
private fun atonIcon(symbol: String, d: Float) = icon(64, 64, d) {
    val c = 32f
    drawCircle(c, c, 24f, Paint(Paint.ANTI_ALIAS_FLAG).apply { color = White; style = Paint.Style.STROKE; strokeWidth = 9f })
    drawCircle(c, c, 24f, Paint(Paint.ANTI_ALIAS_FLAG).apply { color = AtonInk; style = Paint.Style.STROKE; strokeWidth = 4f })
    val black = 0xFF1B1F24.toInt()
    val yellow = 0xFFF2D01C.toInt()
    val red = 0xFFD92D20.toInt()
    val green = 0xFF2F9E44.toInt()
    val edge = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = black; style = Paint.Style.STROKE; strokeWidth = 2f }
    fun shape(p: Path, color: Int) { drawPath(p, fill(color)); drawPath(p, edge) }
    fun disc(color: Int) { drawCircle(c, c, 14f, fill(color)); drawCircle(c, c, 14f, edge) }
    fun dot(dy: Float, r: Float) = drawCircle(c, c + dy, r, fill(black))
    fun cone(dy: Float, up: Boolean) {
        val s = if (up) -1f else 1f
        shape(poly(c - 7, c + dy - 5 * s, c + 7, c + dy - 5 * s, c, c + dy + 5 * s), black)
    }
    when (symbol) {
        "north", "south", "east", "west" -> {
            disc(yellow)
            cone(-6f, symbol == "north" || symbol == "east")
            cone(6f, symbol == "north" || symbol == "west")
        }
        "port" -> shape(poly(c - 10, c + 8, c - 5, c - 8, c + 10, c - 8, c + 5, c + 8), green)
        "starboard" -> shape(poly(c, c - 10, c + 10, c + 8, c - 10, c + 8), red)
        "danger" -> { disc(red); dot(-5f, 3.5f); dot(5f, 3.5f) }
        "safe" -> { disc(red); dot(0f, 3f) }
        "special" -> { disc(yellow); dot(0f, 3f) }
        "virtual" -> drawCircle(c, c, 4f, fill(AtonInk))
    }
}

/** A current arrow pointing east, `length` long: a shaft of one thickness, a head of one size. */
private fun currentIcon(length: Int, d: Float) = icon(length, 48, d) {
    val tail = 5f
    val tip = length - 5f
    val head = minOf(32f, (tip - tail) * 0.55f)
    val a = poly(tail, 17f, tip - head, 17f, tip - head, 4f, tip, 24f, tip - head, 44f, tip - head, 31f, tail, 31f)
    drawPath(a, stroke(White, 4f)); drawPath(a, fill(CurrentInk))
}

/** Slack: a short arrow with a head at each end. */
private fun currentSlackIcon(length: Int, d: Float) = icon(length, 48, d) {
    val left = 5f
    val right = length - 5f
    val head = minOf(32f, (right - left) * 0.3f)
    val a = poly(left, 24f, left + head, 4f, left + head, 17f, right - head, 17f, right - head, 4f, right, 24f,
        right - head, 44f, right - head, 31f, left + head, 31f, left + head, 44f)
    drawPath(a, stroke(White, 4f)); drawPath(a, fill(CurrentInk))
}

/**
 * What the current is doing: a small triangle behind the tail, pointing with
 * the head while it builds, against it while it eases.
 */
private fun currentMarkIcon(forward: Boolean, d: Float) = icon(32, 48, d) {
    drawPath(if (forward) poly(10f, 16f, 10f, 32f, 22f, 24f) else poly(22f, 16f, 22f, 32f, 10f, 24f), fill(CurrentMarkInk))
}

/**
 * A wind barb pointing into the wind (north up): feathers for its strength, a half 5 knots, a
 * full 10, a pennant 50, on the right in the north and the left in the south; calm a circle.
 */
private fun windBarbIcon(knots: Int, south: Boolean, d: Float) = icon(96, 96, d) {
    val c = 48f
    val staff = 40f
    val spacing = 7f
    val full = 22f
    val slant = Math.toRadians(65.0)
    val side = if (south) -1f else 1f
    val lines = Path()
    val pennants = Path()
    if (knots <= 0) {
        lines.addCircle(c, c, 7f, Path.Direction.CW)
    } else {
        val tip = c - staff
        lines.moveTo(c, c); lines.lineTo(c, tip)
        var left = (knots + 2) / 5 * 5
        var y = tip
        while (left >= 50) {
            pennants.addPath(poly(c, y, c + side * full * sin(slant).toFloat(), y - full * cos(slant).toFloat() + spacing, c, y + spacing))
            y += spacing + 2
            left -= 50
        }
        if (left == 5 && y == tip) y += spacing
        while (left >= 5) {
            val len = if (left >= 10) full else full / 2
            lines.moveTo(c, y)
            lines.lineTo(c + side * len * sin(slant).toFloat(), y - len * cos(slant).toFloat())
            y += spacing
            left -= 10
        }
    }
    drawPath(lines, stroke(White, 8f)); drawPath(pennants, fill(White))
    drawPath(lines, stroke(Ink, 3f)); drawPath(pennants, fill(Ink)); drawPath(pennants, stroke(Ink, 1.5f))
}

/** The colors' arrow: a shaft and a head the way the wind blows (north up). */
private fun windArrowIcon(d: Float) = icon(64, 64, d) {
    val c = 32f
    val head = poly(c, c - 20, c + 9, c - 5, c - 9, c - 5)
    drawLine(c, c + 18, c, c - 8, stroke(White, 9f))
    drawPath(head, fill(White)); drawPath(head, stroke(White, 5f))
    drawLine(c, c + 18, c, c - 8, stroke(Ink, 3.5f))
    drawPath(head, fill(Ink)); drawPath(head, stroke(Ink, 1f))
}

// ---- Layers ----

private fun set(layer: Layer, paint: Map<String, Any> = emptyMap(), layout: Map<String, Any> = emptyMap(), keep: Boolean = false): Layer {
    val values = buildList<PropertyValue<*>> {
        // Colors in the palette (FR-CHT-005): the style is made again when it changes. `keep`:
        // only dimmed at night, as Theme.hex's.
        for ((k, v) in paint) add(PaintPropertyValue(k, if (v is String) Theme.hex(v, keep) else v))
        for ((k, v) in layout) add(LayoutPropertyValue(k, v))
    }
    layer.setProperties(*values.toTypedArray())
    return layer
}
private fun ex(json: String): Expression = Expression.raw(Theme.hexes(json))
private val Free = mapOf<String, Any>("icon-allow-overlap" to true, "icon-ignore-placement" to true)

/**
 * The chart's own layers (from its style) that stay while the wind's colors show: land, water and
 * the shore (where the coastline stops, seawalls and piers), and the towns' and land's names (the
 * desktop's windPlainKeep).
 */
private val PlainKeep = setOf("background", "under", "depare", "coalne", "streams", "structures-edge", "names", "wind-colors")

/**
 * Under the user's own marks: the wind's colors (under the chart's shore), the tide stations,
 * the current arrows and the wind's barbs and arrows.
 */
internal fun addUnderLayers(style: Style, context: Context) {
    val d = context.resources.displayMetrics.density
    // The wind's colors: a clear picture until there's wind.
    val clear = Bitmap.createBitmap(1, 1, Bitmap.Config.ARGB_8888)
    style.addSource(ImageSource("wind-colors", worldQuad(), clear))
    val colors = set(RasterLayer("wind-colors", "wind-colors"), paint = mapOf("raster-resampling" to "linear", "raster-fade-duration" to 0f))
    val firstSymbol = style.layers.firstOrNull { it is SymbolLayer }?.id
    when {
        style.getLayer("coalne") != null -> style.addLayerBelow(colors, "coalne")
        firstSymbol != null -> style.addLayerBelow(colors, firstSymbol)
        else -> style.addLayer(colors)
    }
    // Where the user has charts: everywhere else under a light veil, so downloaded areas stand out
    // even zoomed out to the whole world. The core works out the shape
    // (charts::footprint); it fades out with the world map between zoom 8 and 9, so it never dims
    // a chart being navigated on (the desktop's veilLayer).
    style.addSource(GeoJsonSource("charts-veil"))
    style.addLayerBelow(set(FillLayer("charts-veil-fill", "charts-veil"), paint = mapOf(
        "fill-color" to "#eef0f2", "fill-opacity" to ex("""["interpolate", ["linear"], ["zoom"], 8, 0.55, 9, 0]"""),
    )), "wind-colors")

    // Each station is its "T", unnamed, so the chart stays readable where stations are close
    // together; its card names it, beside the same "T" (FR-ENV-001).
    // Its colors kept (dimmed at night), as the desktop's and the card's beside the name.
    style.addSource(GeoJsonSource("tide-stations"))
    style.addLayer(set(CircleLayer("tide-stations-dot", "tide-stations"), paint = mapOf(
        "circle-radius" to 9f, "circle-color" to "#0b6fa4", "circle-stroke-color" to "#ffffff", "circle-stroke-width" to 1.5f,
    ), keep = true).apply { minZoom = TideMinZoom.toFloat() })
    style.addLayer(set(SymbolLayer("tide-stations-label", "tide-stations"), paint = mapOf("text-color" to "#ffffff"), layout = mapOf(
        "text-field" to "T", "text-font" to arrayOf("Noto Sans Regular"), "text-size" to 13f,
        "text-allow-overlap" to true, "text-ignore-placement" to true,
    ), keep = true).apply { minZoom = TideMinZoom.toFloat() })

    // Current arrows: eight lengths in steps of about half a knot, slack, and the trend marks.
    listOf(70, 90, 110, 130, 154, 178, 200, 220).forEachIndexed { i, len -> style.addImage("cur-$i", currentIcon(len, d)) }
    style.addImage("cur-slack", currentSlackIcon(80, d))
    style.addImage("cur-mark-forward", currentMarkIcon(true, d))
    style.addImage("cur-mark-back", currentMarkIcon(false, d))
    style.addSource(GeoJsonSource("current-arrows"))
    val turned = mapOf<String, Any>(
        "icon-anchor" to "center", "icon-rotate" to ex("""["-", ["get", "heading"], 90]"""),
        "icon-rotation-alignment" to "map", "icon-size" to 0.5f,
    ) + Free
    style.addLayer(set(SymbolLayer("current-arrows-moving", "current-arrows"), layout = turned + mapOf(
        "icon-image" to ex("""["step", ["get", "kn"], "cur-0", 0.5, "cur-1", 1, "cur-2", 1.5, "cur-3", 2.5, "cur-4", 3.5, "cur-5", 4.5, "cur-6", 5.5, "cur-7"]"""),
    )).also { (it as SymbolLayer).setFilter(ex("""["!=", ["get", "trend"], "slack"]""")) })
    style.addLayer(set(SymbolLayer("current-arrows-slack", "current-arrows"), layout = turned + mapOf("icon-image" to "cur-slack"))
        .also { (it as SymbolLayer).setFilter(ex("""["==", ["get", "trend"], "slack"]""")) })
    // Behind the tail: each arrow length has its own place for the mark.
    val markAt = """["step", ["get", "kn"], ["literal", [-40, 0]], 0.5, ["literal", [-50, 0]], 1, ["literal", [-60, 0]], 1.5, ["literal", [-70, 0]], 2.5, ["literal", [-82, 0]], 3.5, ["literal", [-94, 0]], 4.5, ["literal", [-105, 0]], 5.5, ["literal", [-115, 0]]]"""
    for ((id, image, trend) in listOf(
        Triple("current-mark-building", "cur-mark-forward", "building"),
        Triple("current-mark-easing", "cur-mark-back", "easing"),
    )) {
        style.addLayer(set(SymbolLayer(id, "current-arrows"), layout = turned + mapOf("icon-image" to image, "icon-offset" to ex(markAt)))
            .also { (it as SymbolLayer).setFilter(ex("""["==", ["get", "trend"], "$trend"]""")) })
    }

    // Wind barbs (every 5 knots to 100, and calm; each way round for the hemispheres) and the
    // colors' arrows, on the same points; the style picks which by filter.
    for (south in listOf(false, true)) for (k in 0..20) {
        style.addImage("barb-${k * 5}" + if (south) "-s" else "", windBarbIcon(k * 5, south, d))
    }
    style.addImage("wind-arrow", windArrowIcon(d))
    style.addSource(GeoJsonSource("wind-barbs"))
    style.addLayer(set(SymbolLayer("wind-barbs", "wind-barbs"), layout = Free + mapOf(
        "icon-image" to ex("""["concat", "barb-", ["to-string", ["get", "b"]], ["case", ["get", "s"], "-s", ""]]"""),
        "icon-anchor" to "center", "icon-rotate" to ex("""["get", "from"]"""), "icon-rotation-alignment" to "map", "icon-size" to 0.6f,
    )))
    style.addLayer(set(SymbolLayer("wind-arrows", "wind-barbs"), layout = Free + mapOf(
        "icon-image" to "wind-arrow", "icon-anchor" to "center", "icon-rotate" to ex("""["+", ["get", "from"], 180]"""),
        "icon-rotation-alignment" to "map", "icon-size" to 0.5f,
    )))
}

/** Over the route, under the boat: other ships by AIS, and our boat's ghost at the time shown. */
internal fun addOverLayers(style: Style, context: Context) {
    val d = context.resources.displayMetrics.density
    addAheadLayers(style)
    style.addImage("ais-ship", shipIcon(ShipInk, false, d))
    style.addImage("ais-ship-lost", shipIcon(ShipLostInk, true, d))
    style.addImage("ais-ship-alarm", shipIcon(ShipAlarmInk, false, d))
    style.addImage("ais-beacon", beaconIcon(d))
    for (s in listOf("real", "virtual", "north", "east", "south", "west", "port", "starboard", "danger", "safe", "special")) {
        style.addImage("ais-aton-$s", atonIcon(s, d))
    }
    style.addSource(GeoJsonSource("ais"))
    val notAlarming = """["==", ["get", "alarm"], ""]"""
    val notBeacon = """["all", ["==", ["get", "beacon"], ""], ["==", ["get", "aton"], ""]]"""
    // Still ships hidden below zoom 9 unless passing close (ADR-0008 §6).
    val shownAtZoom = """["any", ["!=", ["get", "still"], true], ["!", $notAlarming], [">=", ["zoom"], 9]]"""
    val image = """["case", ["!", $notAlarming], "ais-ship-alarm", ["get", "lost"], "ais-ship-lost", "ais-ship"]"""
    // Smaller zoomed out: full size from zoom 10, 60% by zoom 7.
    val size = """["interpolate", ["linear"], ["zoom"], 7, ["case", ["!", $notAlarming], 0.7, ["get", "still"], 0.24, 0.33], 10, ["case", ["!", $notAlarming], 0.7, ["get", "still"], 0.4, 0.55]]"""
    fun SymbolLayer.only(filter: String) = apply { setFilter(ex(filter)) }
    fun LineLayer.only(filter: String) = apply { setFilter(ex(filter)) }
    style.addLayer((set(SymbolLayer("ais-aton", "ais"),
        paint = mapOf("text-color" to "#b03c95", "text-halo-color" to "#ffffff", "text-halo-width" to 1.5f),
        layout = Free + mapOf(
            "icon-image" to ex("""["concat", "ais-aton-", ["get", "aton"]]"""), "icon-size" to 0.5f, "icon-rotation-alignment" to "viewport",
            "text-field" to ex("""["case", ["get", "virtual"], "V-AIS", ""]"""), "text-font" to arrayOf("Noto Sans Regular"), "text-size" to 11f,
            "text-anchor" to "left", "text-offset" to arrayOf(1.5f, 0f), "text-allow-overlap" to true,
        )) as SymbolLayer).only("""["all", ["==", ["get", "part"], "ship"], ["!=", ["get", "aton"], ""]]"""))
    // With the timeline ahead: each moving ship where it will be, faded.
    style.addLayer((set(SymbolLayer("ais-ghost", "ais"), paint = mapOf("icon-opacity" to 0.5f), layout = Free + mapOf(
        "icon-image" to ex("""["case", $notAlarming, "ais-ship", "ais-ship-alarm"]"""), "icon-size" to 0.55f,
        "icon-rotate" to ex("""["get", "deg"]"""), "icon-rotation-alignment" to "map",
    )) as SymbolLayer).only("""["==", ["get", "part"], "ghost"]"""))
    style.addLayer((set(LineLayer("ais-vector-line", "ais"), paint = mapOf(
        "line-color" to Expression.raw(Theme.hexes("""["case", $notAlarming, "#138a3d", "#d92d20"]""", keep = true)),
        "line-width" to ex("""["case", $notAlarming, 2, 3]"""), "line-dasharray" to arrayOf(3f, 2f),
    )) as LineLayer).only("""["==", ["get", "part"], "vector"]"""))
    style.addLayer((set(SymbolLayer("ais-ship-upright", "ais"), layout = Free + mapOf(
        "icon-image" to ex(image), "icon-size" to ex(size), "icon-rotation-alignment" to "viewport",
    )) as SymbolLayer).only("""["all", ["==", ["get", "part"], "ship"], $notBeacon, ["<", ["get", "deg"], 0], $shownAtZoom]"""))
    style.addLayer((set(SymbolLayer("ais-ship-symbol", "ais"), layout = Free + mapOf(
        "icon-image" to ex(image), "icon-size" to ex(size), "icon-rotate" to ex("""["get", "deg"]"""), "icon-rotation-alignment" to "map",
    )) as SymbolLayer).only("""["all", ["==", ["get", "part"], "ship"], $notBeacon, [">=", ["get", "deg"], 0], $shownAtZoom]"""))
    style.addLayer((set(SymbolLayer("ais-beacon", "ais"), layout = Free + mapOf(
        "icon-image" to "ais-beacon", "icon-size" to 0.6f, "icon-rotation-alignment" to "viewport",
    )) as SymbolLayer).only("""["all", ["==", ["get", "part"], "ship"], ["!=", ["get", "beacon"], ""]]"""))
    // Moving ships named from zoom 11, still ones from 14; an aid's name under it.
    style.addLayer((set(SymbolLayer("ais-ship-name", "ais"),
        paint = mapOf("text-color" to "#24313d", "text-halo-color" to "#ffffff", "text-halo-width" to 1.5f),
        layout = mapOf(
            "text-field" to ex("""["step", ["zoom"], "", 11, ["case", ["get", "still"], "", ["get", "name"]], 14, ["get", "name"]]"""),
            "text-font" to arrayOf("Noto Sans Regular"), "text-size" to 12f,
            "text-anchor" to ex("""["case", ["==", ["get", "aton"], ""], "left", "top"]"""),
            "text-offset" to ex("""["case", ["==", ["get", "aton"], ""], ["literal", [1.1, 0]], ["literal", [0, 1.3]]]"""),
            "text-optional" to true,
        )) as SymbolLayer).only("""["==", ["get", "part"], "ship"]"""))

    // Where the boat is expected at the time shown: faded, and saying when it's waiting or there.
    style.addSource(GeoJsonSource("boat-ghost"))
    style.addLayer(set(CircleLayer("boat-ghost", "boat-ghost"), paint = mapOf(
        "circle-radius" to 9f, "circle-color" to "#e0201b", "circle-stroke-color" to "#ffffff", "circle-stroke-width" to 3f,
        "circle-opacity" to 0.55f, "circle-stroke-opacity" to 0.55f,
    )))
    style.addLayer(set(SymbolLayer("boat-ghost-words", "boat-ghost"),
        paint = mapOf("text-color" to "#1b1f24", "text-halo-color" to "#ffffff", "text-halo-width" to 1.5f),
        layout = mapOf(
            "text-field" to ex("""["get", "words"]"""), "text-font" to arrayOf("Noto Sans Italic"), "text-size" to 13f,
            "text-anchor" to "left", "text-offset" to arrayOf(1.4f, 0f), "text-allow-overlap" to true, "text-ignore-placement" to true,
        )))
}

/**
 * Corner brackets round each watched ship, as ECDIS marks a selected target;
 * larger and bolder round the open row's. Over the ships.
 */
internal fun addWatchLayers(style: Style, context: Context) {
    val d = context.resources.displayMetrics.density
    style.addImage("watch-bracket", bracketIcon(56, false, d))
    style.addImage("watch-bracket-lit", bracketIcon(68, true, d))
    style.addSource(GeoJsonSource("watched"))
    style.addLayer(set(SymbolLayer("watch-brackets", "watched"), layout = Free + mapOf(
        "icon-image" to ex("""["case", ["get", "lit"], "watch-bracket-lit", "watch-bracket"]"""),
    )))
}

private fun bracketIcon(size: Int, lit: Boolean, d: Float) = icon(size, size, d) {
    val m = 4f
    val l = if (lit) 17f else 13f
    val w = size - 2 * m
    // Each corner an L, from along one side through the corner to along the other.
    val corners = listOf(floatArrayOf(m, m, 1f, 1f), floatArrayOf(m + w, m, -1f, 1f), floatArrayOf(m, m + w, 1f, -1f), floatArrayOf(m + w, m + w, -1f, -1f))
    for ((color, lw) in listOf(White to (if (lit) 8f else 6f), BracketInk to (if (lit) 4.5f else 3f))) {
        val p = stroke(color, lw).apply { strokeCap = Paint.Cap.SQUARE; strokeJoin = Paint.Join.MITER }
        for (c in corners) {
            drawPath(Path().apply { moveTo(c[0] + c[2] * l, c[1]); lineTo(c[0], c[1]); lineTo(c[0], c[1] + c[3] * l) }, p)
        }
    }
}

/** The watched ships' brackets (`open`: the lit one). */
internal fun showWatched(style: Style, ships: JSONArray?, watched: List<Long>, open: Long) {
    val features = JSONArray()
    for (s in ships.objects()) {
        val mmsi = s.optLong("mmsi")
        if (mmsi !in watched) continue
        val p = s.optJSONObject("position") ?: continue
        features.put(JSONObject().put("type", "Feature")
            .put("geometry", JSONObject().put("type", "Point").put("coordinates", JSONArray().put(p.optDouble("lon")).put(p.optDouble("lat"))))
            .put("properties", JSONObject().put("lit", mmsi == open)))
    }
    source(style, "watched")?.setGeoJson(JSONObject().put("type", "FeatureCollection").put("features", features).toString())
}

// ---- Tracks (FR-NAV-005): the ones shown from Storage and the one being recorded (tracks_json),
// and from the newest recorded point to the boat, moving with it (points come
// only every so many meters, and a line stopping short of the boat would look as if recording
// had stopped). Yellow on a dark edge, under the markers, as the desktop's. ----
internal fun addTrackLayers(style: Style) {
    for (src in listOf("tracks", "track-tail")) {
        style.addSource(GeoJsonSource(src))
        val round = mapOf<String, Any>("line-join" to "round", "line-cap" to "round")
        style.addLayer(set(LineLayer("$src-casing", src), paint = mapOf(
            "line-color" to keptColor("#713f12"), "line-width" to 5f, "line-opacity" to 0.7f,
        ), layout = round))
        style.addLayer(set(LineLayer("$src-line", src), paint = mapOf(
            "line-color" to keptColor("#facc15"), "line-width" to 3f,
        ), layout = round))
    }
}

internal fun showTracks(style: Style, json: String?) {
    source(style, "tracks")?.setGeoJson(json ?: NoFeatures)
}

/**
 * The tail: from the newest recorded point (`last`, [lat, lon]) to the boat; none when not recording.
 */
internal fun showTrackTail(style: Style, last: JSONArray?, boat: Boat?) {
    source(style, "track-tail")?.setGeoJson(
        if (last == null || last.length() < 2 || boat == null) NoFeatures
        else JSONObject().put("type", "Feature").put("properties", JSONObject())
            .put("geometry", JSONObject().put("type", "LineString").put("coordinates", JSONArray()
                .put(JSONArray().put(last.optDouble(1)).put(last.optDouble(0)))
                .put(JSONArray().put(boat.lon).put(boat.lat)))).toString()
    )
}

/**
 * A track's extent from tracks_json (its features with this id), for going to it: south, west,
 * north, east; null if it isn't there.
 */
internal fun trackBounds(json: String?, id: String): DoubleArray? {
    val features = runCatching { JSONObject(json ?: return null).optJSONArray("features") }.getOrNull() ?: return null
    var s = 90.0; var w = 180.0; var n = -90.0; var e = -180.0; var any = false
    fun take(c: JSONArray) {
        if (c.length() >= 2 && c.opt(0) is Number) {
            val lon = c.optDouble(0); val lat = c.optDouble(1)
            s = minOf(s, lat); n = maxOf(n, lat); w = minOf(w, lon); e = maxOf(e, lon); any = true
        } else for (i in 0 until c.length()) c.optJSONArray(i)?.let(::take)
    }
    for (i in 0 until features.length()) {
        val f = features.optJSONObject(i) ?: continue
        if (f.optJSONObject("properties")?.optString("id") != id) continue
        f.optJSONObject("geometry")?.optJSONArray("coordinates")?.let(::take)
    }
    return if (any) doubleArrayOf(s, w, n, e) else null
}

/** Where the user has charts (the core's charts_veil_json); none under the wind's colors. */
internal fun showVeil(style: Style, json: String?) {
    source(style, "charts-veil")?.setGeoJson(json ?: NoFeatures)
}

// ---- Dangers ahead (FR-NAV-012): the corridor the core watches along the course, gray while
// nothing in it needs attention, red when something does; a red ring round each danger in it
// (bolder while not acknowledged), and by the nearest the time until the boat gets there. As the
// desktop's ChartView.qml draws them. ----

private fun keptColor(hex: String): Expression = Expression.raw("""["to-color", "${Theme.hex(hex, keep = true)}"]""")

private fun addAheadLayers(style: Style) {
    val red = Theme.hex("#d92d20", keep = true)
    val gray = Theme.hex("#8a9aa8")
    style.addSource(GeoJsonSource("ahead-corridor"))
    style.addLayer(set(FillLayer("ahead-corridor-fill", "ahead-corridor"), paint = mapOf(
        "fill-color" to Expression.raw("""["case", ["get", "alert"], ["to-color", "$red"], ["to-color", "$gray"]]"""),
        "fill-opacity" to Expression.raw("""["case", ["get", "alert"], 0.15, 0.08]"""),
    )))
    style.addLayer(set(LineLayer("ahead-corridor-line", "ahead-corridor"), paint = mapOf(
        "line-color" to Expression.raw("""["case", ["get", "alert"], ["to-color", "$red"], ["to-color", "$gray"]]"""),
        "line-opacity" to Expression.raw("""["case", ["get", "alert"], 0.8, 0.6]"""),
        "line-width" to 1.5f, "line-dasharray" to arrayOf(3f, 3f),
    )))
    style.addSource(GeoJsonSource("ahead-hazards"))
    style.addLayer(set(CircleLayer("ahead-rings", "ahead-hazards"), paint = mapOf(
        "circle-radius" to Expression.raw("""["case", ["get", "loud"], 17, 13]"""),
        "circle-opacity" to 0f,
        "circle-stroke-width" to Expression.raw("""["case", ["get", "loud"], 4, 2]"""),
        "circle-stroke-color" to keptColor("#d92d20"),
    )))
}

/**
 * The time until the boat reaches the nearest danger, in a red box above its ring: over the
 * boat's course line, so added after the boat's layers.
 */
internal fun addAheadLabels(style: Style, context: Context) {
    val d = context.resources.displayMetrics.density
    style.addImage("ahead-countdown-box", icon(12, 12, d) { drawRoundRect(0f, 0f, 12f, 12f, 3f, 3f, fill(ShipAlarmInk)) })
    style.addLayer((set(SymbolLayer("ahead-countdown", "ahead-hazards"),
        paint = mapOf("text-color" to keptColor("#ffffff")),
        layout = Free + mapOf(
            "text-field" to Expression.raw("""["get", "countdown"]"""), "text-font" to arrayOf("Noto Sans Bold"), "text-size" to 15f,
            "text-anchor" to "bottom", "text-offset" to arrayOf(0f, -1.5f), "text-allow-overlap" to true, "text-ignore-placement" to true,
            "icon-image" to "ahead-countdown-box", "icon-text-fit" to "both", "icon-text-fit-padding" to arrayOf(2f, 6f, 2f, 6f),
        )) as SymbolLayer).apply { setFilter(ex("""["has", "countdown"]""")) })
}

/**
 * The corridor and its dangers: `ahead` the state's, the boat's position and course; `since`
 * seconds since that state came (the countdown is counted down between the core's looks).
 */
internal fun showAhead(style: Style, ahead: JSONObject?, boat: Boat?, since: Double) {
    val on = ahead != null && ahead.optBoolean("active")
    val cog = boat?.cog
    val alert = on && ahead.optBoolean("alert")
    val corridor = if (on && boat != null && cog != null) {
        val len = ahead.optDouble("length_m", 0.0)
        val half = ahead.optDouble("half_width_m", 0.0)
        // Metres to degrees round the boat: good over a corridor's few miles.
        val mLat = 1.0 / 111_320.0
        val mLon = mLat / kotlin.math.max(0.01, cos(Math.toRadians(boat.lat)))
        val a = Math.toRadians(cog)
        fun at(along: Double, across: Double): JSONArray {
            // Along the course (north = 0, clockwise), across to starboard.
            val north = along * cos(a) - across * sin(a)
            val east = along * sin(a) + across * cos(a)
            return JSONArray().put(boat.lon + east * mLon).put(boat.lat + north * mLat)
        }
        val ring = JSONArray().put(at(0.0, -half)).put(at(len, -half)).put(at(len, half)).put(at(0.0, half)).put(at(0.0, -half))
        JSONObject().put("type", "FeatureCollection").put("features", JSONArray().put(JSONObject().put("type", "Feature")
            .put("geometry", JSONObject().put("type", "Polygon").put("coordinates", JSONArray().put(ring)))
            .put("properties", JSONObject().put("alert", alert)))).toString()
    } else NoFeatures
    source(style, "ahead-corridor")?.setGeoJson(corridor)
    val features = JSONArray()
    if (on) {
        ahead.optJSONArray("hazards").objects().forEachIndexed { i, h ->
            val props = JSONObject().put("loud", !h.optBoolean("acked"))
            if (i == 0) {
                val t = kotlin.math.max(0, Math.round(h.optDouble("seconds", 0.0) - since).toInt())
                props.put("countdown", "${t / 60}:%02d".format(t % 60))
            }
            features.put(JSONObject().put("type", "Feature")
                .put("geometry", JSONObject().put("type", "Point").put("coordinates", JSONArray().put(h.optDouble("lon")).put(h.optDouble("lat"))))
                .put("properties", props))
        }
    }
    source(style, "ahead-hazards")?.setGeoJson(JSONObject().put("type", "FeatureCollection").put("features", features).toString())
}

// ---- Crew overboard (FR-NAV-010), as the desktop's: a dashed line from the boat to the mark, and a
// life ring there, on every chart. The mark stays put: how they drift isn't guessed at. ----

private const val MobInk = 0xFFD3261B.toInt()

private fun mobIcon(d: Float) = icon(36, 36, d) {
    drawCircle(18f, 18f, 17f, fill(White))
    drawCircle(18f, 18f, 16f, stroke(MobInk, 2f))
    fun ring(color: Int, w: Float) = stroke(color, w).apply { strokeCap = Paint.Cap.BUTT }
    // The button's ring (Mob.kt), 25 dp across.
    val u = 25f / 24
    val r = 7.3f * u
    drawCircle(18f, 18f, r, ring(MobInk, 7 * u))
    for (start in LifeRingBands) drawArc(18 - r, 18 - r, 18 + r, 18 + r, start, LifeRingBand, false, ring(White, 5.2f * u))
}

internal fun addMobLayers(style: Style, context: Context) {
    style.addImage("mob", mobIcon(context.resources.displayMetrics.density))
    style.addSource(GeoJsonSource("mob"))
    val line = """["==", ["geometry-type"], "LineString"]"""
    fun LineLayer.only(filter: String) = apply { setFilter(ex(filter)) }
    style.addLayer((set(LineLayer("mob-line-edge", "mob"), paint = mapOf("line-color" to "#ffffff", "line-width" to 6f)) as LineLayer).only(line))
    style.addLayer((set(LineLayer("mob-line", "mob"),
        paint = mapOf("line-color" to "#d3261b", "line-width" to 3.5f, "line-dasharray" to arrayOf(3f, 2f)), keep = true) as LineLayer).only(line))
    style.addLayer((set(SymbolLayer("mob-mark", "mob"), layout = Free + mapOf("icon-image" to "mob")) as SymbolLayer)
        .apply { setFilter(ex("""["==", ["geometry-type"], "Point"]""")) })
}

internal fun showMob(style: Style, at: LatLng?, boat: Boat?) {
    fun feature(kind: String, coordinates: JSONArray) = JSONObject().put("type", "Feature").put("properties", JSONObject())
        .put("geometry", JSONObject().put("type", kind).put("coordinates", coordinates))
    val features = JSONArray()
    if (at != null) {
        val mark = JSONArray().put(at.longitude).put(at.latitude)
        features.put(feature("Point", mark))
        // (The short way round, across the date line.)
        if (boat != null) {
            val lon = at.longitude + ((boat.lon - at.longitude) % 360 + 540) % 360 - 180
            features.put(feature("LineString", JSONArray().put(JSONArray().put(lon).put(boat.lat)).put(mark)))
        }
    }
    source(style, "mob")?.setGeoJson(JSONObject().put("type", "FeatureCollection").put("features", features).toString())
}

/**
 * Our boat (the desktop's own-ship layers, FR-NAV-002): the red arrow pointing by its heading or
 * course (gray when the position is old, faded when only the last course is known, or pointing
 * north and faded before there's any: one symbol), the solid red course line to beyond the screen, and the dot
 * where it will be in 6 minutes. One source, each layer drawing its "part".
 */
internal fun addBoatLayers(style: Style, context: Context) {
    val d = context.resources.displayMetrics.density
    style.addImage("boat-arrow", boatIcon(BoatInk, d))
    style.addImage("boat-arrow-stale", boatIcon(ShipLostInk, d))
    style.addSource(GeoJsonSource("boat"))
    fun LineLayer.only(filter: String) = apply { setFilter(ex(filter)) }
    fun CircleLayer.only(filter: String) = apply { setFilter(ex(filter)) }
    fun SymbolLayer.only(filter: String) = apply { setFilter(ex(filter)) }
    style.addLayer((set(LineLayer("boat-cog", "boat"), paint = mapOf("line-color" to "#e0201b", "line-width" to 3f)) as LineLayer)
        .only("""["==", ["get", "part"], "cog"]"""))
    style.addLayer((set(CircleLayer("boat-mark", "boat"), paint = mapOf("circle-radius" to 5.5f, "circle-color" to "#e0201b")) as CircleLayer)
        .only("""["==", ["get", "part"], "mark"]"""))
    style.addLayer((set(SymbolLayer("boat-arrow", "boat"),
        paint = mapOf("icon-opacity" to ex("""["case", ["get", "uncertain"], 0.55, 1]""")),
        layout = Free + mapOf(
            "icon-image" to ex("""["case", ["get", "stale"], "boat-arrow-stale", "boat-arrow"]"""), "icon-size" to 0.5f,
            "icon-rotate" to ex("""["get", "deg"]"""), "icon-rotation-alignment" to "map",
        )) as SymbolLayer).only("""["==", ["get", "part"], "boat"]"""))
}

/** The boat's arrow, pointing north: tip, right wing, notch, left wing, a white edge. */
private fun boatIcon(color: Int, d: Float) = icon(64, 64, d) {
    val a = poly(32f, 4f, 54f, 58f, 32f, 46f, 10f, 58f)
    drawPath(a, fill(color)); drawPath(a, stroke(White, 5f))
}

/**
 * Our boat as the map draws it: the core's GeoJSON (the state's `map_own_ship`, map_ships.rs;
 * the desktop's too): the boat, its course line, the 6-minute dot. The same text while nothing
 * changes, so the map isn't redrawn for nothing.
 */
internal fun ownShipGeoJson(state: JSONObject): String = state.optJSONObject("map_own_ship")?.toString() ?: NoFeatures

private fun worldQuad() = LatLngQuad(LatLng(85.0, -180.0), LatLng(85.0, 180.0), LatLng(-85.0, 180.0), LatLng(-85.0, -180.0))

internal const val NoFeatures = """{"type":"FeatureCollection","features":[]}"""

private fun source(style: Style, id: String) = style.getSourceAs<GeoJsonSource>(id)

internal fun showTideStations(style: Style, json: String?) {
    source(style, "tide-stations")?.setGeoJson(json ?: NoFeatures)
}

/**
 * The arrows, no closer than `spacingPx` on the screen: where several would
 * touch, the strongest current is kept, slack last.
 */
internal fun showCurrentArrows(style: Style, map: MapLibreMap, json: String?, spacingPx: Float) {
    val out = runCatching {
        val fc = JSONObject(json ?: "")
        val features = fc.optJSONArray("features") ?: JSONArray()
        fun strength(f: JSONObject): Double {
            val p = f.optJSONObject("properties") ?: return 0.0
            return if (p.optString("trend") == "slack") -1.0 else p.optDouble("kn", 0.0)
        }
        val sorted = (0 until features.length()).map { features.getJSONObject(it) }.sortedByDescending(::strength)
        val kept = JSONArray()
        val grid = HashMap<Long, MutableList<PointF>>()
        for (f in sorted) {
            val c = f.optJSONObject("geometry")?.optJSONArray("coordinates") ?: continue
            val p = map.projection.toScreenLocation(LatLng(c.getDouble(1), c.getDouble(0)))
            val gx = floor(p.x / spacingPx).toLong()
            val gy = floor(p.y / spacingPx).toLong()
            var near = false
            loop@ for (i in gx - 1..gx + 1) for (j in gy - 1..gy + 1) {
                for (q in grid[i * 1_000_003L + j] ?: continue) {
                    if (hypot(q.x - p.x, q.y - p.y) < spacingPx) { near = true; break@loop }
                }
            }
            if (near) continue
            grid.getOrPut(gx * 1_000_003L + gy) { mutableListOf() }.add(p)
            kept.put(f)
        }
        fc.put("features", kept).toString()
    }.getOrNull()
    source(style, "current-arrows")?.setGeoJson(out ?: NoFeatures)
}

/**
 * The wind's barbs or arrows (`style`: "colors", "colors_barbs" or "barbs") on the core's points.
 */
internal fun showWindBarbs(style: Style, json: String?, windStyle: String) {
    source(style, "wind-barbs")?.setGeoJson(json?.takeIf { it.isNotEmpty() } ?: NoFeatures)
    val none = ex("""["==", ["get", "b"], -1]""")
    val some = ex("""["has", "b"]""")
    (style.getLayer("wind-barbs") as? SymbolLayer)?.setFilter(if (windStyle == "colors") none else some)
    (style.getLayer("wind-arrows") as? SymbolLayer)?.setFilter(if (windStyle == "colors") some else none)
}

/**
 * The wind's speed as colors over the box the barbs are for (the desktop's
 * ChartStyles::windColors): three times the core's samples each way, blended, a band of one color
 * per step of the speed with soft edges. `info` is the state's `weather_barbs.<view>.speeds`;
 * `bytes` hundredths of a knot, two bytes little-endian each, 65535 for none. Null clears it.
 */
internal fun windColorsPicture(info: JSONObject?, bytes: ByteArray?, bandKn: Double): Bitmap? {
    val cols = info?.optInt("cols") ?: 0
    val rows = info?.optInt("rows") ?: 0
    if (info == null || bytes == null || cols <= 0 || rows <= 0 || bytes.size != cols * rows * 2 || bandKn <= 0) return null
    val none = 0xffff
    fun at(r: Int, c: Int): Int {
        val k = (r * cols + c) * 2
        return (bytes[k].toInt() and 0xff) or ((bytes[k + 1].toInt() and 0xff) shl 8)
    }
    val perBand = bandKn * 100
    val count = WindBands.size
    fun bandOf(x: Double) = minOf(count - 1, if (x < 0.6) 0 else maxOf(1, Math.round(x).toInt()))
    fun low(b: Int) = if (b == 0) -1e9 else if (b == 1) 0.6 else b - 0.5
    fun high(b: Int) = if (b >= count - 1) 1e9 else if (b == 0) 0.6 else b + 0.5
    val up = 3
    val w = cols * up
    val h = rows * up
    val field = DoubleArray(w * h)
    for (y in 0 until h) {
        val v = ((y + 0.5) / up - 0.5).coerceIn(0.0, rows - 1.0)
        val r0 = v.toInt()
        val r1 = minOf(r0 + 1, rows - 1)
        val fv = v - r0
        for (x in 0 until w) {
            val u = ((x + 0.5) / up - 0.5).coerceIn(0.0, cols - 1.0)
            val c0 = u.toInt()
            val c1 = minOf(c0 + 1, cols - 1)
            val fu = u - c0
            val q = intArrayOf(at(r0, c0), at(r0, c1), at(r1, c0), at(r1, c1))
            field[y * w + x] = if (q.any { it == none }) {
                // Next to a place with no forecast: the nearest sample.
                val b = q[(if (fv < 0.5) 0 else 2) + (if (fu < 0.5) 0 else 1)]
                if (b == none) Double.NaN else b / perBand
            } else {
                (q[0] * (1 - fu) * (1 - fv) + q[1] * fu * (1 - fv) + q[2] * (1 - fu) * fv + q[3] * fu * fv) / perBand
            }
        }
    }
    val bands = IntArray(count) { (WindAlpha shl 24) or (ti(0xFF000000.toInt() or WindBands[it], keep = true) and 0xFFFFFF) }
    fun mix(a: Int, b: Int, t: Double): Int {
        fun ch(s: Int) = (((a ushr s) and 0xff) + (((b ushr s) and 0xff) - ((a ushr s) and 0xff)) * t).roundToInt() and 0xff
        return (ch(24) shl 24) or (ch(16) shl 16) or (ch(8) shl 8) or ch(0)
    }
    fun value(x: Int, y: Int, fallback: Double): Double {
        val f = field[y.coerceIn(0, h - 1) * w + x.coerceIn(0, w - 1)]
        return if (f.isNaN()) fallback else f
    }
    fun ease(t: Double) = t * t * (3 - 2 * t)
    val pixels = IntArray(w * h)
    for (y in 0 until h) for (x in 0 until w) {
        val f = field[y * w + x]
        if (f.isNaN()) continue
        val b = bandOf(f)
        val gx = (value(x + 1, y, f) - value(x - 1, y, f)) / 2
        val gy = (value(x, y + 1, f) - value(x, y - 1, f)) / 2
        val slope = hypot(gx, gy)
        var color = bands[b]
        if (slope > 1e-9) {
            val below = (f - low(b)) / slope
            val above = (high(b) - f) / slope
            if (below < WindSoftPx && below <= above) color = mix(bands[maxOf(0, b - 1)], color, ease(0.5 + 0.5 * below / WindSoftPx))
            else if (above < WindSoftPx) color = mix(color, bands[minOf(count - 1, b + 1)], ease(0.5 - 0.5 * above / WindSoftPx))
        }
        pixels[y * w + x] = color
    }
    return Bitmap.createBitmap(pixels, w, h, Bitmap.Config.ARGB_8888)
}

/**
 * The colors' picture (windColorsPicture, worked out off the screen's thread) where its box is;
 * none clears it.
 */
internal fun showWindColors(style: Style, info: JSONObject?, bmp: Bitmap?) {
    val src = style.getSourceAs<ImageSource>("wind-colors") ?: return
    if (info == null || bmp == null) {
        src.setImage(Bitmap.createBitmap(1, 1, Bitmap.Config.ARGB_8888))
        return
    }
    val n = info.optDouble("north")
    val s = info.optDouble("south")
    val e = info.optDouble("east")
    val wst = info.optDouble("west")
    src.setCoordinates(LatLngQuad(LatLng(n, wst), LatLng(n, e), LatLng(s, e), LatLng(s, wst)))
    src.setImage(bmp)
}

/**
 * While the wind's colors show, the chart is plain: its land, water, shore
 * and names only, under the colors; the user's marks, the boat, ships and the wind over them.
 */
internal fun setChartPlain(style: Style, chartLayers: List<String>, plain: Boolean) {
    for (id in chartLayers) {
        if (id in PlainKeep) continue
        style.getLayer(id)?.setProperties(PropertyFactory.visibility(if (plain) Property.NONE else Property.VISIBLE))
    }
}

/**
 * Other ships as the map draws them: the core's GeoJSON (the state's `map_ships`,
 * map_ships.rs): each ship with what draws it, its course vector, and its ghost with the
 * timeline ahead.
 */
internal fun showShips(style: Style, json: String) {
    source(style, "ais")?.setGeoJson(json)
}

/** The boat's ghost (the state's `ghost`) while the time shown isn't now; none otherwise. */
internal fun showBoatGhost(style: Style, ghost: JSONObject?) {
    val g = ghost?.takeIf { it.has("lat") && it.has("lon") }
    source(style, "boat-ghost")?.setGeoJson(
        if (g == null) NoFeatures
        else JSONObject().put("type", "FeatureCollection").put("features", JSONArray().put(JSONObject().put("type", "Feature")
            .put("geometry", JSONObject().put("type", "Point").put("coordinates", JSONArray().put(g.optDouble("lon")).put(g.optDouble("lat"))))
            .put("properties", JSONObject().put("words", when (g.optString("phase")) {
                "waiting" -> "Waiting to leave"
                "arrived" -> "Arrived"
                else -> ""
            })))).toString()
    )
}

/**
 * The north-up box around the screen's corners: [west, south, east, north]. With the map turned
 * it reaches past the screen, to about twice its area at 45°.
 */
internal fun screenBox(map: MapLibreMap): DoubleArray {
    val b = map.projection.visibleRegion.latLngBounds
    return doubleArrayOf(b.longitudeWest, b.latitudeSouth, b.longitudeEast, b.latitudeNorth)
}

/** The box to ask for things to draw in: [screenBox], a fifth more each way so a pan shows them at once. */
internal fun drawBox(map: MapLibreMap): DoubleArray {
    val (west, south, east, north) = screenBox(map)
    val padLat = (north - south) * 0.2
    val padLon = (east - west) * 0.2
    return doubleArrayOf(west - padLon, south - padLat, east + padLon, north + padLat)
}
