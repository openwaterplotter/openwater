package com.openwaterplotter.chartplotter

import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.selection.toggleable
import androidx.compose.ui.semantics.Role
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.calculateStartPadding
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.layout.IntrinsicMeasurable
import androidx.compose.ui.layout.IntrinsicMeasureScope
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.Measurable
import androidx.compose.ui.layout.MeasurePolicy
import androidx.compose.ui.layout.MeasureResult
import androidx.compose.ui.layout.MeasureScope
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInParent
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.zIndex
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.window.Dialog
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.semantics.disabled
import androidx.compose.ui.semantics.semantics
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.runtime.rememberUpdatedState
import android.content.Context
import android.location.LocationManager
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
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
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject
import java.util.Locale

// Settings (docs/09 §9.3, ADR-0006), as the desktop's SettingsPage.qml: sections by task, the
// controls from the core's registry (settings_schema_json: a −/+ stepper for a number, buttons
// for a choice, a switch for on/off) with the desktop's words. Changes apply at once and are
// saved; typed edits have Save and Cancel. Each section ends with its own Advanced. Charts opens
// the chart manager; Connections is a page of its own (ADR-0008).

// The chart's choices on Android while the phone layout is tried out (docs/09
// §9.3, Q24). Kept on the device for now; once settled they move into the core's settings
// (ADR-0006) with the rest.
class ChartPrefs(context: Context) {
    private val prefs = context.getSharedPreferences("chart", Context.MODE_PRIVATE)

    /** The zoom buttons: null for the default (off on a small screen, on otherwise). */
    var zoomButtons by mutableStateOf(
        if (prefs.contains(ZOOM)) prefs.getBoolean(ZOOM, true) else null
    )
        private set

    /**
     * The screen stays on while the app is on it and the device is charging, on any page
     * (on unless turned off; never on battery alone).
     */
    var keepScreenOn by mutableStateOf(prefs.getBoolean(SCREEN_ON, true))
        private set

    fun chooseKeepScreenOn(on: Boolean) {
        keepScreenOn = on
        prefs.edit().putBoolean(SCREEN_ON, on).apply()
    }

    /**
     * What the speed strip showed when this device kept it (older versions), once, for the
     * core's setting "chart.strip" that keeps it now; null when there's none.
     */
    fun takeOldStrip(): String? = prefs.getString(STRIP, null).also {
        if (it != null) prefs.edit().remove(STRIP).apply()
    }

    /** The menu: null for the default (Mini on a phone, Full on a bigger screen). */
    private var miniMenu by mutableStateOf(if (prefs.contains(MINI)) prefs.getBoolean(MINI, true) else null)

    fun miniMenuShown(phone: Boolean) = miniMenu ?: phone

    fun chooseMiniMenu(on: Boolean) {
        miniMenu = on
        prefs.edit().putBoolean(MINI, on).apply()
    }

    /** Dark mode (Theme.darkMode, which MainActivity sets from this): as the phone unless chosen. */
    val darkMode: String get() = prefs.getString(DARK, null) ?: "phone"

    fun chooseDarkMode(mode: String) {
        Theme.darkMode = mode
        prefs.edit().putString(DARK, mode).apply()
    }

    fun zoomButtonsShown(phone: Boolean) = zoomButtons ?: !phone

    fun chooseZoomButtons(on: Boolean) {
        zoomButtons = on
        prefs.edit().putBoolean(ZOOM, on).apply()
    }

    private companion object {
        const val SCREEN_ON = "keep_screen_on"
        const val STRIP = "strip_values"
        const val MINI = "mini_menu"
        const val DARK = "dark_mode"
        const val ZOOM = "zoom_buttons"
    }
}

private val Ink get() = tc(0xFF1B1F24)
private val Soft get() = tc(0xFF5B6670)
private val Dark get() = tc(0xFF1E2A33)
private val Orange get() = tc(0xFFEA580C)
private val PageBg get() = tc(0xFFF4F6F8)
private val ListBg get() = tc(0xFFE9EDF0)

private class Section(val id: String, val title: String, val prefix: String)

private val Sections = listOf(
    Section("boat", "Boat", "boat."),
    Section("connections", "Connections", ""),
    Section("display", "Display", "display."),
    Section("units", "Units", "units."),
    Section("alarms", "Alarms", "alarms."),
    Section("charts", "Charts", ""),
    Section("about", "About", ""),
)

/** Settings this app doesn't act on yet (the screen's own brightness). */
private val NotOnAndroid = setOf("display.brightness")

/** The desktop's words for each setting (the core has only keys). */
private class Words(val title: String, val help: String = "", val zero: String = "", val dependsOn: String = "")

private val SettingWords = mapOf(
    "boat.safety_depth" to Words("Safety depth", "Water shallower than this is marked on the chart. Your draft plus a safety margin."),
    "boat.mast_height" to Words("Mast height", "From the water to the top of your mast, antenna and light included. Bridges and power lines without 3 ft (1 m) to spare are warned about. Not set: no such warnings.", zero = "Not set"),
    "boat.cruise_speed" to Words("Average speed", "Your boat's usual speed. Only used to estimate the time of a route before you follow it; it isn't measured. Once you follow a route, your actual speed is used."),
    "boat.fuel_per_hour" to Words("Fuel burned per hour", "What your boat burns an hour at that speed. Only used to estimate the fuel for a route; it isn't measured. Not set: no fuel estimate is shown.", zero = "Not set"),
    "boat.look_ahead" to Words("Dangers ahead", "While you're moving, watches the water ahead along your course for rocks, wrecks, water shallower than your safety depth, and bridges and power lines too low for your mast, at any zoom. At 4 knots or slower, as in a harbor, land, piers and other structures you can see aren't warned of. It doesn't replace a lookout."),
    "boat.look_ahead_minutes" to Words("Look ahead", "How far ahead to watch, in minutes at your speed.", dependsOn = "boat.look_ahead"),
    "boat.track_spacing" to Words("Track point spacing", "A recorded track gets a point each time your boat has moved this far. Closer gives a finer track and bigger files."),
    "boat.look_ahead_width" to Words("Watch width", "How far either side of your course line.", dependsOn = "boat.look_ahead"),
    "alarms.ships" to Words("Ships passing close", "While you're moving, warns when a ship sending AIS will pass close, if both of you hold your course and speed."),
    "alarms.beacons" to Words("Rescue beacons", "Warns whenever a rescue beacon is heard by AIS: MOB devices, SARTs and EPIRBs, moving or not. A beacon being tested isn't warned of."),
    "alarms.ships_distance" to Words("Closer than", "How close a ship may pass before you're warned.", dependsOn = "alarms.ships"),
    "alarms.ships_minutes" to Words("Within", "How far ahead to look, in minutes.", dependsOn = "alarms.ships"),
    "units.depth" to Words("Depth", "Soundings, contours and the safety depth. With fathoms, the safety depth and your mast are in feet."),
    "units.fuel" to Words("Fuel", "Fuel estimates and the fuel burned per hour."),
    "units.temperature" to Words("Temperature", "Water, air, engine and cabin temperatures on the dashboard. Oil and other engine pressures go with it: psi with Fahrenheit, bar with Celsius."),
    "units.pressure" to Words("Air pressure", "The barometer on the dashboard. An hPa is the same as a millibar. Until you choose, it's inHg with Fahrenheit and hPa with Celsius."),
    "units.time" to Words("Time of day", "How times are written everywhere: the clock, sunrise and sunset, tides, the timeline, arrival times. \"Like this device\" follows its regional settings."),
    "units.speed" to Words("Speed and distance", "Knots go with nautical miles, mph with miles, km/h with kilometers."),
    "display.palette" to Words("Colors", "Day for sunlight. Dusk and Night are dark, so the screen doesn't dazzle; Night is dim and red, to keep your night vision."),
    "display.show_zoom" to Words("Show the zoom level", "Under the chart's buttons, e.g. \"Zoom 12.4\". Useful when reporting a problem with the chart."),
    "display.time_return_minutes" to Words("Return to now", "The time slider goes back to now after this long without a touch."),
)

private val ChoiceWords = mapOf(
    "metres" to "Meters", "feet" to "Feet", "fathoms" to "Fathoms",
    "knots" to "Knots", "kmh" to "km/h", "mph" to "mph",
    "gallons" to "Gallons", "liters" to "Liters",
    "fahrenheit" to "Fahrenheit (°F)", "celsius" to "Celsius (°C)",
    "hpa" to "hPa", "inhg" to "inHg", "mmhg" to "mmHg",
    "device" to "Like this device", "24h" to "24-hour (14:30)", "12h" to "12-hour (2:30 PM)",
    "day" to "Day", "dusk" to "Dusk", "night" to "Night",
)

@Composable
fun SettingsPage(
    prefs: ChartPrefs,
    phone: Boolean,
    schema: JSONArray,
    settings: JSONObject,
    state: JSONObject,
    send: (JSONObject) -> Unit,
    // What the phone's bars take of the page's edges.
    room: PaddingValues,
    // A section asked for from the notification's Settings: opened, then cleared.
    asked: OpenAsked,
    // The chart's view for the bug report's "Map" row; null: no chart yet.
    mapLine: String?,
    onOpenCharts: () -> Unit,
) {
    var section by rememberSaveable { mutableStateOf("boat") }
    // On a narrow screen, the list, then a section's page over it (Back returns to the list).
    var open by rememberSaveable { mutableStateOf(false) }
    LaunchedEffect(asked.section) {
        asked.section?.let { section = it; open = true; asked.section = null }
    }
    fun choose(id: String) {
        // Charts isn't a page of settings: it opens the chart manager.
        if (id == "charts") onOpenCharts() else { section = id; open = true }
    }
    fun set(key: String, value: Any) = send(JSONObject().put("cmd", "settings_set").put("key", key).put("value", value))
    BoxWithConstraints(Modifier.fillMaxSize().background(PageBg)) {
        val wide = maxWidth >= 600.dp
        BackHandler(enabled = !wide && open) { open = false }
        val list: @Composable (Modifier) -> Unit = { mod ->
            Column(mod.background(ListBg).padding(room.part(end = !wide, bottom = false)).verticalScroll(rememberScrollState()).padding(top = 12.dp, bottom = room.calculateBottomPadding())) {
                Text("Settings", Modifier.padding(start = 16.dp, bottom = 8.dp), fontSize = 22.sp, fontWeight = FontWeight.Bold, color = Ink)
                for (s in Sections) {
                    val picked = wide && section == s.id
                    Box(
                        Modifier.fillMaxWidth().height(56.dp).background(if (picked) tc(0xFFFFFFFF) else Color.Transparent)
                            .clickable { choose(s.id) }.padding(horizontal = 16.dp),
                        contentAlignment = Alignment.CenterStart,
                    ) {
                        Text(s.title, fontSize = 17.sp, fontWeight = if (picked) FontWeight.Bold else null, color = Ink)
                    }
                }
            }
        }
        val content: @Composable (Modifier) -> Unit = { mod ->
            val current = Sections.first { it.id == section }
            val scroll = rememberScrollState()
            Column(
                mod.padding(room.part(start = !wide, bottom = false)).verticalScroll(scroll).padding(horizontal = 20.dp, vertical = 16.dp)
                    .padding(bottom = room.calculateBottomPadding()),
                verticalArrangement = Arrangement.spacedBy(14.dp),
            ) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    if (!wide) IconButton(onClick = { open = false }) { Icon(AppIcons.Back, contentDescription = "Back", tint = Ink) }
                    Text(current.title, fontSize = 22.sp, fontWeight = FontWeight.Bold, color = Ink)
                }
                Column(Modifier.widthIn(max = 640.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
                    when (section) {
                        "connections" -> ConnectionsSection(state, settings, scroll, send)
                        "about" -> AboutSection(state, settings, mapLine, send)
                        "alarms" -> AlarmsSection(schema, settings, state, ::set, send)
                        // Dangers ahead and its distances are with the alarms.
                        else -> SchemaSection(current.prefix, schema, settings, ::set, send, skip = DangersAhead.toSet()) {
                            if (section == "display") ChartPrefsRows(prefs, phone)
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
}

// ---- A section of settings from the schema: those under `prefix`, then the Advanced ones behind
// a button. ----

@Composable
private fun SchemaSection(
    prefix: String,
    schema: JSONArray,
    settings: JSONObject,
    set: (String, Any) -> Unit,
    send: (JSONObject) -> Unit,
    skip: Set<String> = emptySet(),
    extra: @Composable () -> Unit,
) {
    val context = LocalContext.current
    val units = Units(settings, context)
    var advanced by remember(prefix) { mutableStateOf(false) }
    val defs = (0 until schema.length()).map { schema.getJSONObject(it) }
        .filter { it.optString("key").startsWith(prefix) && it.optString("key") in SettingWords && it.optString("key") !in NotOnAndroid && it.optString("key") !in skip }
    for (d in defs.filter { !it.optBoolean("advanced") }) SettingRow(d, settings, units, set, send)
    extra()
    val more = defs.filter { it.optBoolean("advanced") }
    if (more.isNotEmpty()) {
        Text(
            if (advanced) "Hide advanced" else "Advanced",
            Modifier.clickable { advanced = !advanced }.padding(vertical = 8.dp),
            fontSize = 16.sp, fontWeight = FontWeight.Bold, color = Orange,
        )
        if (advanced) for (d in more) SettingRow(d, settings, units, set, send)
    }
}

/**
 * A setting's title (with Reset when it isn't the default), help, and control; grayed while
 * the setting it depends on is off. Not `enabled`: shown faded and can't be changed (the alarms
 * while Alarms is off, so it's seen what they'd do).
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun SettingRow(
    def: JSONObject, settings: JSONObject, units: Units, set: (String, Any) -> Unit, send: (JSONObject) -> Unit,
    enabled: Boolean = true,
    // Said under the help, in the warning's colors: why it can't warn now.
    note: String = "",
) {
    val key = def.optString("key")
    val words = SettingWords[key] ?: return
    val default = def.opt("default")
    val value = if (settings.has(key)) settings.get(key) else default
    val isDefault = value.toString() == default.toString()
    val active = words.dependsOn.isEmpty() || settings.settingOn(words.dependsOn)
    Column(
        Modifier.fillMaxWidth().alpha(if (enabled) 1f else 0.45f).then(if (enabled) Modifier else Modifier.semantics { disabled() })
            .background(tc(0xFFFFFFFF), RoundedCornerShape(10.dp)).padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(words.title, Modifier.weight(1f), fontSize = 17.sp, fontWeight = FontWeight.Bold, color = if (active) Ink else Soft)
            if (!isDefault && enabled) {
                Text("Reset", Modifier.clickable { send(JSONObject().put("cmd", "settings_reset").put("key", key)) }.padding(6.dp),
                    fontSize = 14.sp, color = Orange)
            }
        }
        if (words.help.isNotEmpty()) Text(words.help, fontSize = 14.sp, color = Soft, lineHeight = 19.sp)
        if (note.isNotEmpty()) Text(
            note, Modifier.fillMaxWidth().background(tc(0xFFFDF0C4), RoundedCornerShape(8.dp)).padding(horizontal = 10.dp, vertical = 8.dp),
            fontSize = 14.sp, color = tc(0xFF3D2D00), lineHeight = 19.sp,
        )
        when (def.optString("type")) {
            "number" -> {
                val saved = (value as? Number)?.toDouble() ?: def.optDouble("default", 0.0)
                // The value last sent, until the core's settings say it back: held down, the
                // button steps every 0.1 s, faster than the settings come back (every 0.2 s), so
                // each step goes on from the last one rather than from what's saved.
                var sent by remember(key) { mutableStateOf<Double?>(null) }
                LaunchedEffect(saved) { if (sent == saved) sent = null }
                val v = sent ?: saved
                fun stepBy(direction: Int) {
                    val next = stepNumber(def, sent ?: saved, units, direction)
                    sent = next
                    set(key, next)
                }
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    StepButton("−") { if (enabled) stepBy(-1) }
                    Text(
                        if (v == 0.0 && words.zero.isNotEmpty()) words.zero else numberText(def, v, units),
                        Modifier.width(120.dp), fontSize = 20.sp, fontWeight = FontWeight.Bold, color = Ink,
                        textAlign = androidx.compose.ui.text.style.TextAlign.Center,
                    )
                    StepButton("+") { if (enabled) stepBy(1) }
                }
            }
            "choice" -> FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                val choices = def.optJSONArray("choices") ?: JSONArray()
                // Air pressure goes with the temperature until a unit is chosen ("with_temperature"):
                // no button of its own, the unit that gives is the filled one.
                val following = if (value == "with_temperature") units.airPressureSymbol else null
                for (i in 0 until choices.length()) {
                    val c = choices.getString(i)
                    if (c == "with_temperature") continue
                    val word = ChoiceWords[c] ?: c
                    ChoiceChip(word, if (following != null) word == following else value == c) { if (enabled) set(key, c) }
                }
            }
            "bool" -> OnOff(value == true, enabled) { set(key, it) }
        }
    }
}

/** The value in the shown unit, as the core writes it for both apps. */
private fun numberText(def: JSONObject, v: Double, units: Units): String =
    units.setting(def.optString("key"), def.optString("unit"), v)

/**
 * One −/+ step: lengths, speeds and fuel step in the shown unit and land on a round value there
 * (the core decides, as on the desktop); the rest by the registry's step. Kept within its limits.
 */
private fun stepNumber(def: JSONObject, value: Double, units: Units, direction: Int): Double =
    units.step(def.optString("key"), def.optString("unit"), value, direction, def.optDouble("step", 1.0))
        .coerceIn(def.optDouble("min", -Double.MAX_VALUE), def.optDouble("max", Double.MAX_VALUE))

/** A round − or + button; held down, it keeps stepping (a 50 ft mast is 50 taps otherwise). */
@Composable
private fun StepButton(text: String, onStep: () -> Unit) {
    val scope = rememberCoroutineScope()
    // The gesture below is set up once: it calls the latest onStep, not the first one (each holds
    // the value of its time, so every tap after the first would set the same value).
    val step by rememberUpdatedState(onStep)
    var repeat: Job? by remember { mutableStateOf(null) }
    Box(
        Modifier.size(48.dp).border(1.5.dp, Dark, CircleShape).pointerInput(Unit) {
            awaitEachGesture {
                awaitFirstDown()
                step()
                repeat = scope.launch {
                    delay(450)
                    while (true) { step(); delay(100) }
                }
                do {
                    val e = awaitPointerEvent()
                } while (e.changes.any { it.pressed })
                repeat?.cancel()
            }
        },
        contentAlignment = Alignment.Center,
    ) { Text(text, fontSize = 22.sp, color = Dark) }
}

@Composable
internal fun ChoiceChip(text: String, chosen: Boolean, onClick: () -> Unit) {
    Box(
        Modifier.heightIn(min = 48.dp).widthIn(min = 96.dp)
            .background(if (chosen) Dark else tc(0xFFFFFFFF), RoundedCornerShape(8.dp))
            .border(1.5.dp, Dark, RoundedCornerShape(8.dp)).clickable(onClick = onClick).padding(horizontal = 14.dp),
        contentAlignment = Alignment.Center,
    ) { Text(text, fontSize = 16.sp, color = if (chosen) tc(0xFFFFFFFF) else Dark) }
}

@Composable
private fun OnOff(on: Boolean, enabled: Boolean = true, onChange: (Boolean) -> Unit) =
    Switch(checked = on, onCheckedChange = onChange, enabled = enabled, colors = switchColors())

/** The chart choices kept on this device (the phone layout's, Q24), under Display. */
@Composable
private fun ChartPrefsRows(prefs: ChartPrefs, phone: Boolean) {
    Column(
        Modifier.fillMaxWidth().background(tc(0xFFFFFFFF), RoundedCornerShape(10.dp))
            .toggleable(prefs.keepScreenOn, role = Role.Switch) { prefs.chooseKeepScreenOn(it) }.padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text("Keep the screen on while charging", Modifier.weight(1f), fontSize = 17.sp, fontWeight = FontWeight.Bold, color = Ink)
            Switch(checked = prefs.keepScreenOn, onCheckedChange = null, colors = switchColors())
        }
        Text("While OpenWater is open. On battery, the screen turns off as usual.", fontSize = 15.sp, color = Soft)
    }
    Column(
        Modifier.fillMaxWidth().background(tc(0xFFFFFFFF), RoundedCornerShape(10.dp)).padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Text("Dark mode", fontSize = 17.sp, fontWeight = FontWeight.Bold, color = Ink)
        // Only for Day (and at Night a white picture would dazzle).
        if (Theme.palette != "day") Text("Dusk and Night are already dark.", fontSize = 15.sp, color = Soft)
        else Row(Modifier.selectableGroup()) {
            for ((name, mode) in listOf("Same as phone" to "phone", "Light" to "light", "Dark" to "dark")) PictureChoice(
                name, Theme.darkMode == mode, { prefs.chooseDarkMode(mode) }, Modifier.weight(1f, fill = false).widthIn(max = 132.dp), Role.RadioButton,
            ) { DarkPicture(mode, it) }
        }
    }
    Column(
        Modifier.fillMaxWidth().background(tc(0xFFFFFFFF), RoundedCornerShape(10.dp)).padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Text("Menu", fontSize = 17.sp, fontWeight = FontWeight.Bold, color = Ink)
        Row(Modifier.selectableGroup()) {
            for ((name, mini) in listOf("Full" to false, "Mini" to true)) PictureChoice(
                name, prefs.miniMenuShown(phone) == mini, { prefs.chooseMiniMenu(mini) }, Modifier.width(132.dp), Role.RadioButton,
            ) { MenuPicture(mini, it) }
        }
    }
    Column(
        Modifier.fillMaxWidth().background(tc(0xFFFFFFFF), RoundedCornerShape(10.dp)).padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text("Zoom buttons", Modifier.weight(1f), fontSize = 17.sp, fontWeight = FontWeight.Bold, color = Ink)
            OnOff(prefs.zoomButtonsShown(phone)) { prefs.chooseZoomButtons(it) }
        }
    }
}

// ---- Alarms: this device's Alarms switch, what keeps OpenWater running off
// screen now (each with a way to turn it off), then the alarms themselves, faded while Alarms is
// off. The anchor alarm, the timer and a track aren't set here: they keep running while they're
// on, whatever Alarms says (the core's state.background). ----

@Composable
private fun AlarmsSection(schema: JSONArray, settings: JSONObject, state: JSONObject, set: (String, Any) -> Unit, send: (JSONObject) -> Unit) {
    val context = LocalContext.current
    val units = Units(settings, context)
    val on = settings.settingOn("alarms.on")
    val defs = (0 until schema.length()).map { schema.getJSONObject(it) }.associateBy { it.optString("key") }
    val list = state.optJSONArray("background")
    val reasons = (0 until (list?.length() ?: 0)).map { list!!.optString(it) }
    var raiseAsked by remember { mutableStateOf(false) }
    var stopAsked by remember { mutableStateOf(false) }
    if (raiseAsked) Dialog(onDismissRequest = { raiseAsked = false }) {
        RaiseAnchorDialog(onRaise = {
            send(JSONObject().put("cmd", "anchor_raise"))
            raiseAsked = false
        }, onCancel = { raiseAsked = false })
    }
    Column(
        Modifier.fillMaxWidth().background(tc(0xFFFFFFFF), RoundedCornerShape(10.dp))
            .toggleable(on, role = Role.Switch) { set("alarms.on", it) }.padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text("Alarms", Modifier.weight(1f), fontSize = 17.sp, fontWeight = FontWeight.Bold, color = Ink)
            Switch(checked = on, onCheckedChange = null, colors = switchColors())
        }
        Text(AlarmsHelp, fontSize = 15.sp, color = Soft)
    }
    // Alarms sound without notifications (CoreService plays them); what's missing is the
    // notification saying what sounds, with Silence, while the app is out of sight. Only where an
    // alarm can sound on this device: its Alarms on, or the anchor or timer being watched.
    val notifications by allowedNow(::notificationsAllowed)
    val allowNotifications = rememberAllowNotifications()
    if (!notifications && (on || reasons.isNotEmpty())) Column(
        Modifier.fillMaxWidth().background(tc(0xFFFDF0C4), RoundedCornerShape(10.dp)).padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
            Icon(AppIcons.Warn, contentDescription = null, tint = tc(0xFF6B4E00))
            Text(
                "Notifications are off. Alarms still sound, but while you're in another app they can't show what's wrong or be silenced from the notification.",
                fontSize = 15.sp, color = tc(0xFF3D2D00),
            )
        }
        BarButton("Allow notifications", null, Dark, allowNotifications)
    }
    if (!on && "anchor" in reasons) Row(
        Modifier.fillMaxWidth().background(tc(0xFFFDF0C4), RoundedCornerShape(10.dp)).padding(14.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(AppIcons.Warn, contentDescription = null, tint = tc(0xFF6B4E00))
        Text("OpenWater will keep running off screen to monitor the anchor.", fontSize = 15.sp, color = tc(0xFF3D2D00))
    }
    // Only with something to list: over "No monitoring active" it misleads.
    if (reasons.isNotEmpty()) Text("Currently monitoring when off screen", fontSize = 15.sp, fontWeight = FontWeight.Bold, color = Soft)
    Column(Modifier.fillMaxWidth().background(tc(0xFFFFFFFF), RoundedCornerShape(10.dp)).padding(horizontal = 14.dp, vertical = 4.dp)) {
        if (reasons.isEmpty()) Text("No monitoring active. OpenWater will fully stop when off screen.", Modifier.padding(vertical = 12.dp), fontSize = 16.sp, color = Ink)
        for (r in reasons) {
            val timer = state.optJSONObject("timer")
            when (r) {
                "mob" -> RunningRow("Crew overboard", "Keeping the way back", "Cancel") { send(JSONObject().put("cmd", "mob_cancel")) }
                "anchor" -> RunningRow("Anchor alarm", "Watching the boat", "Turn off") { raiseAsked = true }
                "timer" -> RunningRow("Timer", if (timer?.optBoolean("done") == true) "At zero" else "Counting down", "Reset") {
                    send(JSONObject().put("cmd", "timer_reset"))
                }
                "test" -> RunningRow("Test alarm", testWords(state.optJSONObject("alarm_test")), "Stop") {
                    send(JSONObject().put("cmd", "alarm_test_stop"))
                }
                "track" -> RunningRow("Recording a track", if (stopAsked) "Tap again to stop and save it" else "", if (stopAsked) "Stop and save" else "Stop") {
                    if (!stopAsked) stopAsked = true
                    else {
                        send(JSONObject().put("cmd", "track_stop").put("utc_offset_min", utcOffsetMin()))
                        stopAsked = false
                    }
                }
                "ships" -> RunningRow("Ships passing close", "Watching ships on AIS")
                "beacons" -> RunningRow("Rescue beacons", "Listening for beacons on AIS")
                "dangers" -> RunningRow("Dangers ahead", "Watching the water ahead on your charts")
            }
        }
    }
    Text(if (on) "Alarms" else "Off with Alarms", fontSize = 15.sp, fontWeight = FontWeight.Bold, color = Soft)
    // Why one can't warn now: no AIS has come in, or no charts.
    val noAis = if (state.optBoolean("ais_heard")) "" else "AIS not detected. This feature requires an AIS receiver on one of your connections."
    val noCharts = if ((state.optJSONObject("charts")?.optInt("installed_count") ?: 0) > 0) "" else "There are no charts on this device yet, so this can't warn you."
    val aheadCharts = when (state.optJSONObject("ahead")?.optJSONObject("charts")?.optString("detail")) {
        "less" -> "The chart where you are is less detailed than others you can download, so this may miss small dangers."
        "none" -> "There's no chart where you are, so this can't warn you."
        else -> ""
    }
    fun value(key: String) = settings.settingNumber(key)
    fun shown(key: String, v: Double = value(key)) = defs[key]?.let { numberText(it, v, units) } ?: ""
    var adjusting by remember { mutableStateOf<List<String>?>(null) }
    // Dangers ahead first: it needs only charts, while most boats have no AIS.
    AlarmCard("boat.look_ahead", settings, on, set, noCharts.ifEmpty { aheadCharts },
        "${shown("boat.look_ahead_minutes")} ahead, ${shown("boat.look_ahead_width")} either side") { adjusting = DangersAhead.drop(1) }
    AlarmCard("alarms.ships", settings, on, set, noAis,
        "Closer than ${shown("alarms.ships_distance")}, within ${shown("alarms.ships_minutes")}") { adjusting = ShipsClose }
    AlarmCard("alarms.beacons", settings, on, set, noAis)
    // Test: the alarm in 5 s, so it can be heard off screen and the volume set.
    val test = state.optJSONObject("alarm_test")
    Column(
        Modifier.fillMaxWidth().background(tc(0xFFFFFFFF), RoundedCornerShape(10.dp)).padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Text("Test the alarm", fontSize = 17.sp, fontWeight = FontWeight.Bold, color = Ink)
        Text(
            "Sounds an alarm in 5 seconds. Leave OpenWater or turn off the screen to hear it as you would a real one, " +
                "and set your phone's alarm volume so you'll hear it on board.",
            fontSize = 14.sp, color = Soft, lineHeight = 19.sp,
        )
        Box(
            Modifier.heightIn(min = 48.dp).border(1.5.dp, Dark, RoundedCornerShape(24.dp))
                .clickable(role = Role.Button) {
                    send(JSONObject().put("cmd", if (test == null) "alarm_test" else "alarm_test_stop"))
                }.padding(horizontal = 18.dp),
            contentAlignment = Alignment.Center,
        ) { Text(if (test == null) "Test" else "Stop the test", fontSize = 15.sp, fontWeight = FontWeight.Bold, color = Dark) }
        if (test != null) Text(testWords(test), fontSize = 15.sp, color = Ink)
    }
    adjusting?.let { keys ->
        val title = SettingWords[if (keys == ShipsClose) "alarms.ships" else "boat.look_ahead"]?.title ?: ""
        AdjustDialog(title, keys == ShipsClose, keys.mapNotNull { defs[it] }, ::value, units, onSave = { changed ->
            for ((k, v) in changed) set(k, v)
            adjusting = null
        }, onCancel = { adjusting = null })
    }
    Text("The anchor alarm, the timer and a track keep running while they're on, with Alarms on or off.", fontSize = 15.sp, color = Soft)
}

/**
 * What an alarm's numbers mean, drawn (the mock-ups on the canvas, page bg):
 * for ships, the distance around the boat a ship's path comes inside; for dangers ahead, the
 * area watched ahead of the boat, with a rock in it. In the chart's colors.
 */
@Composable
private fun AdjustPicture(ships: Boolean) {
    Canvas(Modifier.fillMaxWidth().aspectRatio(328f / 130f).clip(RoundedCornerShape(12.dp))) {
        val u = size.width / 328f
        val dash = PathEffect.dashPathEffect(floatArrayOf(6 * u, 5 * u))
        // The boat's arrow, its bow at (x, y), pointing up.
        fun boat(x: Float, y: Float) = Path().apply {
            moveTo(x * u, y * u)
            lineTo((x + 13) * u, (y + 36) * u)
            lineTo(x * u, (y + 28) * u)
            lineTo((x - 13) * u, (y + 36) * u)
            close()
        }
        drawRect(tm(0xFFCFE2F1))
        if (ships) {
            drawCircle(tc(0xFFEA580C), 44 * u, Offset(110 * u, 70 * u), style = Stroke(2.5f * u, pathEffect = dash))
            drawPath(boat(110f, 48f), tm(0xFFE0201B))
            // A ship coming in from the right, its path passing inside.
            drawLine(tm(0xFF1E2A33), Offset(236 * u, 46 * u), Offset(126 * u, 84 * u), 2.5f * u, pathEffect = dash)
            rotate(-110f, Offset(250 * u, 40 * u)) { drawPath(boat(250f, 22f), tm(0xFF1E2A33)) }
        } else {
            drawPath(Path().apply {
                moveTo(256 * u, 0f)
                cubicTo(240 * u, 40 * u, 290 * u, 70 * u, 266 * u, 130 * u)
                lineTo(328 * u, 130 * u); lineTo(328 * u, 0f); close()
            }, tm(0xFFE4D5A3))
            drawRect(tc(0xFFEA580C).copy(alpha = 0.12f), Offset(76 * u, 42 * u), androidx.compose.ui.geometry.Size(160 * u, 46 * u))
            drawRect(
                tc(0xFFEA580C), Offset(76 * u, 42 * u), androidx.compose.ui.geometry.Size(160 * u, 46 * u),
                style = Stroke(2f * u, pathEffect = dash),
            )
            rotate(90f, Offset(56 * u, 65 * u)) { drawPath(boat(56f, 47f), tm(0xFFE0201B)) }
            // A rock in the way.
            drawCircle(tm(0xFFE0201B), 9 * u, Offset(200 * u, 60 * u), style = Stroke(2.5f * u))
            drawLine(tm(0xFF1E2A33), Offset(195 * u, 60 * u), Offset(205 * u, 60 * u), 2f * u)
            drawLine(tm(0xFF1E2A33), Offset(200 * u, 55 * u), Offset(200 * u, 65 * u), 2f * u)
        }
    }
}

/** The test alarm now: counting down, or sounding. */
private fun testWords(test: JSONObject?): String {
    if (test == null) return ""
    if (test.optBoolean("sounding")) return "Sounding now"
    return "Sounds in ${kotlin.math.ceil(test.optDouble("left_s")).toInt()} s"
}

/**
 * Dangers ahead's settings, shown in Alarms rather than Boat: the switch,
 * then its distances (Adjust).
 */
private val DangersAhead = listOf("boat.look_ahead", "boat.look_ahead_minutes", "boat.look_ahead_width")

/** Ships passing close's distances (Adjust). */
private val ShipsClose = listOf("alarms.ships_distance", "alarms.ships_minutes")

/**
 * One alarm: its name and switch, what it does, its values now and Adjust (none for the rescue
 * beacons, which have nothing to set), and why it can't warn now (`note`). Faded and not
 * changeable while this device's Alarms is off.
 */
@Composable
private fun AlarmCard(
    key: String, settings: JSONObject, alarmsOn: Boolean, set: (String, Any) -> Unit, note: String,
    values: String = "", onAdjust: (() -> Unit)? = null,
) {
    val words = SettingWords[key] ?: return
    val on = settings.settingOn(key)
    Column(
        Modifier.fillMaxWidth().alpha(if (alarmsOn) 1f else 0.45f).then(if (alarmsOn) Modifier else Modifier.semantics { disabled() })
            .background(tc(0xFFFFFFFF), RoundedCornerShape(10.dp)).padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(words.title, Modifier.weight(1f), fontSize = 17.sp, fontWeight = FontWeight.Bold, color = Ink)
            OnOff(on, alarmsOn) { set(key, it) }
        }
        if (words.help.isNotEmpty()) Text(words.help, fontSize = 14.sp, color = Soft, lineHeight = 19.sp)
        if (alarmsOn && on && note.isNotEmpty()) Text(
            note, Modifier.fillMaxWidth().background(tc(0xFFFDF0C4), RoundedCornerShape(8.dp)).padding(horizontal = 10.dp, vertical = 8.dp),
            fontSize = 14.sp, color = tc(0xFF3D2D00), lineHeight = 19.sp,
        )
        if (values.isNotEmpty()) Text(values, fontSize = 15.sp, color = if (on) Ink else Soft)
        if (onAdjust != null) Box(
            Modifier.heightIn(min = 48.dp).border(1.5.dp, Dark, RoundedCornerShape(24.dp))
                .clickable(enabled = alarmsOn, role = Role.Button, onClick = onAdjust).padding(horizontal = 18.dp),
            contentAlignment = Alignment.Center,
        ) { Text("Adjust", fontSize = 15.sp, fontWeight = FontWeight.Bold, color = Dark) }
    }
}

/**
 * An alarm's numbers, each with − and +; Save keeps them, Cancel, Back or a tap outside drop
 * them, as every typed edit does.
 */
@Composable
private fun AdjustDialog(
    title: String, ships: Boolean, defs: List<JSONObject>, value: (String) -> Double, units: Units,
    onSave: (Map<String, Double>) -> Unit, onCancel: () -> Unit,
) {
    val draft = remember { mutableStateMapOf<String, Double>().apply { for (d in defs) put(d.optString("key"), value(d.optString("key"))) } }
    Dialog(onDismissRequest = onCancel) {
        DashDialog(title) {
            AdjustPicture(ships)
            for (d in defs) {
                val key = d.optString("key")
                val words = SettingWords[key] ?: continue
                val v = draft[key] ?: 0.0
                Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    Text(words.title, fontSize = 17.sp, fontWeight = FontWeight.Bold, color = Ink)
                    if (words.help.isNotEmpty()) Text(words.help, fontSize = 14.sp, color = Soft, lineHeight = 19.sp)
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                        StepButton("−") { draft[key] = stepNumber(d, draft[key] ?: v, units, -1) }
                        Text(
                            numberText(d, v, units), Modifier.width(120.dp), fontSize = 20.sp, fontWeight = FontWeight.Bold, color = Ink,
                            textAlign = androidx.compose.ui.text.style.TextAlign.Center,
                        )
                        StepButton("+") { draft[key] = stepNumber(d, draft[key] ?: v, units, 1) }
                    }
                }
            }
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                BarButton("Save", Dark, tc(0xFFFFFFFF), {
                    onSave(draft.filter { (k, v) -> v != value(k) })
                })
                BarButton("Cancel", null, Ink, onCancel, bold = false)
            }
        }
    }
}

/** The words under Alarms, here and in the first run's question. */
internal const val AlarmsHelp = "Alarms require OpenWater to keep running when off screen. This uses battery."

/**
 * One thing keeping OpenWater running, and a button to end it (none for the alarms: their
 * switches are below).
 */
@Composable
private fun RunningRow(title: String, sub: String, action: String? = null, onAction: () -> Unit = {}) {
    Row(Modifier.fillMaxWidth().heightIn(min = 56.dp).padding(vertical = 6.dp), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f)) {
            Text(title, fontSize = 16.sp, color = Ink)
            if (sub.isNotEmpty()) Text(sub, fontSize = 14.sp, color = Soft)
        }
        if (action != null) Box(
            Modifier.heightIn(min = 48.dp).border(1.5.dp, Dark, RoundedCornerShape(24.dp)).clickable(onClick = onAction)
                .padding(horizontal = 16.dp),
            contentAlignment = Alignment.Center,
        ) { Text(action, fontSize = 15.sp, fontWeight = FontWeight.Bold, color = Dark) }
    }
}

// ---- About ----

// ---- Connections (ADR-0008): the boat network, the list in the order it's used, Find
// connections and Add by address, as the desktop's. ----

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun ConnectionsSection(state: JSONObject, settings: JSONObject, scroll: ScrollState, send: (JSONObject) -> Unit) {
    val net = state.optJSONObject("network") ?: JSONObject()
    val wifi = net.optJSONArray("wifi")
    // The Wi-Fi this device is on now ("" when on none, or its name isn't known).
    val here = if (wifi != null && wifi.length() > 0) wifi.optString(0) else ""
    val onWifi = wifi != null && wifi.length() > 0
    // On neither Wi-Fi nor a cable: mobile data only, or nothing.
    val noLocal = net.optBoolean("no_local")
    // Off the boat network, the page is read-only: one button to make this network the boat's.
    val unlocked = net.optBoolean("trusted")
    // Android gives the Wi-Fi's name only with location allowed and Location on.
    val location by allowedNow(::locationAllowed)
    val locationOn by allowedNow { it.getSystemService(LocationManager::class.java)?.isLocationEnabled != false }
    // One for the page: only this device's GPS card shows it.
    val context = LocalContext.current
    val allowLocation = rememberAllowLocation { startCoreService(context) }
    var openId by remember { mutableStateOf("") }
    var adding by remember { mutableStateOf(false) }
    var finding by remember { mutableStateOf(false) }
    // Find looks while its panel is open, and stops when it closes, however it closes.
    DisposableEffect(finding) {
        if (finding) send(JSONObject().put("cmd", "connections_find"))
        onDispose { if (finding) send(JSONObject().put("cmd", "connections_find_stop")) }
    }
    // Find and Add open at the end of the page: into view, and again with each one found (below
    // the edge of a phone, Find would seem to do nothing). Past the menu, as the
    // page's end is. (The end moves when they've been laid out: two frames.)
    val found = if (finding) state.optJSONObject("find")?.optJSONArray("found")?.length() ?: 0 else 0
    LaunchedEffect(finding, adding, found) {
        if (!finding && !adding) return@LaunchedEffect
        repeat(2) { withFrameNanos {} }
        scroll.animateScrollTo(scroll.maxValue)
    }

    if (onWifi) {
        Column(
            Modifier.fillMaxWidth().background(if (unlocked) tc(0xFFFFFFFF) else tc(0xFFFFF6DD), RoundedCornerShape(10.dp))
                .border(1.dp, if (unlocked) tc(0x22000000) else tc(0xFFE0A100), RoundedCornerShape(10.dp)).padding(14.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            val boat = net.optString("boat_wifi").takeIf { !net.isNull("boat_wifi") } ?: ""
            Text(
                when {
                    here.isEmpty() -> "This device won't say which Wi-Fi it's on"
                    unlocked -> "On your boat network, “$here”"
                    boat.isNotEmpty() -> "“$here” isn't your boat network"
                    else -> "No boat network yet"
                },
                fontSize = 16.sp, fontWeight = FontWeight.Bold, color = Ink,
            )
            Text(
                when {
                    here.isEmpty() && !location -> "Allow location (This device's GPS, below), so OpenWater can tell your boat's Wi-Fi from a marina's."
                    here.isEmpty() && !locationOn -> "Turn on Location in Android's settings, so OpenWater can tell your boat's Wi-Fi from a marina's."
                    // Both given: the name not read yet, or a network that hides it.
                    here.isEmpty() -> "OpenWater can tell your boat's Wi-Fi from a marina's only by its name."
                    unlocked -> "Boat data is accepted from your designated boat Wi-Fi connection only."
                    else -> (if (boat.isNotEmpty()) "Your boat network is “$boat”. " else "") +
                        "Connections can only be set up and used on your boat network, so other networks, like a marina's, can't send this device data."
                },
                fontSize = 14.sp, color = Soft,
            )
            if (!unlocked && here.isNotEmpty()) {
                BarButton("Make “$here” my boat network", Dark, tc(0xFFFFFFFF), { send(JSONObject().put("cmd", "boat_wifi_trust")) })
            }
        }
    }

    if (noLocal) Column(
        Modifier.fillMaxWidth().background(tc(0xFFFFF6DD), RoundedCornerShape(10.dp))
            .border(1.dp, tc(0xFFE0A100), RoundedCornerShape(10.dp)).padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Text("Not on Wi-Fi", fontSize = 16.sp, fontWeight = FontWeight.Bold, color = Ink)
        Text("Join your boat's Wi-Fi to use your connections. Boat data never uses mobile data.", fontSize = 14.sp, color = Soft)
    }

    // Downloads, not boat data: here as it's about what this device is on.
    val metered = settings.settingOn("downloads.metered")
    Column(
        Modifier.fillMaxWidth().background(tc(0xFFFFFFFF), RoundedCornerShape(10.dp))
            .toggleable(metered, role = Role.Switch) {
                send(JSONObject().put("cmd", "settings_set").put("key", "downloads.metered").put("value", it))
            }.padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text("Mobile data for charts and weather", Modifier.weight(1f).padding(end = 12.dp), fontSize = 17.sp, fontWeight = FontWeight.Bold, color = Ink)
            Switch(checked = metered, onCheckedChange = null, colors = switchColors())
        }
        Text(
            "Also for hotspots with a data limit. When off, they wait for Wi-Fi, or ask first. Never used for boat data.",
            fontSize = 14.sp, color = Soft,
        )
    }

    Text("Your connections", fontSize = 18.sp, fontWeight = FontWeight.Bold, color = Ink)
    Text("Higher ones are used first.", fontSize = 14.sp, color = Soft)
    val list = state.optJSONArray("connection_list").objects()
    val statuses = state.optJSONArray("connections").objects()
    // gpsd and USB devices: only while something's there (a row saying "not running" means
    // nothing to most sailors; a USB GPS is rare on a phone). Each USB device seen before has
    // a card of its own; the USB place's shows the others.
    val shown = list.filter { e ->
        val id = e.optString("id")
        when (e.optString("type")) {
            "gpsd", "usb_device" -> e.optBoolean("present") || statuses.any { it.optString("id") == id }
            "usb_gps" -> statuses.any { it.optString("id").startsWith("$id/") }
            else -> true
        }
    }
    // ---- Dragging a card by its grip (as the desktop's, rather than Move up and Move down):
    // it follows the finger at once, the others slide aside
    // to show where it would go, and letting go moves it there. Only on the boat network. ----
    var dragFrom by remember { mutableStateOf(-1) }
    var dragDy by remember { mutableStateOf(0f) }
    val tops = remember { mutableStateMapOf<Int, Float>() }
    val heights = remember { mutableStateMapOf<Int, Float>() }
    val gap = with(LocalDensity.current) { 10.dp.toPx() }
    // Where the dragged card would go if let go now: the card its middle is over.
    fun dropTarget(): Int {
        if (dragFrom < 0) return -1
        val middle = (tops[dragFrom] ?: 0f) + (heights[dragFrom] ?: 0f) / 2 + dragDy
        var to = dragFrom
        for (j in shown.indices) {
            if (j == dragFrom) continue
            val mid = (tops[j] ?: 0f) + (heights[j] ?: 0f) / 2
            if (j > dragFrom && middle > mid) to = j
            if (j < dragFrom && middle < mid && to == dragFrom) to = j
        }
        return to
    }
    val dragTo = dropTarget()
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        for ((i, e) in shown.withIndex()) {
            val id = e.optString("id")
            val st = statuses.firstOrNull { it.optString("id") == id }
            val network = isNetworkConnection(e)
            val step = (heights[dragFrom] ?: 0f) + gap
            // The dragged card under the finger; the ones it passes, a step the other way.
            val shift = when {
                dragFrom < 0 -> 0f
                i == dragFrom -> dragDy
                dragFrom < dragTo && i > dragFrom && i <= dragTo -> -step
                dragTo < dragFrom && i >= dragTo && i < dragFrom -> step
                else -> 0f
            }
            ConnectionCard(
                e, st, unlocked || !network, open = openId == id,
                noLocation = e.optString("type") == "device_gps" && !location,
                onAllowLocation = allowLocation,
                onOpen = { if (network && unlocked) openId = if (openId == id) "" else id },
                send = send,
                onClosed = { openId = "" },
                grip = unlocked,
                onGrip = { dy ->
                    when (dy) {
                        null -> {
                            // Let go: moved by as many places in the whole list (gpsd and the USB
                            // GPS may be there, not shown) as it went among the shown ones.
                            val to = dropTarget()
                            if (to >= 0 && to != dragFrom) {
                                val ids = list.map { it.optString("id") }
                                val by = ids.indexOf(shown[to].optString("id")) - ids.indexOf(id)
                                send(JSONObject().put("cmd", "connection_move").put("id", id).put("by", by))
                            }
                            dragFrom = -1
                            dragDy = 0f
                        }
                        else -> {
                            if (dragFrom != i) { dragFrom = i; dragDy = 0f }
                            dragDy += dy
                        }
                    }
                },
                modifier = Modifier
                    .onGloballyPositioned { tops[i] = it.positionInParent().y; heights[i] = it.size.height.toFloat() }
                    .graphicsLayer { translationY = shift; shadowElevation = if (i == dragFrom) 12f else 0f }
                    .zIndex(if (i == dragFrom) 1f else 0f),
            )
        }
    }
    if (shown.isEmpty()) Text("None yet.", fontSize = 15.sp, color = Soft)
    // A connection given for testing: first, not saved.
    statuses.filter { it.optString("id") == "manual" }.forEach {
        Text("Also used first, until the app is closed: ${it.optString("label")}. ${statusWords(it)}", fontSize = 14.sp, color = Soft)
    }

    if (unlocked || (!onWifi && !noLocal)) {
        FlowRow(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            BarButton("Find connections", Dark, tc(0xFFFFFFFF), { finding = true; adding = false })
            BarButton("Add by address", null, Dark, { adding = true; finding = false })
        }
        if (finding) FindPanel(state, send) { finding = false }
        if (adding) AddPanel(send) { adding = false }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun ConnectionCard(
    e: JSONObject,
    st: JSONObject?,
    editable: Boolean,
    open: Boolean,
    onOpen: () -> Unit,
    send: (JSONObject) -> Unit,
    onClosed: () -> Unit,
    grip: Boolean,
    onGrip: (Float?) -> Unit,
    modifier: Modifier = Modifier,
    noLocation: Boolean = false,
    onAllowLocation: () -> Unit = {},
) {
    val id = e.optString("id")
    // `noLocation`: this device's GPS without location allowed, shown off, its switch grayed,
    // with the one button that asks (Permissions.kt).
    val on = e.optBoolean("on", true) && !noLocation
    val status = st?.optString("status") ?: ""
    // Green receiving; red when something's wrong; gray: off, not there, or waiting.
    val dot = when {
        !on || st == null -> tk(0xFF9AA5AE)
        status == "receiving" -> tk(0xFF2F9E44)
        status == "retrying" || status == "refused" || status == "cert_changed" -> tk(0xFFD92D20)
        status == "silent" -> tk(0xFFE0A100)
        else -> tk(0xFF9AA5AE)
    }
    // The grip's handler always reaches the card's own entry, though the list moves under it.
    val gripNow by rememberUpdatedState(onGrip)
    Row(
        modifier.fillMaxWidth().height(IntrinsicSize.Min).background(tc(0xFFFFFFFF), RoundedCornerShape(10.dp))
            .border(if (open) 2.dp else 1.dp, if (open) Dark else tc(0x22000000), RoundedCornerShape(10.dp)),
    ) {
        // The grip: two columns of dots, the usual sign of "drag me", the card's full height and a
        // finger wide. A drag on it moves the card at once (no long press).
        Box(
            Modifier.width(44.dp).fillMaxHeight().then(
                if (grip) Modifier.pointerInput(Unit) {
                    detectVerticalDragGestures(
                        onDragEnd = { gripNow(null) },
                        onDragCancel = { gripNow(null) },
                    ) { change, dy -> change.consume(); gripNow(dy) }
                } else Modifier
            ),
            contentAlignment = Alignment.Center,
        ) {
            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                repeat(3) {
                    Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                        repeat(2) { Box(Modifier.size(5.dp).background(if (grip) tc(0xFF9AA5AE) else tc(0xFFD5DBE0), CircleShape)) }
                    }
                }
            }
        }
    Column(
        Modifier.weight(1f).padding(top = 12.dp, end = 12.dp, bottom = 12.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.size(12.dp).background(dot, CircleShape))
            Spacer(Modifier.width(10.dp))
            Column(Modifier.weight(1f).clickable(onClick = onOpen)) {
                Text(entryTitle(e, st), fontSize = 16.sp, fontWeight = FontWeight.Bold, color = Ink)
                Text(if (noLocation) "Location isn't allowed" else entryNote(e, st), fontSize = 14.sp, color = Soft)
            }
            OnOff(on, enabled = !noLocation) { if (editable) send(JSONObject().put("cmd", "connection_set").put("id", id).put("on", it)) }
        }
        if (noLocation) BarButton("Allow location", null, Dark, onAllowLocation)
        st?.let { s ->
            if (s.optString("status") == "refused") BarButton("Ask again", null, Dark, { send(JSONObject().put("cmd", "connection_ask_again").put("id", id)) })
            if (s.optString("status") == "cert_changed") BarButton("Trust it", null, Dark, { send(JSONObject().put("cmd", "connection_trust_server").put("id", id)) })
        }
        if (open) {
            // Changes kept only with Save (or Enter); Cancel or closing puts back what's saved.
            var host by remember(id) { mutableStateOf(e.optString("host")) }
            var port by remember(id) { mutableStateOf(e.optInt("port").takeIf { it > 0 }?.toString() ?: "") }
            var name by remember(id) { mutableStateOf(e.optString("name")) }
            fun save() {
                val p = port.toIntOrNull() ?: return
                send(JSONObject().put("cmd", "connection_set").put("id", id).put("host", host.trim()).put("port", p).put("name", name.trim()))
                onClosed()
            }
            if (!e.optString("type").endsWith("_udp")) Field("Address", host, KeyboardType.Uri, ::save) { host = it }
            Field("Port", port, KeyboardType.Number, ::save) { port = it.filter(Char::isDigit) }
            Field("Name (optional)", name, KeyboardType.Text, ::save) { name = it }
            ButtonsApart(
                {
                    BarButton("Save", Dark, tc(0xFFFFFFFF), ::save)
                    BarButton("Cancel", null, Dark, onClosed)
                },
                { BarButton("Remove", null, tc(0xFFB42318), { send(JSONObject().put("cmd", "connection_remove").put("id", id)); onClosed() }) },
            )
        }
    }
    }
}

/**
 * [buttons] from the left and [apart] at the right edge, below them where they don't fit side by
 * side (a small phone, larger text). Not a FlowRow with a weight on the last button: at some
 * widths that leaves the button out.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun ButtonsApart(buttons: @Composable () -> Unit, apart: @Composable () -> Unit) {
    Layout({
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) { buttons() }
        Box { apart() }
    }, measurePolicy = ApartPolicy)
}

/**
 * [ButtonsApart]'s measuring. The card takes its height from its children's intrinsic heights, and
 * a layout's own default would take each child to be as wide as the card: always one below the other.
 */
private object ApartPolicy : MeasurePolicy {
    private val Gap = 8.dp

    private fun IntrinsicMeasureScope.wide(parts: List<IntrinsicMeasurable>) =
        parts.sumOf { it.maxIntrinsicWidth(Constraints.Infinity) } + Gap.roundToPx()

    override fun MeasureScope.measure(measurables: List<Measurable>, constraints: Constraints): MeasureResult {
        val beside = wide(measurables) <= constraints.maxWidth
        val (l, r) = measurables.map { it.measure(constraints.copy(minWidth = 0, minHeight = 0)) }
        val below = if (beside) 0 else l.height + Gap.roundToPx()
        return layout(constraints.maxWidth, maxOf(l.height, below + r.height)) {
            l.placeRelative(0, 0)
            r.placeRelative(constraints.maxWidth - r.width, below)
        }
    }

    override fun IntrinsicMeasureScope.minIntrinsicHeight(measurables: List<IntrinsicMeasurable>, width: Int): Int {
        val (l, r) = measurables.map { it.minIntrinsicHeight(width) }
        return if (wide(measurables) <= width) maxOf(l, r) else l + Gap.roundToPx() + r
    }

    override fun IntrinsicMeasureScope.maxIntrinsicHeight(measurables: List<IntrinsicMeasurable>, width: Int) =
        minIntrinsicHeight(measurables, width)

    override fun IntrinsicMeasureScope.minIntrinsicWidth(measurables: List<IntrinsicMeasurable>, height: Int) =
        measurables.maxOf { it.minIntrinsicWidth(height) }

    override fun IntrinsicMeasureScope.maxIntrinsicWidth(measurables: List<IntrinsicMeasurable>, height: Int) = wide(measurables)
}

@Composable
private fun Field(label: String, value: String, keyboard: KeyboardType, onDone: () -> Unit, onChange: (String) -> Unit) {
    OutlinedTextField(
        value, onChange, label = { Text(label) }, singleLine = true,
        keyboardOptions = KeyboardOptions(keyboardType = keyboard, imeAction = ImeAction.Done),
        keyboardActions = KeyboardActions(onDone = { onDone() }),
        modifier = Modifier.fillMaxWidth(),
    )
}

/** What's happening, in plain words: when receiving, what it's sending. */
internal fun statusWords(c: JSONObject): String {
    val unit = when {
        c.optString("kind") == "signalk" -> " update" to " updates"
        c.optBoolean("nmea2000") -> " message" to " messages"
        else -> " sentence" to " sentences"
    }
    val rate = Math.round(c.optDouble("rate", 0.0))
    val err = c.optString("last_error").takeIf { !c.isNull("last_error") && it.isNotEmpty() }
    return when (c.optString("status")) {
        "receiving" -> "Receiving " + (listWords(c.optJSONArray("data")).ifEmpty { "data" }) +
            (if (rate >= 1) ", $rate" + (if (rate == 1L) unit.first else unit.second) + " a second" else "") +
            (c.optLong("bad_sentences").takeIf { it > 0 }?.let { " ($it damaged)" } ?: "")
        "silent" -> "Connected, but no data"
        "retrying" -> (err ?: "Can't connect.") + " Trying again…"
        "waiting" -> err ?: "Waiting to connect to your boat network"
        "refused" -> err ?: "The Signal K server said no."
        "cert_changed" -> err ?: "The Signal K server doesn't match the one first connected to."
        else -> "Connecting…"
    }
}

/** ["position", "depth", "AIS"] → "position, depth and AIS". */
internal fun listWords(a: JSONArray?): String {
    val items = (0 until (a?.length() ?: 0)).map { a!!.getString(it) }
    return when (items.size) {
        0 -> ""
        1 -> items[0]
        else -> items.dropLast(1).joinToString(", ") + " and " + items.last()
    }
}

private fun entryTitle(e: JSONObject, st: JSONObject?): String = when {
    e.optString("type").let { it == "usb_gps" || it == "usb_device" } && st != null -> st.optString("label")
    e.optString("type") == "usb_device" && e.optString("name").isNotBlank() -> e.optString("name")
    else -> e.optString("label")
}

private fun entryNote(e: JSONObject, st: JSONObject?): String {
    val type = e.optString("type")
    val named = e.optString("name").isNotBlank()
    val protocol = if (st?.optBoolean("nmea2000") == true || type.startsWith("nmea2000")) "NMEA 2000" else "NMEA 0183"
    val host = e.optString("host")
    val port = e.optInt("port")
    val where = when {
        type.endsWith("_tcp") -> (if (named) "$protocol from " else "From ") + "$host, port $port"
        type == "signalk" -> (if (named) "Signal K at " else "") + "$host, port $port" + (if (st?.optBoolean("encrypted") == true) ", encrypted" else "")
        type.endsWith("_udp") -> (if (named) "$protocol broadcast" else "Broadcast") +
            (st?.optString("address")?.takeIf { !st.isNull("address") && it.isNotEmpty() }?.let { " from " + it.removePrefix("udp from ") } ?: " to everyone") + ", port $port"
        else -> st?.optString("address")?.takeIf { !st.isNull("address") } ?: ""
    }
    // gpsd has it: its data comes through gpsd's card (FR-GPS-008).
    if (e.optBoolean("used_by_gpsd")) return "Read through gpsd"
    if (!e.optBoolean("on", true)) return (if (where.isNotEmpty()) "$where · " else "") + "Off"
    if (st == null) return if (type == "usb_gps") "Not plugged in" else "Starting…"
    // There's nothing for this device's own to connect to.
    if (type == "device_gps" && st.optString("status").let { it == "connecting" || it == "silent" }) return "Waiting for a GPS signal"
    return (if (where.isNotEmpty()) "$where · " else "") + statusWords(st)
}

/** A connection in the list that's over the network (boat data on the boat's only). */
internal fun isNetworkConnection(e: JSONObject): Boolean =
    e.optString("type").let { it.endsWith("_tcp") || it.endsWith("_udp") || it == "signalk" }

/**
 * What Find found (find.rs): what it is, where (and what it sends: `sent`), and the command that
 * adds it.
 */
internal fun foundTitle(f: JSONObject): String = when {
    f.optString("kind") == "signalk" -> "Signal K server"
    f.optString("kind") == "nmea2000" || f.optBoolean("nmea2000") -> "NMEA 2000 gateway"
    else -> "NMEA 0183 gateway"
}

internal fun foundWhere(f: JSONObject, sent: Boolean = true): String {
    val sends = listWords(f.optJSONArray("data")).let { if (it.isEmpty() || !sent) "" else ": $it" }
    val host = f.optString("host")
    val where = if (host == "localhost") "this device" else f.optString("name").takeIf { it.isNotEmpty() }?.let { "$it ($host)" } ?: host
    return (if (host == "localhost" || f.optString("name").isNotEmpty()) "On " else "At ") + "$where, port ${f.optInt("port")}$sends"
}

internal fun addFound(f: JSONObject): JSONObject {
    val cmd = JSONObject().put("cmd", "connection_add").put("host", f.optString("host")).put("port", f.optInt("port"))
    if (f.optString("kind") == "signalk") cmd.put("name", f.optString("name")).put("kind", "signalk")
    else if (f.optString("kind") == "nmea2000" || f.optBoolean("nmea2000")) cmd.put("kind", "nmea2000")
    return cmd
}

/**
 * Find connections (ADR-0008 §3): what answered, each with Add beside its
 * words; Look again; Cancel while it's looking, Done once it has.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun FindPanel(state: JSONObject, send: (JSONObject) -> Unit, onDone: () -> Unit) {
    val find = state.optJSONObject("find") ?: JSONObject()
    val found = find.optJSONArray("found").objects()
    val active = find.optBoolean("active")
    Column(
        Modifier.fillMaxWidth().background(ListBg, RoundedCornerShape(10.dp)).padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Text("Find connections", fontSize = 17.sp, fontWeight = FontWeight.Bold, color = Ink)
        Text(
            when {
                active && found.isEmpty() -> "Looking on your boat network…"
                active -> "Still looking…"
                found.isEmpty() -> "Nothing found. Is the device on, and on this Wi-Fi? You can also add it by its address."
                else -> "Found:"
            },
            fontSize = 14.sp, color = Soft,
        )
        for (f in found) {
            Row(
                Modifier.fillMaxWidth().background(tc(0xFFFFFFFF), RoundedCornerShape(8.dp)).padding(10.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Column(Modifier.weight(1f)) {
                    Text(foundTitle(f), fontSize = 16.sp, fontWeight = FontWeight.Bold, color = Ink)
                    Text(foundWhere(f), fontSize = 14.sp, color = Soft)
                }
                BarButton("Add", Dark, tc(0xFFFFFFFF), { send(addFound(f)) })
            }
        }
        FlowRow(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            if (!active) BarButton("Look again", Dark, tc(0xFFFFFFFF), { send(JSONObject().put("cmd", "connections_find")) })
            BarButton(if (active) "Cancel" else "Done", null, Dark, onDone)
        }
    }
}

/**
 * Add by address: a gateway or multiplexer at an address and port, or a Signal K server; the
 * protocol first, its usual port with it.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun AddPanel(send: (JSONObject) -> Unit, onClose: () -> Unit) {
    val usual = mapOf("nmea0183" to "10110", "nmea2000" to "1457", "signalk" to "3000")
    var kind by remember { mutableStateOf("nmea0183") }
    var host by remember { mutableStateOf("") }
    var port by remember { mutableStateOf("10110") }
    var name by remember { mutableStateOf("") }
    fun choose(k: String) {
        if (port.isEmpty() || port == usual[kind]) port = usual[k] ?: ""
        kind = k
    }
    val ready = host.isNotBlank() && (port.toIntOrNull() ?: 0) > 0
    fun add() {
        if (!ready) return
        val cmd = JSONObject().put("cmd", "connection_add").put("host", host.trim()).put("port", port.toInt()).put("name", name.trim())
        if (kind != "nmea0183") cmd.put("kind", kind)
        send(cmd)
        onClose()
    }
    Column(
        Modifier.fillMaxWidth().background(ListBg, RoundedCornerShape(10.dp)).padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Text("Add by address", fontSize = 17.sp, fontWeight = FontWeight.Bold, color = Ink)
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            ChoiceChip("NMEA 0183 gateway", kind == "nmea0183") { choose("nmea0183") }
            ChoiceChip("NMEA 2000 gateway", kind == "nmea2000") { choose("nmea2000") }
            ChoiceChip("Signal K server", kind == "signalk") { choose("signalk") }
        }
        Text(
            when (kind) {
                "signalk" -> "A Signal K server on the boat, often a Raspberry Pi running OpenPlotter. Its address is the Pi's, e.g. 10.10.10.1 or openplotter.local; the port is usually 3000. If the server asks, approve OpenWater on its own page, under Security, then Access Requests."
                "nmea2000" -> "A gateway on the boat's NMEA 2000 network, such as a Yacht Devices YDWG-02 or YDEN-02, sending over Wi-Fi or Ethernet. In the gateway's settings, set one of its servers to the RAW protocol; then type the gateway's address (e.g. 192.168.4.1) and that server's port (1457 in its manual)."
                else -> "A multiplexer, Wi-Fi gateway or AIS transponder sending NMEA 0183 over Wi-Fi or Ethernet. Its address is in its manual or its settings page, e.g. 192.168.4.1; the port is usually 10110."
            },
            fontSize = 13.sp, color = Soft,
        )
        Field("Address", host, KeyboardType.Uri, ::add) { host = it }
        Field("Port", port, KeyboardType.Number, ::add) { port = it.filter(Char::isDigit) }
        Field("Name (optional)", name, KeyboardType.Text, ::add) { name = it }
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            BarButton("Add", if (ready) Dark else tc(0xFFC3CBD2), tc(0xFFFFFFFF), ::add)
            BarButton("Cancel", null, Dark, onClose)
        }
    }
}

