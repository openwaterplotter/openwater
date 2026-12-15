package com.openwaterplotter.chartplotter

import androidx.compose.ui.semantics.Role
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.json.JSONObject
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

// The engine and battery tiles (docs/10 §10.12), as the
// desktop's EngineTile.qml, BatteryTile.qml and EngineArt.js: one engine or generator, a row for
// each part chosen at setup (its label, a bar with the normal zone green and the danger zone red,
// the value, red in danger); and one battery bank, its voltage large, its charge as a ring or rows,
// its current: charging or how long the charge lasts. Marks, never alarms. Values in SI.

private val Ink get() = tc(0xFF1B1F24)
private val Soft get() = tc(0xFF5B6670)
private val Dark get() = tc(0xFF1E2A33)

private const val C0 = 273.15
private const val BAR = 100000.0
private const val LITRE_H = 0.001 / 3600

/**
 * An engine's part: the path under propulsion.<id>, its short label, its scale (none: text
 * only), its normal and danger zones, and whether danger only counts while the engine runs (a
 * stopped engine has no oil pressure). The usual figures for a small diesel; the red line of the
 * revolutions is asked at setup.
 */
internal class EnginePart(
    val id: String, val label: String, val lo: Double? = null, val hi: Double? = null,
    val normal: Pair<Double, Double>? = null, val danger: Pair<Double, Double>? = null,
    val redline: Boolean = false, val whileRunning: Boolean = false,
)

internal object Engines {
    val PARTS = listOf(
        EnginePart("revolutions", "RPM", lo = 0.0, redline = true),
        EnginePart("temperature", "Temp", C0 + 40, C0 + 120, C0 + 70 to C0 + 95, C0 + 103 to C0 + 120),
        EnginePart("oilPressure", "Oil", 0.0, 7 * BAR, 2 * BAR to 5 * BAR, 0.0 to 1 * BAR, whileRunning = true),
        EnginePart("alternatorVoltage", "Alternator", 10.0, 16.0, 13.5 to 14.8, 10.0 to 13.0, whileRunning = true),
        EnginePart("engineLoad", "Load", 0.0, 1.0, danger = 0.9 to 1.0),
        EnginePart("fuel.rate", "Fuel", 0.0, 30 * LITRE_H),
        EnginePart("oilTemperature", "Oil temp", C0 + 40, C0 + 150, C0 + 80 to C0 + 120, C0 + 130 to C0 + 150),
        EnginePart("exhaustTemperature", "Exhaust", C0, C0 + 700, danger = C0 + 550 to C0 + 700),
        EnginePart("runTime", "Hours"),
        EnginePart("transmission.gear", "Gear"),
    )
    /** What a new engine tile shows (the mockup's three). */
    val DEFAULT_PARTS = listOf("revolutions", "temperature", "oilPressure")
    fun part(id: String) = PARTS.firstOrNull { it.id == id }
    /**
     * The red line a tile starts with: a generator's runs at 1800 rpm (60 Hz), an engine's about 3600.
     */
    fun defaultRedline(id: String) = if (Regex("gen", RegexOption.IGNORE_CASE).containsMatchIn(id)) 2000 else 3600

    /**
     * The ids under `prefix` ("propulsion." or "electrical.batteries.") in a list of paths, in
     * order of first appearance: the engines or banks a boat sends.
     */
    fun idsUnder(paths: Collection<String>, prefix: String): List<String> =
        paths.filter { it.startsWith(prefix) }.map { it.removePrefix(prefix).substringBefore('.') }.filter { it.isNotEmpty() }.distinct()

    /**
     * An engine's or bank's name when the boat doesn't send one: a numbered one (as NMEA 2000
     * gateways send instances) counted from 1, as the core names them.
     */
    fun engineName(id: String): String = when {
        id == "main" || id == "0" -> "Engine"
        id.all { it.isDigit() } -> "Engine ${id.toInt() + 1}"
        id == "port" -> "Port engine"
        id == "starboard" -> "Starboard engine"
        Regex("^gen", RegexOption.IGNORE_CASE).containsMatchIn(id) -> "Generator"
        else -> id.replaceFirstChar { it.uppercase() } + " engine"
    }
    fun bankName(id: String): String = when {
        id == "start" || id == "starter" || id == "engine" -> "Engine battery"
        id.isNotEmpty() && id.all { it.isDigit() } -> "Battery ${id.toInt() + 1}"
        else -> id.replaceFirstChar { it.uppercase() } + " battery"
    }
    /** "about 11 h left": a bank's time remaining, roughly. */
    fun timeLeft(seconds: Double?): String = when {
        seconds == null || !(seconds > 0) -> ""
        seconds < 3600 -> "about ${max(1, (seconds / 60).roundToInt())} min left"
        seconds < 48 * 3600 -> "about ${(seconds / 3600).roundToInt()} h left"
        else -> "about ${(seconds / 86400).roundToInt()} days left"
    }
}

/**
 * One row of an engine tile: its label and value as written, where the value sits on its bar
 * (0 to 1; -1: no bar), the zones as fractions (from, to, danger), and whether it's in danger.
 */
internal class EngineRow(
    val label: String, val text: String, val fraction: Float, val zones: List<Triple<Float, Float, Boolean>>, val danger: Boolean,
)

internal fun engineRow(partId: String, v: Double, redlineRpm: Int, running: Boolean, text: String): EngineRow {
    val p = Engines.part(partId) ?: return EngineRow(partId, text, -1f, emptyList(), false)
    val lo = p.lo ?: return EngineRow(p.label, text, -1f, emptyList(), false)
    // The rpm scale runs a little past the red line, which starts the danger zone.
    val red = max(1, if (redlineRpm > 0) redlineRpm else 3600) / 60.0
    val hi = if (p.redline) red * 1.15 else p.hi ?: return EngineRow(p.label, text, -1f, emptyList(), false)
    fun at(x: Double) = ((x - lo) / (hi - lo)).coerceIn(0.0, 1.0).toFloat()
    val danger = if (p.redline) red to hi else p.danger
    val zones = listOfNotNull(
        p.normal?.let { Triple(at(it.first), at(it.second), false) },
        danger?.let { Triple(at(it.first), at(it.second), true) },
    )
    if (v.isNaN()) return EngineRow(p.label, text, -1f, zones, false)
    // The danger zone's open end: at or beyond its far edge counts too.
    val inDanger = danger != null && (!p.whileRunning || running) &&
        (if (danger.first <= lo) v < danger.second else v >= danger.first)
    return EngineRow(p.label, text, at(v), zones, inDanger)
}

@Composable
private fun TileTitle(text: String, palette: String, far: Boolean, bold: Boolean, labelAlign: String, size: Float) {
    val density = LocalDensity.current
    Text(
        text, Modifier.fillMaxWidth(), maxLines = 1, overflow = TextOverflow.Ellipsis,
        fontSize = with(density) { size.dp.toSp() }, fontWeight = if (bold) FontWeight.Bold else FontWeight.Normal,
        color = if (bold || far) tcIn(0xFF1B1F24, palette) else tcIn(0xFF5B6670, palette),
        textAlign = when (labelAlign) { "left" -> TextAlign.Left; "right" -> TextAlign.Right; else -> TextAlign.Center },
    )
}

@Composable
internal fun EngineTile(
    name: String, rows: List<EngineRow>, stopped: Boolean, stale: Boolean, palette: String, far: Boolean, labelAlign: String,
    border: Float, h: Float,
) {
    val density = LocalDensity.current
    fun c(day: Long) = tcIn(day, palette)
    val red = c(0xFFD92D20)
    Column(Modifier.fillMaxSize().padding((8 + border).dp)) {
        TileTitle(name + if (stopped) " · stopped" else "", palette, far, far, labelAlign,
            if (far) (h * 0.12f).coerceIn(16f, 40f) else (h * 0.09f).coerceIn(13f, 20f))
        BoxWithConstraints(Modifier.fillMaxSize().padding(top = 4.dp)) {
            val areaW = maxWidth.value
            val rowH = maxHeight.value / max(1, rows.size)
            val textSize = minOf(if (far) 34f else 24f, rowH * 0.5f, areaW * 0.065f).coerceAtLeast(11f)
            fun sp(x: Float) = with(density) { x.dp.toSp() }
            Column(Modifier.fillMaxSize()) {
                for (r in rows) {
                    Row(Modifier.fillMaxWidth().height(rowH.dp), verticalAlignment = Alignment.CenterVertically) {
                        Text(
                            r.label, Modifier.width((areaW * 0.24f).dp), maxLines = 1, overflow = TextOverflow.Ellipsis,
                            fontSize = sp(textSize * 0.72f), fontWeight = if (far) FontWeight.Bold else FontWeight.Normal,
                            color = if (r.danger) red else if (far) c(0xFF1B1F24) else c(0xFF5B6670),
                        )
                        val hasBar = r.fraction >= 0 || r.zones.isNotEmpty()
                        if (hasBar) {
                            // The bar: the track, its zones, the level.
                            val barH = (rowH * 0.32f).coerceIn(6f, 16f)
                            Canvas(Modifier.weight(1f).padding(start = 6.dp, end = 10.dp).height(barH.dp)) {
                                val w = size.width
                                val hh = size.height
                                drawLine(c(0xFFD5DBE0), Offset(hh / 2, hh / 2), Offset(w - hh / 2, hh / 2), hh, cap = StrokeCap.Round)
                                for ((from, to, danger) in r.zones) {
                                    drawRoundRect(
                                        (if (danger) red else c(0xFF16A34A)).copy(alpha = 0.45f), Offset(from * w, 0f),
                                        Size(max(0f, (to - from) * w), hh), androidx.compose.ui.geometry.CornerRadius(3.dp.toPx()),
                                    )
                                }
                                if (r.fraction >= 0) {
                                    val fw = max(hh, r.fraction * w)
                                    drawLine(
                                        if (stale || stopped) c(0xFF9AA3AB) else if (r.danger) red else c(0xFF1B1F24),
                                        Offset(hh / 2, hh / 2), Offset(fw - hh / 2, hh / 2), hh, cap = StrokeCap.Round,
                                    )
                                }
                            }
                        }
                        Text(
                            r.text, if (hasBar) Modifier.width((areaW * 0.3f).dp) else Modifier.weight(1f),
                            maxLines = 1, overflow = TextOverflow.StartEllipsis, textAlign = TextAlign.Right,
                            fontSize = sp(textSize), fontWeight = FontWeight.Bold,
                            color = if (stale) c(0xFF9AA3AB) else if (r.danger) red else c(0xFF1B1F24),
                        )
                    }
                }
            }
        }
    }
}

/** The engine tile as the dashboard draws it, from the boat's values. */
@Composable
internal fun EngineTileFor(
    t: JSONObject, values: Map<String, JSONObject>, units: DashUnits, nameOf: (String) -> String,
    palette: String, far: Boolean, labelAlign: String, border: Float, h: Float,
) {
    val eid = t.optString("source").ifEmpty { "main" }
    val parts = t.optJSONArray("paths")?.let { a -> (0 until a.length()).map { a.optString(it) } } ?: Engines.DEFAULT_PARTS
    fun v(p: String) = values["propulsion.$eid.$p"]
    val state = v("state")
    val rpm = (v("revolutions")?.opt("value") as? Number)?.toDouble()
    val running = if (state != null) state.optString("value") == "started" else rpm != null && rpm >= 5
    val rows = parts.map { pid ->
        val x = v(pid)
        val s = units.shown(x)
        engineRow(pid, (x?.opt("value") as? Number)?.toDouble() ?: Double.NaN, t.optInt("redline", 0), running,
            s.text + if (s.text != "--" && s.unit.isNotEmpty()) " " + s.unit else "")
    }
    EngineTile(
        t.optString("label").ifEmpty { nameOf(eid) }, rows, stopped = !running && (state != null || rpm != null),
        stale = parts.any { v(it)?.optBoolean("stale") == true }, palette = palette, far = far, labelAlign = labelAlign, border = border, h = h,
    )
}

@Composable
internal fun BatteryTile(
    name: String, voltText: String, charge: Float, low: Boolean, currentText: String, tempText: String, stale: Boolean, ring: Boolean,
    palette: String, far: Boolean, labelAlign: String, labelSize: Float, border: Float,
) {
    val density = LocalDensity.current
    fun c(day: Long) = tcIn(day, palette)
    val level = if (stale) c(0xFF9AA3AB) else if (low) c(0xFFD92D20) else c(0xFF16A34A)
    val ink = if (stale) c(0xFF9AA3AB) else c(0xFF1B1F24)
    val chargeText = if (charge >= 0) "${(charge * 100).roundToInt()}%" else ""
    Column(Modifier.fillMaxSize().padding((8 + border).dp)) {
        TileTitle(name, palette, far, true, labelAlign, labelSize)
        BoxWithConstraints(Modifier.fillMaxSize().padding(top = 2.dp)) {
            val areaW = maxWidth.value
            val areaH = maxHeight.value
            val small = minOf(if (far) 24f else 17f, areaH * 0.09f, areaW * 0.07f).coerceAtLeast(11f)
            fun sp(x: Float) = with(density) { x.dp.toSp() }
            if (ring) {
                // The ring: the charge around, the voltage and charge inside, the current under.
                val bottomH = if (currentText.isNotEmpty()) small * 1.4f else 0f
                val d = max(10f, min(areaW, areaH - bottomH - 4))
                val top = max(0f, (areaH - bottomH - 4 - d) / 2)
                Box(Modifier.offset(x = ((areaW - d) / 2).dp, y = top.dp).size(d.dp)) {
                    // A bank that doesn't send its charge: no ring, the voltage alone.
                    if (charge >= 0) Canvas(Modifier.fillMaxSize()) {
                        val w = max(5.dp.toPx(), size.width * 0.07f)
                        val r = size.width / 2 - max(4.dp.toPx(), size.width * 0.04f)
                        val tl = Offset(size.width / 2 - r, size.height / 2 - r)
                        drawArc(c(0xFFD5DBE0), 0f, 360f, false, tl, Size(2 * r, 2 * r), style = Stroke(w))
                        drawArc(level, -90f, 360f * min(0.999f, charge), false, tl, Size(2 * r, 2 * r), style = Stroke(w, cap = StrokeCap.Round))
                    }
                    Column(Modifier.align(Alignment.Center).width((d * 0.7f).dp), horizontalAlignment = Alignment.CenterHorizontally) {
                        FitText(voltText, (d * 0.7f), d * 0.3f, true, ink)
                        if (chargeText.isNotEmpty()) FitText(chargeText, d * 0.7f, d * 0.16f, true, if (low) c(0xFFD92D20) else c(0xFF1B1F24))
                    }
                }
                if (currentText.isNotEmpty()) Text(
                    currentText, Modifier.align(Alignment.BottomCenter).fillMaxWidth(), maxLines = 1, overflow = TextOverflow.Ellipsis,
                    textAlign = TextAlign.Center, fontSize = sp(small), color = c(0xFF5B6670),
                )
            } else {
                // Rows: voltage large, then charge, current, temperature.
                Column(Modifier.fillMaxSize(), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    Box(Modifier.fillMaxWidth().height((areaH * 0.42f).dp), contentAlignment = Alignment.Center) {
                        FitText(voltText, areaW, areaH * 0.42f, true, ink)
                    }
                    if (charge >= 0) Row(Modifier.fillMaxWidth().height((small * 1.6f).dp), verticalAlignment = Alignment.CenterVertically) {
                        val barH = max(6f, small * 0.7f)
                        Canvas(Modifier.weight(1f).padding(end = 8.dp).height(barH.dp)) {
                            val hh = size.height
                            drawLine(c(0xFFD5DBE0), Offset(hh / 2, hh / 2), Offset(size.width - hh / 2, hh / 2), hh, cap = StrokeCap.Round)
                            drawLine(level, Offset(hh / 2, hh / 2), Offset(max(hh, min(1f, charge) * size.width) - hh / 2, hh / 2), hh, cap = StrokeCap.Round)
                        }
                        Text(chargeText, fontSize = sp(small * 1.1f), fontWeight = FontWeight.Bold, color = if (low) c(0xFFD92D20) else c(0xFF1B1F24))
                    }
                    Text(currentText, Modifier.fillMaxWidth(), maxLines = 1, overflow = TextOverflow.Ellipsis, textAlign = TextAlign.Center,
                        fontSize = sp(small), color = c(0xFF1B1F24))
                    if (tempText.isNotEmpty()) Text(tempText, Modifier.fillMaxWidth(), textAlign = TextAlign.Center,
                        fontSize = sp(small * 0.9f), color = c(0xFF5B6670))
                }
            }
        }
    }
}

/** Text as large as fits a w x h dp box (the desktop's fontSizeMode: Text.Fit), one line. */
@Composable
private fun FitText(text: String, w: Float, h: Float, bold: Boolean, color: androidx.compose.ui.graphics.Color) {
    val density = LocalDensity.current
    // About 0.6 of the size a character, and the line 1.2 of it.
    val size = min(h / 1.2f, w / max(1f, text.length * 0.6f)).coerceAtLeast(9f)
    Text(
        text, Modifier.width(w.dp), maxLines = 1, textAlign = TextAlign.Center, overflow = TextOverflow.Clip,
        fontSize = with(density) { size.dp.toSp() }, fontWeight = if (bold) FontWeight.Bold else FontWeight.Normal, color = color,
    )
}

/**
 * The battery tile as the dashboard draws it, from the boat's values. `limit`: the charge's
 * highlight (side, level), the one remembered for it (its Percentage tile's).
 */
@Composable
internal fun BatteryTileFor(
    t: JSONObject, values: Map<String, JSONObject>, units: DashUnits, nameOf: (String) -> String, limit: (String) -> Pair<String, Int>,
    palette: String, far: Boolean, labelAlign: String, labelSize: Float, border: Float,
) {
    val bid = t.optString("source").ifEmpty { "house" }
    val base = "electrical.batteries.$bid"
    fun v(p: String) = values["$base.$p"]
    fun shown(x: JSONObject?): String { val s = units.shown(x); return if (s.text == "--") "" else s.text + if (s.unit.isNotEmpty()) " " + s.unit else "" }
    val volt = v("voltage")
    val soc = v("capacity.stateOfCharge")
    val amps = v("current")
    val temp = v("temperature")
    val charge = (soc?.opt("value") as? Number)?.toFloat()?.coerceIn(0f, 1f) ?: -1f
    val (side, level) = limit("$base.capacity.stateOfCharge")
    val low = charge >= 0 && side.isNotEmpty() && (if (side == "below") charge * 100 < level else charge * 100 > level)
    val currentText = (amps?.opt("value") as? Number)?.toDouble()?.let { a ->
        val figure = (if (a >= 0.05) "+" else if (a <= -0.05) "−" else "") + "%.1f".format(java.util.Locale.US, abs(a)) + " A"
        if (a > 0.1) "$figure · charging" else Engines.timeLeft((v("capacity.timeRemaining")?.opt("value") as? Number)?.toDouble())
            .let { if (it.isEmpty()) figure else "$figure · $it" }
    } ?: ""
    BatteryTile(
        t.optString("label").ifEmpty { nameOf(bid) }, volt?.let { shown(it).ifEmpty { "--" } } ?: "--", charge, low, currentText,
        temp?.let { "Temperature " + shown(it) } ?: "", listOf(volt, soc, amps).any { it?.optBoolean("stale") == true },
        t.optString("shape").ifEmpty { "ring" } == "ring", palette, far, labelAlign, labelSize, border,
    )
}

/**
 * An engine's or a battery's setup: which one, its label; an engine's parts and red line, a
 * battery's look and low charge. `units`: the engines or banks to choose from (id, name);
 * `parts`: the parts to choose from.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun EngineBatterySetupDialog(
    draft: TileDraft, units: List<Pair<String, String>>, parts: List<EnginePart>, onChange: (TileDraft) -> Unit, onChooseUnit: (String) -> Unit,
    onSave: () -> Unit, onCancel: () -> Unit,
) {
    val engine = draft.type == "engine"
    SetupPage(if (engine) "Engine" else "Battery", onSave, onCancel) {
        WordChoices(if (engine) "Engine" else "Battery", units, draft.source, onChooseUnit)
        if (engine) {
            // The engine's rows: tap to show or hide each, kept in the list's order.
            Column {
                SheetLabel("Shows")
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    for (p in parts) {
                        GroupChip(p.label, p.id in draft.paths, Role.Checkbox) {
                            val now = if (p.id in draft.paths) draft.paths - p.id else draft.paths + p.id
                            onChange(draft.copy(paths = Engines.PARTS.map { it.id }.filter { it in now }))
                        }
                    }
                }
            }
            // (By 50 rpm: too fine for a slider.)
            if ("revolutions" in draft.paths) SheetStepper("Red line", "${draft.redline} rpm",
                { onChange(draft.copy(redline = (draft.redline - 50).coerceIn(1000, 6000))) },
                { onChange(draft.copy(redline = (draft.redline + 50).coerceIn(1000, 6000))) })
            SheetNote("Green is normal, red is danger: the value turns red there. It doesn't sound an alarm.")
        } else {
            PictureChoices("Look", listOf("ring" to "Ring", "rows" to "Rows"), draft.shape.ifEmpty { "ring" }, 2, {
                onChange(draft.copy(shape = it))
            }) { id, m -> LookPicture("battery/$id", m) }
            Column {
                SheetSlider("Warn below", draft.lowCharge, 0, 100, 5, { "$it%" }) { onChange(draft.copy(lowCharge = it)) }
                SheetNote("The charge turns red. 50% suits any battery: lead-acid ones shouldn't go lower. Lithium ones can go to 20%.")
            }
        }
        SheetField("Label", draft.label, draft.name, 40, onSave) { onChange(draft.copy(label = it)) }
    }
}
