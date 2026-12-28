package com.openwaterplotter.chartplotter

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import kotlinx.coroutines.delay
import org.json.JSONObject

// Editing a dashboard (docs/10 §10.6, §10.12), as the desktop's: the edit bar, the Add dialog,
// the list of the boat's values to show, and a tile's setup. Each change is saved at once
// (DashboardPage), so closing the app while unlocked keeps it.

private val Ink get() = tc(0xFF1B1F24)
private val Soft get() = tc(0xFF5B6670)
private val Dark get() = tc(0xFF1E2A33)
private val Orange get() = tk(0xFFEA580C)

/**
 * A tile being set up: a new one (`mode` "add", at cell x, y) or one tapped while editing ("edit").
 * The answers a number's and a percentage's setup asks.
 */
internal data class TileDraft(
    val type: String,
    val mode: String,
    val id: String = "",
    val x: Int = 0,
    val y: Int = 0,
    val path: String = "",
    val name: String = "",
    val short: String = "",
    val label: String = "",
    /** A percentage's look: "none" (the number), "bar" or "ring"; a number's: "" (a number). */
    val shape: String = "",
    /** A percentage's limit: "below" or "above" `level` percent, or "" for none. */
    val side: String = "",
    val level: Int = 25,
    /** The lowest and highest shown: "", "low", "high" or "both". */
    val minmax: String = "",
    /** Seconds a number, a direction or the wind is averaged over; 0: not. */
    val average: Int = 0,
    /**
     * The anchor tile's: the alarm distance in the unit shown (whole metres, or feet by 5), and
     * the chart behind its circle.
     */
    val distance: Int = 30,
    val chart: Boolean = false,
    /** A direction tile's second direction marked with it (a path), or "". */
    val also: String = "",
    /**
     * A sun tile's time zone: "boat" (where the boat is), "" (this device's), "utc", or a zone's name.
     */
    val zone: String = "boat",
    /** A wind tile's wind: "apparent", "true" or "both". */
    val source: String = "apparent",
    /**
     * A number's needle: its scale's ends and bands in the user's units (null: not set yet, the
     * kind's start); its value's kind.
     */
    val lo: Double? = null,
    val hi: Double? = null,
    val bands: List<Band>? = null,
    val kind: String = "",
    /**
     * A number's graph: seconds between points, where the number is ("above", "over", "none"),
     * and how many points across (0: best fit).
     */
    val every: Int = 10,
    val number: String = "above",
    val points: Int = 0,
    /** A bars tile's values, each one's limit (side, level) and its own label. */
    val paths: List<String> = emptyList(),
    val limits: Map<String, Pair<String, Int>> = emptyMap(),
    val labels: Map<String, String> = emptyMap(),
    /**
     * An engine tile's red line (rpm); a battery's low charge (percent). (Their engine or bank is
     * `source`, an engine's parts `paths`.)
     */
    val redline: Int = 3600,
    val lowCharge: Int = 50,
    /**
     * A text tile's message, size (0: as large as fits) and box; a picture tile's picture (its
     * name in the pictures folder) and framing (zoom, px, py; null: all of it).
     */
    val text: String = "",
    val size: Int = 0,
    val box: Boolean = true,
    val picture: String = "",
    val frame: Triple<Double, Double, Double>? = null,
)

/**
 * A value's or a tile's short name, "" if it has none. (A value without one has a JSON null,
 * which Android reads as the word "null"; it was saved in tiles that way, too.)
 */
internal fun JSONObject.shortName(): String = if (isNull("short")) "" else optString("short").takeUnless { it == "null" } ?: ""

/** The seconds a tile may average its value over (the core's, averages.rs). */
internal val AVERAGES = listOf(5, 10, 30)

/** The seconds this tile averages its value over; 0: it doesn't. */
internal fun JSONObject.averageSeconds(): Int = optInt("average", 0).takeIf { it in AVERAGES } ?: 0

/**
 * A value (one of the core's `boat_values`) as a tile averaging over `seconds` shows it; 0, or no
 * average yet, is the value itself. Its lowest and highest stay the value's own.
 */
internal fun averaged(v: JSONObject?, seconds: Int): JSONObject? {
    val average = v?.optJSONObject("averages")?.opt(seconds.toString()) as? Number ?: return v
    return JSONObject().also { to -> v.keys().forEach { k -> to.put(k, v.get(k)) } }.put("value", average)
}

/**
 * A direction tile's usual look and second direction for a value (the core's, as the desktop's):
 * a steering compass's card for a heading, a rose for the rest; the heading and the course over
 * ground go together.
 */
internal fun directionShape(path: String) = dashRule("direction_shape", JSONObject().put("path", path)) as? String ?: "rose"
internal fun directionAlso(path: String) = dashRule("direction_also", JSONObject().put("path", path)) as? String ?: ""

/** The groups values are listed under, in order, and a value's (the core's). */
internal val ValueGroups: List<String> by lazy {
    (dashRule("groups") as? org.json.JSONArray)?.let { a -> (0 until a.length()).map { a.optString(it) } } ?: listOf("Other")
}

internal fun groupOf(path: String): String = dashRule("group_of", JSONObject().put("path", path)) as? String ?: "Other"

/**
 * A limit worth suggesting when a percentage tile is set up, from what the value is (the user
 * confirms or changes it): side to level, or null (the core's).
 */
internal fun suggestLimit(path: String): Pair<String, Int>? =
    (dashRule("suggest_limit", JSONObject().put("path", path)) as? JSONObject)?.let { it.optString("side") to it.optInt("level") }

/**
 * A step's window: Style and a tile's setup (with its list of values) in a sheet, the rest (a
 * name, a question) in a dialog.
 */
@Composable
internal fun DashWindow(
    step: String, side: Dp, keeps: Boolean, lightTop: Boolean, onDismiss: () -> Unit, alarm: (@Composable () -> Unit)?, content: @Composable () -> Unit,
) {
    if (step in setOf("style", "setup", "list", "barEdit")) EditSheet(step, side, keeps, lightTop, onDismiss, alarm, content)
    else DashSheet(step, onDismiss, content)
}

/**
 * The editing dialogs' window, its content changing with `step`. For each step's first moment it takes no touch, so the tap that
 * opened it doesn't also choose in it.
 */
@Composable
internal fun DashSheet(step: String, onDismiss: () -> Unit, content: @Composable () -> Unit) {
    var ready by remember(step) { mutableStateOf(false) }
    LaunchedEffect(step) { delay(350); ready = true }
    Dialog(onDismissRequest = { if (ready) onDismiss() }, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Box(Modifier.padding(16.dp).widthIn(max = 560.dp).fillMaxWidth()) {
            content()
            if (!ready) {
                Box(Modifier.matchParentSize().pointerInput(step) {
                    awaitPointerEventScope { while (true) awaitPointerEvent(PointerEventPass.Initial).changes.forEach { it.consume() } }
                })
            }
        }
    }
}

/** A step's card: white, with a title. */
@Composable
internal fun DashDialog(title: String, content: @Composable () -> Unit) {
    Column(
        Modifier.fillMaxWidth().background(tc(0xFFFFFFFF), RoundedCornerShape(16.dp)).padding(20.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Text(title, fontSize = 22.sp, fontWeight = FontWeight.Bold, color = Ink)
        content()
    }
}

/**
 * Show: the boat's values to choose from, by group, each with what it shows now. A percentage
 * tile lists only percentages, a direction tile only directions (`only`: the kind, or "").
 */
@Composable
internal fun ValueListDialog(
    values: List<JSONObject>, only: String, units: DashUnits, skNames: Boolean, onSkNames: (Boolean) -> Unit,
    onPick: (JSONObject) -> Unit, onBack: () -> Unit,
) {
    var search by remember { mutableStateOf("") }
    val percentOnly = only == "percent"
    val shown = values.filter { v ->
        val kind = v.optString("kind")
        (only.isEmpty() || kind == only) &&
            (search.isBlank() || v.optString("name").contains(search.trim(), true) || v.shortName().contains(search.trim(), true) ||
                (skNames && v.optString("path").contains(search.trim(), true)))
    }
    SheetPage("Show", onBack = onBack, top = {
        OutlinedTextField(
            search, { search = it }, singleLine = true, placeholder = { Text("Search") }, shape = RoundedCornerShape(14.dp),
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search), modifier = Modifier.fillMaxWidth().padding(horizontal = 20.dp),
        )
    }) {
        Column {
            // Each value's Signal K name under it (the desktop's), for those who
            // know them; remembered on this device.
            SheetSwitch("Show Signal K names", "", skNames, onSkNames)
            if (shown.isEmpty()) {
                Text(
                    if (values.isEmpty()) "Nothing from the boat yet. Values appear here as they come in."
                    else if (percentOnly) "The boat sends no percentages yet (tanks, batteries)."
                    else if (only == "bearing") "The boat sends no directions yet (heading, course)." else "None match.",
                    fontSize = 16.sp, color = Soft, modifier = Modifier.padding(vertical = 12.dp),
                )
            }
            for (group in ValueGroups) {
                val rows = shown.filter { groupOf(it.optString("path")) == group }
                if (rows.isEmpty()) continue
                Text(group, fontSize = 15.sp, fontWeight = FontWeight.Bold, color = Soft, modifier = Modifier.padding(top = 12.dp, bottom = 4.dp))
                for (v in rows) {
                    val s = units.shown(v)
                    Column(Modifier.fillMaxWidth().heightIn(min = 52.dp).clickable { onPick(v) }.padding(horizontal = 4.dp, vertical = 4.dp)) {
                        Row(Modifier.fillMaxWidth().heightIn(min = 44.dp), verticalAlignment = Alignment.CenterVertically) {
                            Column(Modifier.weight(1f)) {
                                Text(v.optString("name"), fontSize = 17.sp, color = Ink)
                                v.optString("about").takeIf { it.isNotEmpty() }?.let { Text(it, fontSize = 14.sp, color = Soft) }
                                SourceLine(v, full = false, named = skNames)
                            }
                            v.shortName().takeIf { it.isNotEmpty() }?.let {
                                Text(it, fontSize = 14.sp, color = Soft, modifier = Modifier.padding(horizontal = 8.dp))
                            }
                            Text(s.text + if (s.unit.isNotEmpty()) " " + s.unit else "", fontSize = 17.sp, fontWeight = FontWeight.Bold, color = Ink)
                        }
                        // Its Signal K name under the whole row (beside the value it would be
                        // cut too soon); cut in the middle where still too long, the end tells them apart.
                        if (skNames) Text(
                            v.optString("path"), Modifier.fillMaxWidth(), fontSize = 13.sp, color = Soft, maxLines = 1,
                            overflow = androidx.compose.ui.text.style.TextOverflow.MiddleEllipsis,
                            fontFamily = androidx.compose.ui.text.font.FontFamily.Monospace,
                        )
                    }
                }
            }
        }
    }
}

/**
 * A number's or a percentage's setup: what it shows (Change opens the list), its label, how a
 * percentage looks and its highlight, and the lowest and highest. Save keeps it; Cancel, Back or
 * a tap beside it doesn't.
 */
@Composable
internal fun TileSetupDialog(
    draft: TileDraft, value: JSONObject?, skNames: Boolean, kind: String, scale: GaugeScale?, scaleUnit: String,
    onChange: (TileDraft) -> Unit, onChooseValue: () -> Unit, onSave: () -> Unit, onCancel: () -> Unit,
) {
    val percent = draft.type == "percent"
    SetupPage(if (percent) "Percentage" else "Number", onSave, onCancel) {
        ShowsRow(draft.name, value, skNames, onChooseValue)
        if (percent) {
            PictureChoices("Look", listOf("bar" to "Bar", "ring" to "Ring", "none" to "Number"), draft.shape.ifEmpty { "bar" }, 3, {
                onChange(draft.copy(shape = it))
            }) { id, m -> LookPicture("percent/$id", m) }
            LimitChoice(draft.side, draft.level) { side, level -> onChange(draft.copy(side = side, level = level)) }
        }
        if (!percent && draft.path.isNotEmpty() && kind != "text" && kind != "bearing") {
            PictureChoices("Look", listOf("" to "Number", "half" to "Half dial", "dial" to "Dial", "graph" to "Graph"), draft.shape, 2, {
                onChange(draft.copy(shape = it))
            }) { id, m -> LookPicture("number/$id", m) }
            if (draft.shape == "graph") GraphChoices(draft, onChange)
            if ((draft.shape == "half" || draft.shape == "dial") && scale != null) NeedleScale(draft, scale, scaleUnit, onChange)
        }
        // Either or both (top speed, or the shallowest depth); not for a
        // direction or words, nor a graph (it shows its own highest and lowest).
        if (draft.path.isNotEmpty() && kind != "text" && kind != "bearing" && draft.shape != "graph") {
            Column {
                WordChoices("Show min and max", listOf("" to "None", "low" to "Min", "high" to "Max", "both" to "Both"), draft.minmax) {
                    onChange(draft.copy(minmax = it))
                }
                SheetNote("Since the app started.")
            }
        }
        if (!percent && draft.path.isNotEmpty() && kind != "text" && draft.shape != "graph") AverageChoice(draft, onChange)
        SheetField("Label", draft.label, draft.name, 40, onSave) { onChange(draft.copy(label = it)) }
    }
}

/**
 * The average over the last seconds, for a value that waves swing about (FR-DAT-014). Not for a
 * graph, whose points are averages already.
 */
@Composable
private fun AverageChoice(draft: TileDraft, onChange: (TileDraft) -> Unit) {
    Column {
        WordChoices("Average over", listOf("0" to "Off") + AVERAGES.map { "$it" to "$it seconds" }, draft.average.toString()) {
            onChange(draft.copy(average = it.toInt()))
        }
        if (draft.average > 0) SheetNote("Waves swing it less. Changes show a little later.")
    }
}

/** When a level is shown in red: `side` "below" or "above" `level` percent, or "" for never. */
@Composable
internal fun LimitChoice(side: String, level: Int, onSet: (String, Int) -> Unit) {
    Column {
        WordChoices("Warning", listOf("" to "Off", "below" to "Below", "above" to "Above"), side) { onSet(it, level) }
        if (side.isNotEmpty()) SheetSlider(if (side == "below") "Warn below" else "Warn above", level, 0, 100, 5, { "$it%" }) { onSet(side, it) }
        SheetNote("Turns red. It doesn't sound an alarm.")
    }
}

/** Dashboard name: typed, Save or Enter keeps it. */
@Composable
internal fun RenameDashDialog(name: String, onSave: (String) -> Unit, onCancel: () -> Unit) {
    var text by remember { mutableStateOf(name) }
    DashDialog("Dashboard name") {
        OutlinedTextField(
            text, { text = it.take(40) }, singleLine = true,
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
            keyboardActions = KeyboardActions(onDone = { if (text.isNotBlank()) onSave(text.trim()) }),
            modifier = Modifier.fillMaxWidth(),
        )
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            BarButton("Save", if (text.isNotBlank()) Dark else tc(0xFF9AA5AE), tc(0xFFFFFFFF), { if (text.isNotBlank()) onSave(text.trim()) })
            BarButton("Cancel", null, Ink, onCancel, bold = false)
        }
    }
}

/**
 * The anchor tile's setup: its label, the alarm distance (the boat's, shared by every anchor tile
 * and screen) and the chart behind its circle.
 */
@Composable
internal fun AnchorSetupDialog(draft: TileDraft, feet: Boolean, onChange: (TileDraft) -> Unit, onSave: () -> Unit, onCancel: () -> Unit) {
    val step = if (feet) 5 else 1
    val low = if (feet) 20 else 5
    val high = if (feet) 1000 else 300
    SetupPage("Anchor alarm", onSave, onCancel) {
        SheetStepper("Alarm distance from the anchor", "${draft.distance} ${if (feet) "ft" else "m"}",
            { onChange(draft.copy(distance = (draft.distance - step).coerceIn(low, high))) },
            { onChange(draft.copy(distance = (draft.distance + step).coerceIn(low, high))) })
        SheetSwitch("Show the chart behind the circle", "Off: a plain background, which is lighter work for a small computer.", draft.chart) {
            onChange(draft.copy(chart = it))
        }
        SheetField("Label", draft.label, "Anchor alarm", 40, onSave) { onChange(draft.copy(label = it)) }
    }
}

/** Raise the anchor: asked first. */
@Composable
internal fun RaiseAnchorDialog(onRaise: () -> Unit, onCancel: () -> Unit) {
    DashDialog("Raise the anchor?") {
        Text("The anchor alarm stops watching the boat.", fontSize = 16.sp, color = Ink)
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            BarButton("Raise anchor", Dark, tc(0xFFFFFFFF), onRaise)
            BarButton("Cancel", null, Ink, onCancel, bold = false)
        }
    }
}

/** Where is the anchor? Its latitude and longitude typed, starting at the boat's position. */
@Composable
internal fun AnchorTypeDialog(startLat: String, startLon: String, onDrop: (Double, Double) -> Unit, onCancel: () -> Unit) {
    var lat by remember { mutableStateOf(startLat) }
    var lon by remember { mutableStateOf(startLon) }
    var error by remember { mutableStateOf("") }
    fun drop() {
        val a = parseCoord(lat, true)
        val b = parseCoord(lon, false)
        if (a.isNaN() || b.isNaN()) {
            error = if (a.isNaN()) "That latitude isn't one: e.g. 47 41.107 N, or 47.6851."
            else "That longitude isn't one: e.g. 122 30.049 W, or -122.5008."
            return
        }
        onDrop(a, b)
    }
    DashDialog("Where is the anchor?") {
        Column {
            Text("Latitude", fontSize = 15.sp, color = Soft)
            OutlinedTextField(
                lat, { lat = it; error = "" }, singleLine = true, modifier = Modifier.fillMaxWidth(),
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Next),
            )
        }
        Column {
            Text("Longitude", fontSize = 15.sp, color = Soft)
            OutlinedTextField(
                lon, { lon = it; error = "" }, singleLine = true, modifier = Modifier.fillMaxWidth(),
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done), keyboardActions = KeyboardActions(onDone = { drop() }),
            )
        }
        if (error.isNotEmpty()) Text(error, fontSize = 15.sp, color = tc(0xFFB42318))
        Text("Degrees and minutes with N or S, E or W, or decimal degrees. It starts at the boat's position.", fontSize = 14.sp, color = Soft)
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            BarButton("Drop anchor", Dark, tc(0xFFFFFFFF), ::drop)
            BarButton("Cancel", null, Ink, onCancel, bold = false)
        }
    }
}

/**
 * A direction tile's setup: what it shows (Change opens the list of directions), its label, how
 * it looks, and a second direction to mark with it.
 */
@Composable
internal fun DirectionSetupDialog(
    draft: TileDraft, values: Map<String, JSONObject>, skNames: Boolean, alsoChoices: List<Pair<String, String>>, onChange: (TileDraft) -> Unit, onChooseValue: () -> Unit,
    onSave: () -> Unit, onCancel: () -> Unit,
) {
    SetupPage("Direction", onSave, onCancel) {
        ShowsRow(draft.name, values[draft.path], skNames, onChooseValue)
        PictureChoices(
            "Look", listOf("card" to "Compass card", "rose" to "Rose", "big" to "Big", "tape" to "Tape"), draft.shape.ifEmpty { "rose" }, 2,
            { onChange(draft.copy(shape = it)) },
        ) { id, m -> LookPicture("direction/$id", m) }
        Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
            WordChoices("Also show", alsoChoices, draft.also) { onChange(draft.copy(also = it)) }
            SourceLine(values[draft.also], named = skNames)
        }
        AverageChoice(draft, onChange)
        SheetField("Label", draft.label, draft.name, 40, onSave) { onChange(draft.copy(label = it)) }
    }
}

/** A tide tile's setup: its label, and numbers alone or with the curve. */
@Composable
internal fun TideSetupDialog(draft: TileDraft, onChange: (TileDraft) -> Unit, onSave: () -> Unit, onCancel: () -> Unit) {
    SetupPage("Tide", onSave, onCancel) {
        PictureChoices("Look", listOf("number" to "Numbers", "curve" to "Curve"), draft.shape.ifEmpty { "number" }, 2, {
            onChange(draft.copy(shape = it))
        }) { id, m -> LookPicture("tide/$id", m) }
        SheetNote("Predicted on this device for the tide station nearest the boat, within 50 nm.")
        SheetField("Label", draft.label, "Tide", 40, onSave) { onChange(draft.copy(label = it)) }
    }
}

/** A sunrise and sunset tile's setup: its label, first and last light, and which time zone. */
@Composable
internal fun SunSetupDialog(draft: TileDraft, onChange: (TileDraft) -> Unit, onSave: () -> Unit, onCancel: () -> Unit) {
    SetupPage("Sunrise and sunset", onSave, onCancel) {
        Column {
            WordChoices("First and last light", listOf("" to "Not shown", "civil" to "Civil", "nautical" to "Nautical"), draft.shape) {
                onChange(draft.copy(shape = it))
            }
            SheetNote("Civil: light enough to see the horizon and work on deck. Nautical: the horizon is gone.")
        }
        // A zone chosen on another screen (the desktop's Choose a zone) stays one of the choices.
        val zones = listOf("boat" to "Boat's position", "" to "This device", "utc" to "UTC")
        WordChoices(
            "Times shown in",
            if (zones.any { it.first == draft.zone }) zones else zones + (draft.zone to draft.zone.substringAfterLast('/').replace('_', ' ')),
            draft.zone,
        ) { onChange(draft.copy(zone = it)) }
        SheetNote("Calculated on this device for where the boat is.")
        SheetField("Label", draft.label, "Sun", 40, onSave) { onChange(draft.copy(label = it)) }
    }
}

/**
 * The clock's, position's and moon's setups (the desktop's simple tiles): a label, and one choice:
 * the position's format, the clock's time zone, or the moon's times' zone.
 */
internal object SimpleTiles {
    /** Name, the label's placeholder. */
    val names = mapOf(
        "clock" to "Clock", "position" to "Position", "moon" to "Moon",
        "tidetimes" to "Tide times", "current" to "Current", "tidedepth" to "Depth with tide",
        "sunpath" to "Sun path", "daylight" to "Day and night", "eta" to "Arrival time", "timer" to "Timer",
        "plotter" to "This plotter",
    )
    val placeholders = mapOf(
        "clock" to "Time", "position" to "Position", "moon" to "Moon",
        "tidetimes" to "Tide times", "current" to "Current", "tidedepth" to "Depth with tide",
        "sunpath" to "Sun path", "daylight" to "Day and night", "eta" to "Arrival", "timer" to "Timer",
        "plotter" to "This plotter",
    )
    /** Those whose choice is a time zone, kept as the tile's "zone". */
    fun inZone(type: String) = type == "moon" || type == "sunpath" || type == "daylight"
    /** Those with only a label to set up. */
    private val labelOnly = setOf("tidetimes", "current", "tidedepth", "plotter")
    fun hasChoice(type: String) = type !in labelOnly
    fun isOne(type: String) = type in names
    /**
     * The choice's title, its choices, and whether it's kept as the tile's "zone" (else "shape").
     */
    fun choice(type: String, kept: String): Triple<String, List<Pair<String, String>>, Boolean> = when (type) {
        "position" -> Triple("Show as", listOf("dm" to "Minutes", "dms" to "Seconds", "dd" to "Decimal"), false)
        "eta" -> Triple("When the boat gets to", listOf("final" to "The end of the route", "next" to "The next route point"), false)
        // A timer's length, in seconds, kept as its "seconds".
        "timer" -> Triple("Counts down from", listOf(1, 3, 5, 10, 15, 30, 60).map { m -> (m * 60).toString() to if (m < 60) "$m min" else "1 hour" }, false)
        "clock" -> Triple("Time zone", zones(listOf("" to "This device", "boat" to "Boat's position", "utc" to "UTC"), kept), false)
        else -> Triple("Times shown in", zones(listOf("boat" to "Boat's position", "" to "This device", "utc" to "UTC"), kept), true)
    }
    /** A zone chosen on another screen (the desktop's Choose a zone) stays one of the choices. */
    private fun zones(l: List<Pair<String, String>>, kept: String) =
        if (l.any { it.first == kept }) l else l + (kept to kept.substringAfterLast('/').replace('_', ' '))
    fun note(type: String) = when (type) {
        "clock" -> "Boat's position: from the GPS, the zone where the boat is, ashore or at sea, daylight saving included."
        "moon" -> "Calculated on this device for where the boat is."
        "tidetimes" -> "The next highs and lows at the tide station nearest the boat, within 50 nm."
        "current" -> "The current at the place nearest the boat, within 10 nm: which way and how fast it runs, and when it next turns slack or is strongest."
        "timer" -> "One timer for the boat: every timer tile and screen counts down the same. At zero it sounds like an alarm."
        "sunpath", "daylight" -> "Calculated on this device for where the boat is."
        "plotter" -> "This device: how hard it's working, its memory and storage, and how warm it is."
        "tidedepth" -> "The depth sounder's depth. Move the timeline and it shows the depth then: changed by how much the tide will rise or fall, from the nearest station."
        else -> ""
    }
    /** What a new one starts with. */
    fun usual(type: String) = when (type) { "position" -> "dm"; "moon" -> "boat"; "eta" -> "final"; "timer" -> "300"; else -> "" }
}

@Composable
internal fun SimpleSetupDialog(draft: TileDraft, onChange: (TileDraft) -> Unit, onSave: () -> Unit, onCancel: () -> Unit) {
    val inZone = SimpleTiles.inZone(draft.type)
    val chosen = if (inZone) draft.zone else draft.shape
    val (title, choices, _) = SimpleTiles.choice(draft.type, chosen)
    SetupPage(SimpleTiles.names[draft.type] ?: "", onSave, onCancel) {
        if (SimpleTiles.hasChoice(draft.type)) {
            WordChoices(title, choices, chosen) { onChange(if (inZone) draft.copy(zone = it) else draft.copy(shape = it)) }
        }
        SimpleTiles.note(draft.type).takeIf { it.isNotEmpty() }?.let { SheetNote(it) }
        SheetField("Label", draft.label, SimpleTiles.placeholders[draft.type] ?: "", 40, onSave) { onChange(draft.copy(label = it)) }
    }
}

/** A wind tile's setup: its label, its look, and which wind (the compass shows both). */
@Composable
internal fun WindSetupDialog(
    draft: TileDraft, values: Map<String, JSONObject>, skNames: Boolean, onChange: (TileDraft) -> Unit, onSave: () -> Unit, onCancel: () -> Unit,
) {
    val compass = draft.shape == "compass"
    SetupPage("Wind", onSave, onCancel) {
        PictureChoices(
            "Look",
            listOf("dial" to "Dial", "boat" to "Boat", "half" to "Half dial", "strip" to "Strip", "big" to "Big", "compass" to "Compass"),
            draft.shape.ifEmpty { "dial" }, 3, { onChange(draft.copy(shape = it)) },
        ) { id, m -> LookPicture("wind/$id", m) }
        if (!compass) WordChoices("Wind", listOf("apparent" to "Apparent", "true" to "True", "both" to "Both"), draft.source) {
            onChange(draft.copy(source = it))
        }
        // Who gives each wind: both are on every wind tile, one of them small.
        Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
            val real = trueWind(values)
            SourceLine(values["environment.wind.speedApparent"], "Apparent wind", named = skNames)
            SourceLine(real.speed ?: real.angle, if (real.ground) "True wind over ground" else "True wind", named = skNames)
        }
        AverageChoice(draft, onChange)
        SheetField(
            "Label", draft.label,
            if (compass || draft.source == "both") "Wind" else if (draft.source == "true") "True wind" else "Apparent wind", 40, onSave,
        ) { onChange(draft.copy(label = it)) }
    }
}

private fun spanText(s: Int) = if (s < 3600) "${s / 60} minutes" else "${if (s % 3600 == 0) (s / 3600).toString() else "%.1f".format(java.util.Locale.US, s / 3600.0)} hours"

/**
 * A graph's choices: how often a point is taken (and so how far back the line goes), where the
 * number is, and how many points across.
 */
@Composable
private fun GraphChoices(draft: TileDraft, onChange: (TileDraft) -> Unit) {
    WordChoices("A point every", listOf("1" to "Second", "10" to "10 seconds", "30" to "30 seconds", "60" to "Minute"), draft.every.toString()) {
        onChange(draft.copy(every = it.toInt()))
    }
    SheetNote(
        "Up to the last ${spanText(GraphHistory.POINTS * draft.every)}, from when the app started. Each point is the average over its time.",
    )
    WordChoices("Number", listOf("above" to "Above", "over" to "Over the line", "none" to "None"), draft.number) {
        onChange(draft.copy(number = it))
    }
    WordChoices("Points shown", listOf("0" to "Best fit", "60" to "60", "120" to "120", "360" to "360", "720" to "720"), draft.points.toString()) {
        onChange(draft.copy(points = it.toInt()))
    }
    SheetNote(
        if (draft.points == 0) "Best fit: about one point for every 4 dp across the tile."
        else "The line shows the last ${spanText(draft.points * draft.every)}.",
    )
}

private fun numText(x: Double): String {
    val r = Math.round(x * 100) / 100.0
    return if (r == Math.floor(r)) r.toLong().toString() else r.toString()
}

/** A number typed: kept as typed while it's being typed; each number it reads is passed on. */
@Composable
private fun NumberBox(value: Double, onEdited: (Double) -> Unit, modifier: Modifier = Modifier) {
    var text by remember { mutableStateOf(numText(value)) }
    // Changed from outside (another field, a band added): shown.
    if (text.toDoubleOrNull() != value && text != "-" && text.isNotEmpty() && !text.endsWith(".")) text = numText(value)
    OutlinedTextField(
        text, { t -> text = t.take(12); t.toDoubleOrNull()?.let(onEdited) }, singleLine = true,
        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Decimal, imeAction = ImeAction.Done),
        modifier = modifier.width(110.dp),
    )
}

/**
 * A needle's scale and its colored bands, in the user's units: `scale` is what's set up so far
 * (the draft's, else the kind's start). The first change keeps all of it in the draft.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun NeedleScale(draft: TileDraft, scale: GaugeScale, unit: String, onChange: (TileDraft) -> Unit) {
    fun with(lo: Double = scale.lo, hi: Double = scale.hi, bands: List<Band> = scale.bands) =
        onChange(draft.copy(lo = lo, hi = hi, bands = bands))
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        SheetLabel("Scale")
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            NumberBox(scale.lo, { with(lo = it) })
            Text("to", fontSize = 16.sp, color = Ink)
            NumberBox(scale.hi, { with(hi = it) })
            Text(unit, fontSize = 15.sp, color = Soft)
        }
        SheetLabel("Colored bands")
        scale.bands.forEachIndexed { i, b ->
            FlowRow(verticalArrangement = Arrangement.Center, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                // The band's color: a tap gives the next one.
                val next = mapOf("green" to "yellow", "yellow" to "red", "red" to "green")
                Box(
                    Modifier.width(86.dp).heightIn(min = 48.dp)
                        .background(tk(if (b.c == "red") 0xFFDC2626 else if (b.c == "yellow") 0xFFEAB308 else 0xFF16A34A), RoundedCornerShape(8.dp))
                        .clickable { with(bands = scale.bands.mapIndexed { j, x -> if (j == i) x.copy(c = next[b.c] ?: "green") else x }) },
                    contentAlignment = Alignment.Center,
                ) {
                    Text(
                        if (b.c == "red") "Red" else if (b.c == "yellow") "Yellow" else "Green", fontSize = 16.sp, fontWeight = FontWeight.Bold,
                        color = if (b.c == "yellow") tk(0xFF1B1F24) else tk(0xFFFFFFFF),
                    )
                }
                NumberBox(b.lo, { v -> with(bands = scale.bands.mapIndexed { j, x -> if (j == i) x.copy(lo = v) else x }) })
                Text("to", Modifier.align(Alignment.CenterVertically), fontSize = 16.sp, color = Ink)
                NumberBox(b.hi, { v -> with(bands = scale.bands.mapIndexed { j, x -> if (j == i) x.copy(hi = v) else x }) })
                Box(Modifier.heightIn(min = 48.dp).clickable { with(bands = scale.bands.filterIndexed { j, _ -> j != i }) }.padding(horizontal = 8.dp),
                    contentAlignment = Alignment.Center) {
                    Text("Remove", fontSize = 16.sp, fontWeight = FontWeight.Bold, color = tk(0xFFB42318))
                }
            }
        }
        if (scale.bands.size < 5) {
            DrawerButton("Add a band", ButtonLook.Tonal, {
                // The top fifth of the scale, red, as a start.
                val a = scale.lo + (scale.hi - scale.lo) * 0.8
                with(bands = scale.bands + Band("red", Math.round(a * 100) / 100.0, scale.hi))
            })
        }
    }
}
