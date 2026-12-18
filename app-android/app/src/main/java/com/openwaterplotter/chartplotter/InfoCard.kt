package com.openwaterplotter.chartplotter

import android.graphics.BitmapFactory
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.foundation.text.InlineTextContent
import androidx.compose.foundation.text.appendInlineContent
import androidx.compose.ui.text.Placeholder
import androidx.compose.ui.text.PlaceholderVerticalAlign
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.util.Locale
import kotlin.math.abs
import kotlin.math.sin

// The info card for a tapped spot, as the desktop's: the position, what can be done there, the
// tide, the wind, and what's charted there (explain_at), each with its symbol.

private val Ink get() = tc(0xFF1B1F24)
private val Mid get() = tc(0xFF3D4650)
private val Soft get() = tc(0xFF5B6670)

private fun JSONObject.text(key: String): String? = optString(key).takeIf { !isNull(key) && it.isNotEmpty() }
private fun JSONArray?.strings(): List<String> = if (this == null) emptyList() else (0 until length()).map { optString(it) }

/**
 * What the tide's box needs besides the core's answer: whether its diagram is open, and what its
 * taps do. `onScrub` (null: there's no timeline to come back to now with) moves the time shown.
 */
internal class TideActions(
    val open: Boolean,
    val onOpen: (Boolean) -> Unit,
    val onStation: (String) -> Unit,
    val offset: Double,
    val onScrub: ((Double) -> Unit)?,
)

@Composable
internal fun TapCard(
    explain: JSONObject?,
    tide: JSONObject?,
    tideActions: TideActions,
    chartset: String?,
    units: Units,
    small: Boolean,
    onClose: () -> Unit,
    top: @Composable () -> Unit,
    wind: (@Composable () -> Unit)?,
    // At the end of the card, after what's charted (the suggested route's buttons).
    bottom: (@Composable () -> Unit)? = null,
    actions: @Composable () -> Unit,
) {
    val pad: Dp = if (small) 16.dp else 14.dp
    Column(Modifier.fillMaxWidth()) {
        Row(
            Modifier.fillMaxWidth().padding(start = pad, end = 4.dp, top = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(explain?.optString("position") ?: "", Modifier.weight(1f), fontSize = 14.sp, color = Soft)
            IconButton(onClick = onClose, modifier = Modifier.size(48.dp)) {
                Icon(AppIcons.Close, contentDescription = "Close", tint = Ink)
            }
        }
        Column(
            Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(start = pad, end = pad, bottom = pad),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            actions()
            top()
            if (explain == null) {
                Text("Looking…", fontSize = 15.sp, color = Soft)
                bottom?.invoke()
                return@Column
            }
            explain.text("note")?.let { Text(it, fontSize = 16.sp, color = Ink) }
            val station = tide?.optJSONArray("stations").objects().firstOrNull { it.optString("id") == tide?.optString("chosen") }
            if (tide != null && station != null) TideBox(tide, station, tideActions, units)
            wind?.invoke()
            val entries = explain.optJSONArray("entries").objects()
            if (entries.isEmpty() && explain.isNull("note") && station == null) {
                Text("Nothing charted here.", fontSize = 16.sp, color = Soft)
            }
            for (e in entries) EntryRow(e, tide, chartset)
            bottom?.invoke()
        }
    }
}

// ---- What's charted there ----

/** One charted object: its symbol, or a sample of how it's drawn, beside its words. */
@Composable
private fun EntryRow(e: JSONObject, tide: JSONObject?, chartset: String?) {
    Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        EntryMark(e, chartset)
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
            val title = e.optString("title")
            val warning = e.optBoolean("warning")
            Text(title, fontSize = 17.sp, fontWeight = FontWeight.Bold, color = if (warning) tc(0xFFB42318) else Ink)
            e.text("name")?.let { Text("“$it”", fontSize = 15.sp, color = Ink) }
            val lines = e.optJSONArray("lines").strings()
            val callout = e.optJSONArray("callout").strings()
            // A bridge's clearance and mast check, boxed where they're seen first; under the
            // clearance, what it is with the tide (FR-ENV-001). A line or pipe gets the box for
            // that alone.
            val said = (callout + lines).joinToString(" ")
            val clearances = tide?.optJSONArray("clearances").objects()
                .filter { it.optString("what") == title && it.optString("charted") in said }.map { it.optString("text") }
            val boxed = callout.take(1) + clearances + callout.drop(1)
            if (boxed.isNotEmpty()) {
                val shape = RoundedCornerShape(6.dp)
                Column(
                    Modifier.fillMaxWidth().background(if (warning) tc(0xFFFDECEA) else tc(0xFFE8F1FB), shape)
                        .border(1.dp, if (warning) tc(0xFFB42318) else tc(0xFF2B6CB0), shape).padding(8.dp),
                    verticalArrangement = Arrangement.spacedBy(3.dp),
                ) {
                    boxed.forEachIndexed { i, line ->
                        Text(line, fontSize = if (i == 0) 17.sp else 15.sp, fontWeight = if (i == 0) FontWeight.Bold else null, color = Ink)
                    }
                }
            }
            // A danger's depth with the tide, after the charted one (FR-ENV-001).
            val dangers = tide?.optJSONArray("dangers").objects()
                .filter { d -> d.optString("what") == title && lines.any { d.optString("charted") in it } }
            val after = dangers.firstOrNull()?.let { d -> lines.indexOfFirst { d.optString("charted") in it } } ?: -1
            lines.forEachIndexed { i, line ->
                Text(line, fontSize = 14.sp, color = Mid, lineHeight = 20.sp)
                if (i == after) for (d in dangers) Text(d.optString("text"), fontSize = 14.sp, color = Mid, lineHeight = 20.sp)
            }
        }
    }
}

/**
 * A chart set's symbols in one palette: one picture, and where each is in it. Read once, off the
 * screen's thread; only the last one used is kept (a new chart set or palette replaces it).
 */
private object SymbolSheets {
    class Sheet(val index: JSONObject, val picture: ImageBitmap)

    private var key = ""
    private var sheet: Sheet? = null

    @Synchronized
    fun get(base: String): Sheet? {
        if (base != key) {
            sheet = runCatching {
                Sheet(JSONObject(File("$base.json").readText()), BitmapFactory.decodeFile("$base.png")!!.asImageBitmap())
            }.getOrNull()
            key = base
        }
        return sheet
    }
}

/**
 * The object's symbol as on the chart; where there's none, a sample of how it's drawn: a
 * boundary's color and dashes, a bridge's gray.
 */
@Composable
private fun EntryMark(e: JSONObject, chartset: String?) {
    val context = LocalContext.current
    val palette = Theme.palette
    val icon = e.text("icon")
    // enc::compile::sprite_name: "<chart set>-sprite-<palette>", then "@2x": two pixels to a dp.
    val sheet by produceState<SymbolSheets.Sheet?>(null, chartset, palette, icon != null) {
        value = if (chartset == null || icon == null) null else withContext(Dispatchers.IO) {
            context.getExternalFilesDir(null)?.let { SymbolSheets.get(File(it, "charts/$chartset-sprite-$palette@2x").path) }
        }
    }
    val spot = icon?.let { sheet?.index?.optJSONObject(it) }
    val swatch = e.optJSONObject("swatch")
    // In dark mode, on a patch of the chart's water: its symbols are drawn for a light chart (a
    // wreck's black lines wouldn't show on a dark card).
    val patch = if (Theme.ui == palette) Modifier else Modifier.background(tm(0xFFCFE2F1), RoundedCornerShape(8.dp))
    Canvas(Modifier.size(44.dp).then(if (spot != null || swatch != null) patch else Modifier)) {
        // The sample of how it's drawn, and over it its symbol (an area's "!" or anchor, as on the map).
        if (swatch != null) drawSwatch(swatch)
        val picture = sheet?.picture
        if (spot != null && picture != null) {
            val w = spot.optInt("width")
            val h = spot.optInt("height")
            if (w <= 0 || h <= 0) return@Canvas
            // Its size on the chart, or as big as fits.
            val scale = minOf(density / 2f, size.width / w, size.height / h)
            val shown = IntSize((w * scale).toInt(), (h * scale).toInt())
            drawImage(
                picture, IntOffset(spot.optInt("x"), spot.optInt("y")), IntSize(w, h),
                IntOffset(((size.width - shown.width) / 2).toInt(), ((size.height - shown.height) / 2).toInt()), shown,
            )
        }
    }
}

/** The core sends the day's colors; Theme turns them for dusk and night. */
private fun dayColor(hex: String, opacity: Double): Color =
    runCatching { Color(android.graphics.Color.parseColor(Theme.hex(hex))) }.getOrDefault(Color.Gray).copy(alpha = opacity.coerceIn(0.0, 1.0).toFloat())

private fun androidx.compose.ui.graphics.drawscope.DrawScope.drawSwatch(s: JSONObject) {
    val left = 5.dp.toPx()
    val right = size.width - left
    val top = 11.dp.toPx()
    val bottom = size.height - top
    val width = maxOf(1.5, s.optDouble("width", 1.0)).toFloat() * density
    s.text("fill")?.let { drawRect(dayColor(it, s.optDouble("fill_opacity", 1.0)), Offset(left, top), Size(right - left, bottom - top)) }
    val color = dayColor(s.text("line") ?: return, s.optDouble("opacity", 1.0))
    // MapLibre's dashes are in line widths; Android's come in pairs.
    val dash = s.optJSONArray("dash").let { d -> (0 until (d?.length() ?: 0)).map { d!!.optDouble(it).toFloat() * width } }
    val stroke = Stroke(width, pathEffect = (if (dash.size % 2 == 0) dash else dash + dash).takeIf { it.isNotEmpty() }
        ?.let { PathEffect.dashPathEffect(it.toFloatArray()) })
    val path = Path()
    when {
        s.optBoolean("wave") -> for (i in 0..40) {
            val x = left + (right - left) * i / 40
            val y = center.y + 4.dp.toPx() * sin(i / 40f * 2 * Math.PI.toFloat() * 2.5f)
            if (i == 0) path.moveTo(x, y) else path.lineTo(x, y)
        }
        s.optString("shape") == "line" -> { path.moveTo(left, center.y); path.lineTo(right, center.y) }
        else -> {
            val half = width / 2
            path.moveTo(left + half, top + half); path.lineTo(right - half, top + half)
            path.lineTo(right - half, bottom - half); path.lineTo(left + half, bottom - half); path.close()
        }
    }
    drawPath(path, color, style = stroke)
}

// ---- The tide ----

/**
 * Tide here (FR-ENV-001), as the desktop's box: the charted depth with the tide first, then the
 * station, the height now and which way it's going, and the next high or low. A tap opens the
 * day's curve and the other stations nearby.
 */
@Composable
private fun TideBox(tide: JSONObject, station: JSONObject, actions: TideActions, units: Units) {
    val shape = RoundedCornerShape(10.dp)
    Column(Modifier.fillMaxWidth().clip(shape).background(tc(0xFFE8F1FB))) {
        Row(
            Modifier.fillMaxWidth()
                .clickable(onClickLabel = if (actions.open) "Hide the tide diagram" else "Show the tide diagram", role = Role.Button) { actions.onOpen(!actions.open) }
                .padding(12.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                val readings = tide.optJSONArray("readings").strings()
                for (r in readings) Text(r, fontSize = 17.sp, fontWeight = FontWeight.Bold, color = Ink, lineHeight = 22.sp)
                // With the station's map symbol, the "T" (MapLayers' tide-stations layers), as the
                // chart doesn't name it. In the text, so a long name wraps under it as text does.
                Text(
                    buildAnnotatedString {
                        appendInlineContent("t", "T")
                        append(" Tide station: ${station.optString("name")}, ${units.distance(station.optDouble("distance_m"))}")
                    },
                    fontSize = 14.sp, color = Ink,
                    inlineContent = mapOf("t" to InlineTextContent(Placeholder(18.sp, 18.sp, PlaceholderVerticalAlign.TextCenter)) {
                        Box(
                            Modifier.fillMaxSize().background(tcIn(0xFF0B6FA4, Theme.palette, keep = true), CircleShape)
                                .border(1.5.dp, tcIn(0xFFFFFFFF, Theme.palette, keep = true), CircleShape),
                            contentAlignment = Alignment.Center,
                        ) { Text("T", fontSize = 11.sp, color = tcIn(0xFFFFFFFF, Theme.palette, keep = true), lineHeight = 11.sp) }
                    }),
                )
                val next = tide.optJSONObject("next")
                val height = if (tide.isNull("height_m")) "—" else units.height(tide.optDouble("height_m")) +
                    (next?.let { if (it.optBoolean("high")) ", rising" else ", falling" } ?: "")
                // The headline on a station's own tap; else under the figures.
                val lead = readings.isEmpty()
                Text(height, fontSize = if (lead) 17.sp else 14.sp, fontWeight = if (lead) FontWeight.Bold else null, color = Ink)
                next?.let {
                    Text(
                        (if (it.optBoolean("high")) "High " else "Low ") + units.height(it.optDouble("height_m")) +
                            " at " + units.dayAndTime(it.optDouble("unix")),
                        fontSize = 14.sp, color = Mid,
                    )
                }
            }
            Icon(if (actions.open) AppIcons.Up else AppIcons.Down, contentDescription = null, Modifier.size(24.dp), tint = Soft)
        }
        if (actions.open) Column(Modifier.padding(start = 12.dp, end = 12.dp, bottom = 12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            TideGraph(tide, units, actions)
            Text(
                "Heights above chart datum (the chart's depths are measured from it). A prediction: wind and pressure move the real tide." +
                    (tide.text("follows")?.let { " Worked out from $it." } ?: ""),
                fontSize = 13.sp, color = Mid,
            )
            // Nearest first and always in that order, the one in use selected, so a button stays
            // where it is when another is chosen. Only one: nothing to choose.
            val stations = tide.optJSONArray("stations").objects()
            if (stations.size > 1) for (s in stations) {
                val inUse = s.optString("id") == tide.optString("chosen")
                val edge = RoundedCornerShape(8.dp)
                Box(
                    Modifier.fillMaxWidth().clip(edge).background(if (inUse) tc(0xFF1E2A33) else Color.Transparent)
                        .border(1.dp, if (inUse) tc(0xFF1E2A33) else tc(0xFF8C96A0), edge)
                        .selectable(inUse, role = Role.RadioButton) { actions.onStation(s.optString("id")) }
                        .heightIn(min = TouchSize).padding(horizontal = 12.dp, vertical = 8.dp),
                    contentAlignment = Alignment.CenterStart,
                ) {
                    Text(
                        s.optString("name") + ", " + units.distance(s.optDouble("distance_m")),
                        fontSize = 15.sp, color = if (inUse) tc(0xFFFFFFFF) else Ink,
                    )
                }
            }
        }
    }
}

/**
 * The tide around the time shown, as the desktop's TideGraph: a day's width of
 * the curve under a red line in its middle, labelled with that time. Dragged sideways, the curve
 * moves under the line, and so does the time shown everywhere. Each high and low has its height
 * and time; the zero line shows when it's in view (a very low tide goes below chart datum).
 */
@Composable
private fun TideGraph(tide: JSONObject, units: Units, actions: TideActions) {
    val measurer = rememberTextMeasurer()
    val scrub by rememberUpdatedState(actions.onScrub)
    val now by rememberUpdatedState(actions.offset)
    // Its labels follow the phone's text size, up to half as big again (they'd crowd each other),
    // and the diagram grows with them.
    val grow = with(LocalDensity.current) { (12.sp.toDp() / 12.dp).coerceIn(0.85f, 1.5f) }
    // The time shown: live, ahead of the answer that follows it.
    val centre = System.currentTimeMillis() / 1000.0 + actions.offset
    Canvas(
        Modifier.fillMaxWidth().height(170.dp * grow).clipToBounds().pointerInput(actions.onScrub != null) {
            if (scrub == null) return@pointerInput
            var raw = 0.0
            // The curve follows the finger: right is earlier.
            detectHorizontalDragGestures(onDragStart = { raw = now }) { change, dx ->
                change.consume()
                raw = (raw - dx / size.width * 86400).coerceIn(0.0, 365 * 86400.0)
                scrub?.invoke(raw)
            }
        }
    ) {
        val list = tide.optJSONArray("curve")
        val n = list?.length() ?: 0
        if (n < 2) return@Canvas
        val pts = (0 until n).map { i -> list!!.getJSONArray(i).let { it.getDouble(0) to it.getDouble(1) } }
        val low = pts.minOf { it.second }
        val high = pts.maxOf { it.second }
        val u = density * grow
        val w = size.width
        val h = size.height
        // Room for the time at the top, a label above the highs and below the lows, the hours.
        val top = 50 * u
        val bottom = h - 50 * u
        val span = maxOf(high - low, 0.1)
        fun x(t: Double) = (w / 2 + (t - centre) / 86400 * w).toFloat()
        fun y(m: Double) = (bottom - (m - low) / span * (bottom - top)).toFloat()
        fun style(color: Color, bold: Boolean = false, dp: Float = 12f) =
            TextStyle(color = color, fontSize = (dp * u).toSp(), fontWeight = if (bold) FontWeight.Bold else null)
        // Centered on a point, standing on it, and kept on the diagram.
        fun label(s: String, cx: Float, base: Float, st: TextStyle) {
            val m = measurer.measure(s, st, softWrap = false, maxLines = 1)
            drawText(m, topLeft = Offset((cx - m.size.width / 2f).coerceIn(0f, maxOf(0f, w - m.size.width)), base - m.firstBaseline))
        }

        drawPath(Path().apply {
            moveTo(x(pts.first().first), h - 18 * u)
            for ((t, m) in pts) lineTo(x(t), y(m))
            lineTo(x(pts.last().first), h - 18 * u)
            close()
        }, tc(0xFFBCD7EF))
        drawPath(
            Path().apply { pts.forEachIndexed { i, (t, m) -> if (i == 0) moveTo(x(t), y(m)) else lineTo(x(t), y(m)) } },
            tc(0xFF1F5F99), style = Stroke(2 * u),
        )
        if (low < 0 && high > 0) drawLine(
            Soft, Offset(0f, y(0.0)), Offset(w, y(0.0)), density, pathEffect = PathEffect.dashPathEffect(floatArrayOf(3 * u, 3 * u)),
        )

        // The hours, by the clock, every six; midnight says the day. From the start of the day the
        // diagram starts in, so up to two days of them.
        val zone = ZoneId.systemDefault()
        val start = Instant.ofEpochSecond((centre - 43200).toLong()).atZone(zone).toLocalDate().atStartOfDay()
        for (k in 0..8) {
            val at = start.plusHours(6L * k).atZone(zone)
            val px = x(at.toEpochSecond().toDouble())
            if (px < 16 * u || px > w - 16 * u) continue
            label(
                if (at.hour == 0) at.format(DateTimeFormatter.ofPattern("EEE", Locale.US)) else units.hourMark(at.toEpochSecond().toDouble()),
                px, h - 4 * u, style(Soft),
            )
        }

        // Each high above the curve and each low below it; where two crowd (a nearly flat tide),
        // the first only.
        val last = mutableMapOf(true to -1e6f, false to -1e6f)
        for (turn in tide.optJSONArray("turns").objects()) {
            val isHigh = turn.optBoolean("high")
            val px = x(turn.optDouble("unix"))
            if (px < -20 * u || px > w + 20 * u || px - last.getValue(isHigh) < 56 * u) continue
            last[isHigh] = px
            val py = y(turn.optDouble("height_m"))
            label(units.height(turn.optDouble("height_m")), px, if (isHigh) py - 19 * u else py + 16 * u, style(Ink, bold = true))
            label(units.clock(turn.optDouble("unix")), px, if (isHigh) py - 6 * u else py + 30 * u, style(Soft))
        }

        // The time shown: the line, the dot on the curve, and what time that is.
        val red = tk(0xFFE0201B)
        drawLine(red, Offset(w / 2, 16 * u), Offset(w / 2, h - 18 * u), 1.5f * u)
        val i = pts.indexOfFirst { it.first >= centre }
        if (i > 0) {
            val (ta, a) = pts[i - 1]
            val (tb, b) = pts[i]
            val m = if (abs(tb - ta) < 1e-6) a else a + (b - a) * (centre - ta) / (tb - ta)
            drawCircle(red, 5 * u, Offset(w / 2, y(m)))
        }
        label(units.dayAndTime(centre), w / 2, 12 * u, style(red, bold = true, dp = 13f))
    }
}
