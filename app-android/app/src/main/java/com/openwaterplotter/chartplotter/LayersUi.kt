package com.openwaterplotter.chartplotter

import androidx.compose.animation.animateContentSize
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.json.JSONObject
import org.maplibre.android.maps.MapLibreMap

private val Dark get() = tc(0xFF1B1F24)
private val Gray get() = tc(0xFF5B6670)
private val Orange get() = tc(0xFFEA580C)

private data class LayerRow(val key: String, val name: String, val words: String)

private val Layers = listOf(
    LayerRow("map.ais", "Ships (AIS)", "Ships and boats that send their position by AIS. The line ahead of a moving one shows where it will be in 6 minutes."),
    LayerRow("map.tides", "Tides", "United States. Zoomed in, shows tide stations; depths on the chart include the predicted tide, in purple italics, and drying areas cover and uncover."),
    LayerRow("map.currents", "Currents", "United States. Zoomed in, arrows show which way the water is running and how fast: the longer, the faster. A short arrow with a head at each end is slack, the pause between."),
)

/**
 * Layers in the Chart page's drawer: a picture and a name each, the words
 * behind the info button. (The wind isn't one: it changes the whole chart, so it has a button of
 * its own, WindChip.)
 */
@Composable
internal fun LayersSheet(settings: JSONObject, set: (String, Boolean) -> Unit, onClose: () -> Unit) {
    var info by remember { mutableStateOf(false) }
    DrawerTitle("Layers", onInfo = { info = !info }, onClose = onClose)
    Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(start = 10.dp, end = 10.dp, bottom = 14.dp)) {
        // All in a row, or two with large text.
        val across = if (stacked()) 2 else Layers.size
        for (row in Layers.chunked(across)) Row(Modifier.fillMaxWidth()) {
            for (layer in row) {
                val on = settings.settingOn(layer.key)
                PictureChoice(layer.name.substringBefore(" ("), on, { set(layer.key, !on) }, Modifier.weight(1f)) { LayerPicture(layer.key, it) }
            }
            repeat(across - row.size) { Spacer(Modifier.weight(1f)) }
        }
        if (info) for (layer in Layers) Column(Modifier.padding(horizontal = 6.dp, vertical = 8.dp)) {
            Text(layer.name, style = MaterialTheme.typography.titleMedium, color = LookInk)
            Text(layer.words, style = MaterialTheme.typography.bodyMedium, color = LookSoft)
        }
    }
}

/** What a layer looks like on the chart, on a 89 by 64 grid. */
@Composable
private fun LayerPicture(key: String, modifier: Modifier) {
    val measurer = rememberTextMeasurer()
    Canvas(modifier.aspectRatio(89f / 64f)) {
        val u = size.width / 89f
        fun at(x: Float, y: Float) = Offset(x * u, y * u)
        fun line(color: Color, width: Float, vararg p: Float) {
            for (i in 0 until p.size / 2 - 1) drawLine(color, at(p[2 * i], p[2 * i + 1]), at(p[2 * i + 2], p[2 * i + 3]), width * u, StrokeCap.Round)
        }
        drawRect(tm(0xFFCFE2F1))
        when (key) {
            "map.ais" -> rotate(40f, at(40f, 36f)) {
                line(tm(RouteBlue), 2f, 40f, 22f, 40f, 0f)
                val ship = Path().apply {
                    moveTo(40 * u, 21 * u); lineTo(49 * u, 47 * u); lineTo(31 * u, 47 * u); close()
                }
                drawPath(ship, tm(0xFFFFFFFF))
                drawPath(ship, tm(RouteBlue), style = Stroke(2.5f * u))
            }
            "map.tides" -> {
                // (Part of the picture: its size follows the picture's, not the phone's text size.)
                val style = TextStyle(tm(0xFF4A1D96), (17 * u).toSp(), FontWeight.Medium, FontStyle.Italic)
                drawText(measurer, "4.3", at(14f, 8f), style, softWrap = false, maxLines = 1)
                drawText(measurer, "6.1", at(48f, 32f), style, softWrap = false, maxLines = 1)
            }
            "map.currents" -> {
                val blue = tm(0xFF1D4F91)
                line(blue, 4f, 16f, 46f, 56f, 18f)
                line(blue, 4f, 44f, 17f, 56f, 18f, 54f, 30f)
                line(blue, 3f, 46f, 54f, 66f, 40f)
                line(blue, 3f, 58f, 39f, 66f, 40f, 65f, 48f)
            }
        }
    }
}

/** What the purple numbers are (FR-ENV-004): the tide in them, and whose it is. */
@Composable
internal fun TideMessage(chartTide: JSONObject, units: Units, onClose: () -> Unit) {
    val h = chartTide.optDouble("height_m")
    DrawerRow(
        "Tide " + (if (h >= 0) "+" else "") + units.height(h) + " in purple depths",
        sub = chartTide.optString("station") + " · " + units.clock(chartTide.optDouble("at")),
        icon = { RowIcon(AppIcons.Tide, tc(0xFF6B46A8)) },
    ) { DrawerIcon(AppIcons.Close, "Dismiss", onClose) }
}

/**
 * While the time isn't now: a soft tint and hazy edges on the chart, like a flashback in a film,
 * so it can't be taken for the present.
 */
@Composable
internal fun TimeHaze() {
    val haze = tm(0xB3C9A227)
    val clear = tm(0x00C9A227)
    Box(Modifier.fillMaxSize().background(tm(0x14C9A227))) {
        val edge: Dp = 56.dp
        Box(Modifier.fillMaxWidth().height(edge).background(Brush.verticalGradient(listOf(haze, clear))))
        Box(Modifier.fillMaxWidth().height(edge).align(Alignment.BottomCenter).background(Brush.verticalGradient(listOf(clear, haze))))
        Box(Modifier.fillMaxHeight().width(edge).background(Brush.horizontalGradient(listOf(haze, clear))))
        Box(Modifier.fillMaxHeight().width(edge).align(Alignment.CenterEnd).background(Brush.horizontalGradient(listOf(clear, haze))))
    }
}

/** How the wind is drawn, on every chart: "colors" (with arrows), "colors_barbs" or "barbs". */
internal fun windStyleOf(settings: JSONObject) =
    settings.settingText("map.wind_style").let { if (it == "off" || it.isEmpty()) "colors" else it }

/**
 * Whether the Chart page shows the wind. (Two settings from when it was a layer that could be
 * hidden; only the first changes now: the settings fold the second into it.)
 */
internal fun windShown(settings: JSONObject) = settings.settingOn("map.wind") && settings.settingOn("map.wind_drawn")

/** The wind's colors and the speeds they stand for: a box for each band, every other labelled. */
@Composable
private fun WindScale(units: Units, box: Dp) {
    // The numbers stand under their boxes, so they can't outgrow them.
    val size = with(LocalDensity.current) { minOf(12.sp.toDp(), box * 1.1f).toSp() }
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Column {
            Row(Modifier.clip(RoundedCornerShape(4.dp))) {
                for (c in WindBands) Box(Modifier.size(width = box, height = 14.dp).background(windColor(c)))
            }
            Row {
                for (i in WindBands.indices step 2) {
                    Text("${i * units.windBandStep}", Modifier.width(box * 2), fontSize = size, lineHeight = size * 1.33f, color = LookInk, maxLines = 1, softWrap = false)
                }
            }
        }
        Text(units.speedSymbol, style = MaterialTheme.typography.bodyMedium, color = LookSoft, maxLines = 1, softWrap = false)
    }
}

/**
 * The wind's button, at the bottom left of a chart: a tap shows the wind and opens it into the
 * wind's colors. A tap on those opens its sheet; on their arrow, hides the wind and folds it back
 * into the button (one tap each way). The busy mark takes the
 * arrow's place, which still hides the wind, so the pill doesn't change size. An amber edge: a
 * newer forecast than the one shown is out. `drawn`: whether this chart shows the wind.
 */
@Composable
internal fun WindChip(
    drawn: Boolean, settings: JSONObject, weather: JSONObject, units: Units, updating: Boolean,
    onDrawn: (Boolean) -> Unit, onOpen: () -> Unit, modifier: Modifier = Modifier,
) {
    val stale = drawn && weather.optBoolean("newer_likely") && weather.optJSONArray("downloading") == null
    val shape = RoundedCornerShape(24.dp)
    Box(modifier) {
        // One shape, so it slides between the two.
        Row(
            Modifier.shadow(4.dp, shape).clip(shape).background(LookCard)
                .then(if (stale) Modifier.border(2.dp, tc(0xFFB7791F), shape) else Modifier)
                .animateContentSize().heightIn(min = RoundSize),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (!drawn) Box(Modifier.size(RoundSize), contentAlignment = Alignment.Center) { RowIcon(AppIcons.Wind, LookInk) }
            else {
                Row(
                    Modifier.weight(1f, fill = false).clickable(onClickLabel = "Wind settings", role = Role.Button, onClick = onOpen)
                        .heightIn(min = RoundSize).padding(start = 16.dp, top = 5.dp, bottom = 5.dp),
                    verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    if (windStyleOf(settings) != "barbs") WindScale(units, 15.dp)
                    else {
                        RowIcon(AppIcons.Wind, LookInk)
                        Text("Wind", style = MaterialTheme.typography.labelLarge, color = LookInk)
                    }
                }
                TouchArea({ onDrawn(false) }, Modifier.size(width = TouchSize, height = RoundSize), "Hide the wind") { press ->
                    Box(Modifier.size(40.dp).clip(CircleShape).then(press), contentAlignment = Alignment.Center) {
                        if (updating) CircularProgressIndicator(Modifier.size(18.dp), color = tc(0xFF8A5A12), strokeWidth = 2.5.dp)
                        else RowIcon(AppIcons.Back, LookSoft)
                    }
                }
            }
        }
        // The round button's touch area reaches past what's drawn, as the chart's other buttons'.
        if (!drawn) TouchArea({ onDrawn(true) }, Modifier.matchParentSize().requiredSize(TouchSize), "Show the wind") {}
    }
}

/**
 * What to say about the forecast without being asked, as a message, while the wind shows: it's
 * downloading, there's none here, or a newer one is out. All well: nothing.
 */
internal fun windMessage(settings: JSONObject, weather: JSONObject, units: Units, timeOffset: Double): String? {
    if (!windShown(settings)) return null
    val well = weather.optJSONArray("downloading") == null && !weather.optBoolean("newer_likely") &&
        weather.opt("shown_made_unix") is Number
    return if (well) null else windStatus(weather, units, timeOffset)
}

/** The forecast for what `m` shows, or a newer one: the wind sheet's "Check for newer". */
internal fun windDownload(m: MapLibreMap): JSONObject {
    val b = m.projection.visibleRegion.latLngBounds
    return JSONObject().put("cmd", "weather_download").put("west", b.longitudeWest).put("south", b.latitudeSouth)
        .put("east", b.longitudeEast).put("north", b.latitudeNorth)
}

/**
 * The wind's sheet in the drawer, while the wind shows: what the colors mean, how the wind is drawn
 * (pictures), which forecast, and how old it is. How and which are every chart's.
 */
@Composable
internal fun WindSheet(
    settings: JSONObject,
    weather: JSONObject,
    units: Units,
    timeOffset: Double,
    setLayer: (String, Any) -> Unit,
    onDownload: () -> Unit,
    onCancel: () -> Unit,
    onClose: () -> Unit,
) {
    var info by remember { mutableStateOf(false) }
    val style = windStyleOf(settings)
    val model = if (settings.settingText("map.wind_model") == "gfs") "gfs" else "hrrr"
    val downloading = weather.optJSONArray("downloading")
    DrawerTitle("Wind", onInfo = { info = !info }, onClose = onClose)
    Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState())) {
        if (info) SheetWords("A forecast from NOAA. It downloads by itself for the area on the screen when there's internet.")
        Box(Modifier.padding(start = 16.dp, end = 16.dp, bottom = 4.dp)) { WindScale(units, 24.dp) }
        Row(Modifier.fillMaxWidth().padding(horizontal = 10.dp, vertical = 4.dp).selectableGroup()) {
            for ((id, name) in listOf("colors" to "Arrows", "colors_barbs" to "Color barbs", "barbs" to "Barbs")) {
                PictureChoice(name, style == id, { setLayer("map.wind_style", id) }, Modifier.weight(1f), Role.RadioButton) { WindPicture(id, it) }
            }
        }
        DrawerLine()
        Column(Modifier.padding(horizontal = 6.dp).selectableGroup()) {
            for ((id, name, words) in listOf(
                Triple("hrrr", "HRRR (Recommended)", "United States, detailed, 2 days; then GFS"),
                Triple("gfs", "GFS", "Worldwide, 5 days"),
            )) Choice(name, words, model == id) { setLayer("map.wind_model", id) }
        }
        DrawerLine()
        SheetWords(windStatus(weather, units, timeOffset))
        if (downloading != null) {
            val part = weather.optJSONArray("downloading_part")
            val p0 = part?.optDouble(0, 1.0) ?: 1.0
            val p1 = part?.optDouble(1, 1.0) ?: 1.0
            val within = if (downloading.optDouble(1) > 0) downloading.optDouble(0) / downloading.optDouble(1) else 0.0
            val progress = ((p0 - 1 + within) / maxOf(1.0, p1)).coerceIn(0.0, 1.0)
            Box(Modifier.padding(horizontal = 16.dp).fillMaxWidth().height(6.dp).background(tc(0xFFE3E8EC), RoundedCornerShape(3.dp))) {
                Box(Modifier.fillMaxWidth(progress.toFloat()).fillMaxHeight().background(tc(0xFF2563EB), RoundedCornerShape(3.dp)))
            }
        }
        weather.optString("error").takeIf { !weather.isNull("error") && it.isNotEmpty() && downloading == null }?.let { SheetWords(it, color = LookRed) }
        DrawerButton(
            if (downloading != null) "Stop downloading" else "Check for newer", ButtonLook.Tonal,
            { if (downloading != null) onCancel() else onDownload() }, Modifier.padding(start = 16.dp, bottom = 8.dp),
        )
    }
}

/** How the wind is drawn, on a 112 by 72 grid. */
@Composable
internal fun WindPicture(style: String, modifier: Modifier) {
    Canvas(modifier.aspectRatio(112f / 72f)) {
        val u = size.width / 112f
        fun line(vararg p: Float) {
            for (i in 0 until p.size / 2 - 1) {
                drawLine(tm(0xFF141A21), Offset(p[2 * i] * u, p[2 * i + 1] * u), Offset(p[2 * i + 2] * u, p[2 * i + 3] * u), 2.5f * u, StrokeCap.Round)
            }
        }
        if (style == "barbs") drawRect(tm(0xFFCFE2F1)) else {
            drawRect(tm(0xFFFFFFFF))
            drawRect(windColor(WindBands[2]).copy(alpha = 0.6f))
            drawPath(Path().apply { moveTo(0f, 0f); lineTo(60 * u, 0f); lineTo(36 * u, size.height); lineTo(0f, size.height); close() }, windColor(WindBands[1]).copy(alpha = 0.6f))
        }
        if (style == "colors") for (x in listOf(0f, 44f)) {
            line(22f + x, 50f, 42f + x, 28f)
            line(33f + x, 27f, 42f + x, 28f, 41f + x, 37f)
        } else for (x in listOf(0f, 44f)) {
            line(20f + x, 52f, 44f + x, 24f, 36f + x, 17f)
            line(39f + x, 30f, 34f + x, 26f)
        }
    }
}

@Composable
private fun Choice(name: String, words: String, chosen: Boolean, onClick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().selectable(chosen, role = Role.RadioButton, onClick = onClick).heightIn(min = 56.dp).padding(horizontal = 10.dp, vertical = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(
            Modifier.size(22.dp).border(2.dp, if (chosen) Orange else Gray, CircleShape),
            contentAlignment = Alignment.Center,
        ) { if (chosen) Box(Modifier.size(12.dp).background(Orange, CircleShape)) }
        Column(Modifier.padding(start = 12.dp)) {
            Text(name, style = MaterialTheme.typography.titleMedium, color = LookInk)
            Text(words, style = MaterialTheme.typography.bodyMedium, color = LookSoft)
        }
    }
}

/**
 * What's going on with the forecast (the desktop's windStatusText): downloading, how old the one
 * shown is and when the next is due, or why there's none.
 */
private fun windStatus(w: JSONObject, units: Units, timeOffset: Double): String {
    val f = w.optJSONObject("forecast")
    val offline = w.optBoolean("offline")
    val made = (w.opt("shown_made_unix") as? Number)?.toDouble()
    val d = w.optJSONArray("downloading")
    val now = System.currentTimeMillis() / 1000.0
    fun nextDue(madeUnix: Double): String {
        val s = maxOf(0.0, madeUnix + 11 * 3600 - now)
        if (s < 3600) {
            val m = maxOf(1, Math.round(s / 60).toInt())
            return "in about $m " + if (m == 1) "minute" else "minutes"
        }
        return "in about " + "%.1f".format(java.util.Locale.US, s / 3600) + " hours"
    }
    if (d != null) {
        val model = w.optString("downloading_model").takeIf { !w.isNull("downloading_model") } ?: ""
        val part = w.optJSONArray("downloading_part")
        val which = if (part != null && part.optInt(1) > 1) " (${part.optInt(0)} of ${part.optInt(1)})" else ""
        return if (d.optDouble(1) > 0) "Downloading the wind forecast: ${model.ifEmpty { "NOAA" }}$which…"
            else "Looking for a newer ${if (model.isNotEmpty()) "$model " else ""}forecast$which…"
    }
    val needsWifi = w.optBoolean("needs_wifi")
    if (made == null) {
        if (f != null && now + timeOffset > f.optDouble("last_unix") + 5400) return "The forecast ends ${units.dayAndTime(f.optDouble("last_unix"))}."
        if (needsWifi) return "No forecast here. It's waiting for Wi-Fi."
        if (w.optBoolean("busy")) return "No forecast here. NOAA asked the app to wait; it tries again in an hour."
        return if (offline) "No forecast here. It downloads when there's internet." else "No forecast here yet."
    }
    val models = w.optJSONArray("shown_models")
    val shown = (0 until (models?.length() ?: 0)).joinToString(" + ") { models!!.optString(it) }.ifEmpty { "NOAA" }
    if (!w.optBoolean("newer_likely")) return "Latest forecast ($shown, ${units.pastTime(made)}). Next one due ${nextDue(made)}."
    val behind = "Forecast from ${units.pastTime(made)} ($shown). A newer one is out"
    if (needsWifi) return "$behind, waiting for Wi-Fi."
    if (offline) return "$behind, but there's no internet to get it."
    if (w.optBoolean("busy")) return "$behind; NOAA asked the app to wait an hour."
    return "$behind."
}
