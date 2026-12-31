package com.openwaterplotter.chartplotter

import androidx.compose.ui.graphics.luminance
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.awaitHorizontalTouchSlopOrCancellation
import androidx.compose.foundation.gestures.horizontalDrag
import androidx.compose.ui.input.pointer.positionChange
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.wrapContentSize
import androidx.compose.foundation.systemGestureExclusion
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.animation.core.animateFloat
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.draw.shadow
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.zIndex
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject
import uniffi.chartcore_uniffi.unitLine
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min

// The Dashboard page (docs/10 §10.12; FR-DAT-011), as the desktop's DashboardPage.qml: the
// user's dashboards, each a grid of cells about 1 cm across holding tiles. Swipe or use the
// arrows to switch between them; a tap shows the controls. Saved by the core (setting
// "dashboards.list"); with nothing saved, a Default dashboard is made for the screen (a chart and
// what the boat sends) and the Anchoring one.
//
// Sizes here are in dp, as the desktop's are in its logical pixels; the cells come from the
// screen's real size (its dots an inch), so a cell is about 1 cm on a phone and a tablet alike.
//
// `key(dashId/tileId)` keeps each tile's composition while it moves.

private val TileInk = 0xFF1B1F24
private val TileSoft = 0xFF5B6670

@Composable
internal fun DashboardPage(
    settings: JSONObject, boatValues: JSONArray, send: (JSONObject) -> Unit,
    // The timeline (a tile), told whether a chart beside it shows the wind.
    timeline: @Composable (Boolean) -> Unit,
    chartFeed: DashFeed,
    // Editing, shared with the tools in the menu's place (EditTools).
    editor: DashEditor,
    // The color behind its tiles, for the edges of the screen around it.
    onEdge: (androidx.compose.ui.graphics.Color) -> Unit = {},
    // The dashboards made while none is saved, for Storage (AppViewModel.dashMade).
    onMade: (List<JSONObject>) -> Unit = {},
) {
    val context = LocalContext.current
    val density = LocalDensity.current
    // dp a millimetre: the screen's own dots an inch (Android's dp is only nominal); a screen
    // that reports nonsense gets Android's 160 dp an inch.
    val dpPerMm = remember {
        val m = context.resources.displayMetrics
        val d = m.xdpi / 25.4f / m.density
        if (d > 2f && d < 20f) d else 160f / 25.4f
    }
    fun set(key: String, value: Any) = send(JSONObject().put("cmd", "settings_set").put("key", key).put("value", value))

    // The boat's numbers, most useful first, for the Default's column; their names, kept with
    // each tile, for when a value isn't being sent.
    val values = remember(boatValues.toString()) { boatValues.objects().associateBy { it.optString("path") } }
    // What the tiles show of them: none while the timeline shows another time, as if the
    // connection had dropped, never what the boat sends now as if it were then (docs/10 §10.7).
    // The setups still list what the boat sends.
    val notNow = chartFeed.timeOffset != 0.0
    val shownValues = if (notNow) emptyMap() else values
    val skNames = settings.settingOn("dashboards.signalk_names")
    val boatPaths = values.values.filter { it.optString("kind") != "text" }.map { it.optString("path") }
    val kept = remember(boatPaths.joinToString(",")) {
        Triple(
            boatPaths,
            values.values.associate { it.optString("path") to it.optString("name") },
            values.values.filter { it.shortName().isNotEmpty() }.associate { it.optString("path") to it.shortName() },
        )
    }
    val savedJson = settings.settingArray("dashboards.list")?.toString() ?: ""
    // A change just saved, shown until the core's settings have it (a moment), so a tile let go
    // doesn't jump back first: the list as it was when saved, and the dashboard as changed.
    var pending by remember { mutableStateOf<Pair<String, JSONObject>?>(null) }
    LaunchedEffect(savedJson) { if (pending?.first != savedJson) pending = null }
    val shownPending = pending?.takeIf { it.first == savedJson }
    val saved = settings.settingArray("dashboards.list").objects()
    val units = DashUnits(settings)
    // The one shown: the last one shown on this device, else the first.
    val shownSetting = settings.settingText("dashboards.shown")
    var currentId by remember { mutableStateOf(shownSetting) }
    LaunchedEffect(shownSetting) { if (shownSetting.isNotEmpty()) currentId = shownSetting }
    var controlsShown by remember { mutableStateOf(false) }
    var pokes by remember { mutableStateOf(0) }
    // Unlocked: editing (docs/10 §10.12). Leaving the page locks it.
    val editing = editor.editing
    androidx.compose.runtime.DisposableEffect(editor) {
        onDispose { editor.editing = false; editor.picked = ""; editor.hasTile = false; editor.act = {} }
    }
    var renameOpen by remember { mutableStateOf(false) }
    // A chart tile being set up (its id), in edit mode.
    var chartSetupId by remember { mutableStateOf("") }
    // The tools' More, its New dashboard and Hide, and Style; and a tile just removed, for Undo.
    var moreOpen by remember { mutableStateOf(false) }
    var removed by remember { mutableStateOf<Removed?>(null) }
    LaunchedEffect(removed) { if (removed != null) { delay(10_000); removed = null } }
    var styleOpen by remember { mutableStateOf(false) }
    var newAsked by remember { mutableStateOf(false) }
    var hideAsked by remember { mutableStateOf(false) }
    // Adding a tile: at the cell tapped, or (the Add tool) wherever it fits; the tile being set
    // up, and the value list open for it.
    var addOpen by remember { mutableStateOf(false) }
    var addAt by remember { mutableStateOf<Pair<Int, Int>?>(null) }
    fun closeAdd() {
        addOpen = false
        addAt = null
    }
    var draft by remember { mutableStateOf<TileDraft?>(null) }
    var choosingValue by remember { mutableStateOf(false) }
    // The list of time zones open, for the clock, sun or moon tile being set up.
    var choosingZone by remember { mutableStateOf(false) }
    // One of a bars tile's values being set up (its own dialog over the Bars one).
    var barEdit by remember { mutableStateOf<BarEdit?>(null) }
    // The anchor tile's questions: raise the anchor, or where to drop it.
    var raiseAsked by remember { mutableStateOf(false) }
    var anchorTyping by remember { mutableStateOf(false) }
    var anchorAdjusting by remember { mutableStateOf<AnchorAdjusting?>(null) }
    // Resetting lows and highs (the desktop's): the tiles showing them marked, a
    // tap on one asks (path to name) to reset it.
    var resetting by remember { mutableStateOf(false) }
    // Move view: a dashboard bigger than the screen, the part shown chosen.
    var viewPicking by remember { mutableStateOf(false) }
    var resetAsk by remember { mutableStateOf<Pair<String, String>?>(null) }
    // A drag while editing: where it would put the tile.
    var wanted by remember { mutableStateOf<Wanted?>(null) }
    fun poke() { if (!editing) { controlsShown = true; pokes++ } }
    // Getting started's Edit dashboard (the desktop's): the controls come up with
    // the padlock glowing and a word to tap it, so the user learns where editing is.
    var lockHint by remember { mutableStateOf(false) }
    fun showLock() { lockHint = true; poke() }
    LaunchedEffect(pokes) { if (controlsShown) { delay(if (lockHint) 12000 else 4000); controlsShown = false } }
    LaunchedEffect(controlsShown) { if (!controlsShown) lockHint = false }
    // The menu's Dashboard tapped while here (ChartPage's `pick`).
    // (Only taps since the page opened: coming back to it doesn't show them.)
    val askedBefore = remember { editor.controlsAsked }
    LaunchedEffect(editor.controlsAsked) { if (editor.controlsAsked != askedBefore) { resetting = false; poke() } }
    LaunchedEffect(editing) {
        controlsShown = false
        resetting = false
        editor.picked = ""
        moreOpen = false
        removed = null
        if (editing) chartFeed.onCardClose?.invoke()
    }

    // What a value was set up with, by value (setting dashboards.remembered), so the next tile for
    // it starts with those answers.
    val remembered = runCatching { JSONObject(settings.settingText("dashboards.remembered").ifEmpty { "{}" }) }.getOrDefault(JSONObject())
    /** Several answers in one write, so none is lost (a bars tile's values, each its own). */
    fun rememberAll(byKey: Map<String, JSONObject>) {
        val all = JSONObject(remembered.toString())
        for ((k, answers) in byKey) {
            val mine = all.optJSONObject(k) ?: JSONObject()
            answers.keys().forEach { mine.put(it, answers.get(it)) }
            all.put(k, mine)
        }
        set("dashboards.remembered", all.toString())
    }
    fun rememberAnswers(path: String, answers: JSONObject) {
        val all = JSONObject(remembered.toString())
        val mine = all.optJSONObject(path) ?: JSONObject()
        answers.keys().forEach { mine.put(it, answers.get(it)) }
        set("dashboards.remembered", all.put(path, mine).toString())
    }

    BoxWithConstraints(Modifier.fillMaxSize().clipToBounds()) {
        val pageW = maxWidth.value
        val pageH = maxHeight.value
        // Every dashboard; until one is saved, the Default made for this screen and Anchoring.
        // (The Default's grid is the screen's at the usual spacing.)
        val screenAtUsual = DashLayout.grid(max(1f, pageW - 6f), max(1f, pageH - 6f), dpPerMm)
        val allDashes = saved.ifEmpty {
            listOf(DashLayout.makeDefault(screenAtUsual.cols, screenAtUsual.rows, kept.first, kept.second, kept.third), DashLayout.anchoringDashboard())
        }.map { d -> shownPending?.second?.takeIf { it.optString("id") == d.optString("id") } ?: d }
        androidx.compose.runtime.SideEffect { if (saved.isEmpty()) onMade(allDashes) }
        // The ones that swipe: hidden ones are left out (were they all hidden, all of them).
        val dashes = allDashes.filter { !it.optBoolean("hidden") }.ifEmpty { allDashes }
        val index = max(0, dashes.indexOfFirst { it.optString("id") == currentId })
        val dash = dashes[index]
        val style = dash.optJSONObject("style") ?: JSONObject()
        fun styleNumber(key: String, otherwise: Float, low: Float, high: Float): Float =
            (style.opt(key) as? Number)?.toFloat()?.coerceIn(low, high) ?: otherwise
        // The dashboard's style, for all its tiles: colors light or dark
        // (dusk's in the day too), full or short labels ("SOG"), the layout standard or far (for
        // reading across a cockpit: larger names), where names and numbers sit, the space between
        // tiles, their border and corners.
        val tilePalette = if (style.optString("colors") == "dark" && Theme.ui == "day") "dusk" else Theme.ui
        val shortLabels = style.optString("labels") == "short"
        val far = style.optString("layout") == "far"
        fun alignOf(a: String) = if (a == "left" || a == "right") a else "center"
        val labelAlign = alignOf(style.optString("labelAlign"))
        val valueAlign = alignOf(style.optString("valueAlign"))
        val gap = styleNumber("gap", 6f, 0f, 36f)
        val tileBorder = styleNumber("border", 1f, 0f, 6f)
        val tileRadius = styleNumber("radius", 10f, 0f, 30f)
        val asTiles = style.optString("background") == "tiles"
        // Or the picture chosen on Style → Picture, on the Different color where it doesn't cover.
        val backgroundPicture = if (style.optString("background") == "picture") pictureFile(chartFeed.picturesDir, style.optString("picture")) else null
        val pageColor = tcIn(if (asTiles) 0xFFFFFFFF else 0xFFE6EAEE, tilePalette)
        LaunchedEffect(pageColor) { onEdge(pageColor) }
        LaunchedEffect(dash.optString("id")) { editor.picked = ""; moreOpen = false }
        // Set in from the page's edges by as much as a tile is from its cell's.
        val pad = gap / 2
        val screen = DashLayout.grid(max(1f, pageW - 2 * pad), max(1f, pageH - 2 * pad), dpPerMm)
        val layout = DashLayout.layoutOf(dash)
        val tiles = layout?.optJSONArray("tiles").objects()
        val cells = tiles.mapNotNull { Cells.of(it) }
        // What's been changed on each chart itself (its wind, its own layers), by tile. A dashboard
        // opens as it was set up, so these aren't saved: they go with another
        // dashboard or page, and while editing, which shows what's saved.
        val chartsNow = remember(dash.optString("id")) { mutableStateMapOf<String, Map<String, Boolean>>() }
        LaunchedEffect(editing, chartsNow) { if (editing) chartsNow.clear() }
        val windHere = tiles.any {
            it.optString("type") == "chart" && (chartsNow[it.optString("id")]?.get("wind") ?: tileShows(it, "wind", chartFeed.phone))
        }
        // How far back the timeline may go: as far as this dashboard's graphs' lines go back.
        val historyBack = run {
            tiles.filter { it.optString("type") == "number" && it.optString("shape") == "graph" }.maxOfOrNull { t ->
                val every = t.optInt("every", 10).takeIf { it in GraphHistory.EVERY } ?: 10
                (chartFeed.graphs.ring(t.optString("path"), every).size - 1).coerceAtLeast(0) * every.toDouble()
            } ?: 0.0
        }
        LaunchedEffect(historyBack) { chartFeed.graphs.back = historyBack }
        androidx.compose.runtime.DisposableEffect(Unit) { onDispose { chartFeed.graphs.back = 0.0 } }
        // A dashboard smaller than the screen with "Fill the screen": its tiles stretched to the
        // screen's edges while locked (editing shows it as made); a bigger one is all there, past
        // the screen's edges, from its offset.
        val stretched = !editing && style.optString("size") == "fill" && DashLayout.stretches(screen, layout)
        val grid = if (stretched) DashLayout.stretchedGrid(screen, layout) else DashLayout.fullGrid(screen, layout)
        val offsets = settings.settingObject("dashboards.offsets") ?: JSONObject()
        // Editing shows the whole dashboard (below), so from its top left corner.
        val (ox, oy) = if (editing) 0 to 0 else DashLayout.clampOffset(offsets.optJSONArray(dash.optString("id")), grid, screen)

        fun show(i: Int) {
            val n = dashes.size
            val d = dashes[((i % n) + n) % n]
            currentId = d.optString("id")
            set("dashboards.shown", currentId)
        }

        // ---- Changing a dashboard (edit mode): each change is saved at once, so closing the app
        // while unlocked keeps it (docs/10 §10.6). ----
        fun saveDashList(list: List<JSONObject>) {
            val out = JSONArray()
            list.forEach { out.put(JSONObject(it.toString()).apply { remove("made") }) }
            set("dashboards.list", out)
        }
        fun saveDash(d: JSONObject) {
            val clean = JSONObject(d.toString()).apply { remove("made") }
            pending = savedJson to clean
            val out = allDashes.map { if (it.optString("id") == clean.optString("id")) clean else it }.toMutableList()
            if (out.none { it.optString("id") == clean.optString("id") }) out.add(clean)
            saveDashList(out)
        }
        fun setStyles(change: Map<String, Any?>) {
            val d = JSONObject(dash.toString())
            val st = d.optJSONObject("style") ?: JSONObject()
            for ((k, v) in change) st.put(k, v ?: JSONObject.NULL)
            saveDash(d.put("style", st))
        }
        // A new dashboard: the chart and values (as the Default), or empty; named "Dashboard N".
        fun newDashboard(withTiles: Boolean) {
            val id = DashLayout.newDashId(saved.ifEmpty { allDashes })
            var n = allDashes.size + 1
            while (allDashes.any { it.optString("name") == "Dashboard $n" }) n++
            val d = if (withTiles) DashLayout.makeDefault(screen.cols, screen.rows, kept.first, kept.second, kept.third)
            else JSONObject().put("layouts", JSONArray().put(JSONObject().put("cols", screen.cols).put("rows", screen.rows).put("tiles", JSONArray())))
            d.put("id", id).put("name", "Dashboard $n").remove("made")
            // The Default, until now only made for the screen, is kept as it is.
            saveDashList(allDashes + d)
            currentId = id
            set("dashboards.shown", id)
        }
        // Hidden: kept, but left out of the swipe; the next one shown instead.
        fun hideDash(id: String) {
            saveDashList(allDashes.map { if (it.optString("id") == id) JSONObject(it.toString()).put("hidden", true) else it })
            allDashes.firstOrNull { !it.optBoolean("hidden") && it.optString("id") != id }?.let {
                currentId = it.optString("id")
                set("dashboards.shown", currentId)
            }
        }
        fun saveTiles(newTiles: List<JSONObject>) = saveDash(DashLayout.withTiles(dash, grid.cols, grid.rows, newTiles))
        fun changeTile(id: String, change: (JSONObject) -> Unit) =
            saveTiles(tiles.map { t -> if (t.optString("id") == id) JSONObject(t.toString()).also(change) else t })
        // The tile chosen. Remove: at once, with Undo for a while.
        val pickedTile = if (editing && editor.picked.isNotEmpty()) tiles.firstOrNull { it.optString("id") == editor.picked } else null
        fun removePicked() {
            val t = pickedTile ?: return
            val name = t.optString("label").ifEmpty { t.optString("name") }.ifEmpty { DashLayout.titleOf(t.optString("type")) ?: "Tile" }
            removed = Removed(dash.optString("id"), name, JSONObject(t.toString()))
            editor.picked = ""
            saveTiles(tiles.filter { it.optString("id") != t.optString("id") })
        }
        // The drag ended: the tile goes where it was wanted if that's free, else stays (docs/10
        // §10.6: a move that would overlap is refused, not pushed around).
        fun dropWanted(id: String, kind: String) {
            val w = wanted ?: return
            wanted = null
            if (w.id != id || w.kind != kind) return
            val c = cells.firstOrNull { it.id == id } ?: return
            if (!DashLayout.free(cells, grid.cols, grid.rows, w.x, w.y, w.w, w.h, id)) return
            if (c.x != w.x || c.y != w.y || c.w != w.w || c.h != w.h)
                changeTile(id) { it.put("x", w.x).put("y", w.y).put("w", w.w).put("h", w.h) }
        }
        // A new tile (the core's new_tile, as the desktop's): at the tapped cell (x, y) its usual
        // size or smaller down to its least; with no cell (x < 0) on the screen first, else
        // anywhere on the dashboard; else not at all.
        fun addTile(type: String, x: Int, y: Int, extra: JSONObject): String {
            val at = DashLayout.newTile(cells, grid, screen, type, extra.optString("shape"), x, y) ?: return ""
            val id = DashLayout.newTileId(cells)
            extra.put("id", id).put("type", type).put("x", at.x).put("y", at.y).put("w", at.w).put("h", at.h)
            saveTiles(tiles + extra)
            editor.picked = id
            return id
        }
        // With no cell tapped: (-1, -1), where the tile is placed when it's added, if it fits
        // anywhere; else null.
        fun placeFor(type: String): Pair<Int, Int>? =
            if (DashLayout.newTile(cells, grid, screen, type, "", -1, -1) != null) -1 to -1 else null
        fun fitsAt(type: String, x: Int, y: Int): Boolean = DashLayout.newTile(cells, grid, screen, type, "", x, y) != null
        // The anchor's alarm distance (the boat's setting, metres) in the unit shown: whole metres,
        // or feet by 5.
        val heightFactor = unitLine(Units.choiceOf(settings), "height").factor
        val anchorFeet = heightFactor != 1.0
        fun anchorDistance(): Int {
            val m = settings.settingNumber("anchor.radius")
            return if (anchorFeet) (Math.round(m * heightFactor / 5) * 5).toInt() else Math.round(m).toInt()
        }
        // The engines and battery banks the boat sends (a boat may have several of each), and
        // their names: what the boat calls them, else the usual ones.
        fun unitIds(kind: String) = Engines.idsUnder(values.keys, if (kind == "engine") "propulsion." else "electrical.batteries.")
        fun unitName(kind: String, id: String): String =
            if (kind == "engine") values["propulsion.$id.label"]?.optString("value")?.takeIf { it.isNotEmpty() } ?: Engines.engineName(id)
            else values["electrical.batteries.$id.name"]?.optString("value")?.takeIf { it.isNotEmpty() }?.let { "$it battery" } ?: Engines.bankName(id)
        // An engine or bank chosen in the setup: what was set up for it last time, else a start.
        fun withUnit(d: TileDraft, kind: String, id: String): TileDraft {
            val r = remembered.optJSONObject("$kind:$id")
            val soc = remembered.optJSONObject("electrical.batteries.$id.capacity.stateOfCharge")
            return d.copy(
                source = id, path = (if (kind == "engine") "propulsion." else "electrical.batteries.") + id, name = unitName(kind, id),
                label = r?.optString("label") ?: "",
                paths = r?.optJSONArray("parts")?.let { a -> (0 until a.length()).map { a.optString(it) } } ?: Engines.DEFAULT_PARTS,
                redline = r?.optInt("redline", 0)?.takeIf { it > 0 } ?: Engines.defaultRedline(id),
                shape = r?.optString("shape")?.takeIf { it.isNotEmpty() } ?: "ring",
                lowCharge = soc?.takeIf { it.optString("side") == "below" }?.optInt("level", 50) ?: 50,
            )
        }
        // A value's limit (shared by its Percentage tile and its bars): remembered, else suggested.
        fun limitFor(path: String): Pair<String, Int> {
            val r = remembered.optJSONObject(path)
            if (r != null && r.has("side")) return r.optString("side") to r.optInt("level", 25)
            return suggestLimit(path) ?: ("" to 25)
        }
        // A tile tapped while editing is chosen; one cut by the screen's edge stays as it is
        // (as on the desktop).
        fun pickTile(t: JSONObject) {
            val c = Cells.of(t) ?: return
            editor.picked = c.id
        }
        // Edit: a tile's own setup.
        fun openTile(t: JSONObject) {
            val c = Cells.of(t) ?: return
            val type = t.optString("type")
            if (type == "chart") { chartSetupId = c.id; return }
            if (type == "anchor") {
                draft = TileDraft(
                    type = "anchor", mode = "edit", id = c.id, path = "anchor", name = "Anchor alarm",
                    label = t.optString("label"), distance = anchorDistance(), chart = t.optBoolean("chart"),
                )
                return
            }
            if (SimpleTiles.isOne(type)) {
                draft = TileDraft(
                    type = type, mode = "edit", id = c.id, path = type, name = SimpleTiles.names[type] ?: type,
                    label = t.optString("label"),
                    shape = if (type == "timer") t.optInt("seconds", 300).toString()
                    else if (t.has("shape")) t.optString("shape") else SimpleTiles.usual(type),
                    zone = if (t.has("zone")) t.optString("zone") else "boat",
                )
                return
            }
            if (type == "sun") {
                draft = TileDraft(
                    type = "sun", mode = "edit", id = c.id, path = "sun", name = "Sun",
                    label = t.optString("label"), shape = t.optString("shape"), zone = if (t.has("zone")) t.optString("zone") else "boat",
                )
                return
            }
            if (type == "text") {
                draft = TileDraft(
                    type = "text", mode = "edit", id = c.id, path = "text", label = t.optString("label"), text = t.optString("text"),
                    shape = t.optString("shape").ifEmpty { "center" }, size = t.optInt("size", 0), box = t.optBoolean("box", true),
                )
                return
            }
            if (type == "image") {
                draft = TileDraft(
                    type = "image", mode = "edit", id = c.id, path = "image", label = t.optString("label"), picture = t.optString("picture"),
                    frame = t.optJSONArray("frame")?.let { frameOf(it) },
                )
                return
            }
            if (type == "engine" || type == "battery") {
                val id = t.optString("source").ifEmpty { if (type == "engine") "main" else "house" }
                val d0 = withUnit(TileDraft(type = type, mode = "edit", id = c.id), type, id)
                draft = d0.copy(
                    label = t.optString("label"), shape = t.optString("shape").ifEmpty { "ring" },
                    paths = t.optJSONArray("paths")?.let { a -> (0 until a.length()).map { a.optString(it) } } ?: Engines.DEFAULT_PARTS,
                    redline = t.optInt("redline", 0).takeIf { it > 0 } ?: Engines.defaultRedline(id),
                )
                return
            }
            if (type == "bars") {
                val paths = t.optJSONArray("paths")?.let { a -> (0 until a.length()).map { a.optString(it) } }?.filter { it.isNotEmpty() } ?: emptyList()
                val labels = t.optJSONObject("labels")
                draft = TileDraft(
                    type = "bars", mode = "edit", id = c.id, path = "bars", name = "Bars", label = t.optString("label"),
                    shape = t.optString("shape").ifEmpty { "vertical" }, paths = paths,
                    limits = paths.associateWith { limitFor(it) },
                    labels = paths.mapNotNull { p -> labels?.optString(p)?.takeIf { it.isNotEmpty() }?.let { p to it } }.toMap(),
                )
                return
            }
            if (type == "wind") {
                draft = TileDraft(
                    type = "wind", mode = "edit", id = c.id, path = "wind", name = "Wind",
                    label = t.optString("label"), shape = t.optString("shape").ifEmpty { "dial" },
                    source = t.optString("source").ifEmpty { "apparent" }, average = t.averageSeconds(),
                )
                return
            }
            if (type == "tide") {
                draft = TileDraft(
                    type = "tide", mode = "edit", id = c.id, path = "tide", name = "Tide",
                    label = t.optString("label"), shape = t.optString("shape").ifEmpty { "number" },
                )
                return
            }
            if (type == "direction") {
                draft = TileDraft(
                    type = type, mode = "edit", id = c.id, path = t.optString("path"),
                    name = t.optString("name").ifEmpty { DashLayout.nameFromPath(t.optString("path")) }, short = t.shortName(),
                    label = t.optString("label"), shape = t.optString("shape").ifEmpty { "rose" }, also = t.optString("also"),
                    average = t.averageSeconds(),
                )
                return
            }
            if (type != "number" && type != "percent") return
            val warn = t.optJSONObject("warn")
            // A needle's scale as set up, in the user's units.
            val kind = values[t.optString("path")]?.optString("kind")?.takeIf { it.isNotEmpty() } ?: t.optString("kind")
            val sc = t.optJSONObject("scale")
            draft = TileDraft(
                kind = kind,
                lo = sc?.optDouble("lo")?.takeIf { it.isFinite() }?.let { units.shownOf(kind, it) },
                hi = sc?.optDouble("hi")?.takeIf { it.isFinite() }?.let { units.shownOf(kind, it) },
                bands = if (sc == null) null else bandsOf(t.optJSONArray("bands")).map { it.copy(lo = units.shownOf(kind, it.lo), hi = units.shownOf(kind, it.hi)) },
                every = t.optInt("every", 10).takeIf { it in GraphHistory.EVERY } ?: 10,
                number = t.optString("number").ifEmpty { "above" },
                points = t.optInt("points", 0),
                type = type, mode = "edit", id = c.id, path = t.optString("path"),
                name = t.optString("name").ifEmpty { DashLayout.nameFromPath(t.optString("path")) }, short = t.shortName(),
                label = t.optString("label"), shape = t.optString("shape").ifEmpty { if (type == "percent") "bar" else "" },
                side = warn?.optString("side") ?: "", level = warn?.optInt("level", 25) ?: 25,
                minmax = when (val m = t.opt("minmax")) { true -> "both"; "low", "high", "both" -> m as String; else -> "" },
                average = t.averageSeconds(),
            )
        }
        // A value chosen for the tile being set up: its name, and what it was set up with before.
        fun valuePicked(v: JSONObject) {
            val d = draft ?: return
            choosingValue = false
            val path = v.optString("path")
            if (d.type == "bars") {
                // Added to the bars, with the limit and label remembered for it.
                if (path in d.paths || d.paths.size >= MAX_BARS) { if (d.paths.isNotEmpty()) draft = d.copy(path = "bars"); return }
                val own = remembered.optJSONObject(path)?.optString("barLabel") ?: ""
                draft = d.copy(
                    path = "bars", paths = d.paths + path, limits = d.limits + (path to limitFor(path)),
                    labels = if (own.isNotEmpty()) d.labels + (path to own) else d.labels,
                )
                return
            }
            if (d.path == path) return
            val r = remembered.optJSONObject(path)
            if (d.type == "direction") {
                draft = d.copy(
                    path = path, name = v.optString("name"), short = v.shortName(), label = r?.optString("label") ?: "",
                    shape = r?.optString("dirShape")?.takeIf { it.isNotEmpty() } ?: directionShape(path),
                    also = if (r != null && r.has("also")) r.optString("also") else directionAlso(path),
                    average = r?.averageSeconds() ?: 0,
                )
                return
            }
            val s = if (d.type == "percent") suggestLimit(path) else null
            draft = d.copy(
                path = path, name = v.optString("name"), short = v.shortName(),
                label = r?.optString("label") ?: "", lo = null, hi = null, bands = null, kind = v.optString("kind"),
                shape = if (d.type == "percent") r?.optString("shape")?.takeIf { it.isNotEmpty() } ?: "bar" else d.shape,
                side = if (r != null && r.has("side")) r.optString("side") else s?.first ?: "",
                level = if (r != null && r.has("level")) r.optInt("level", 25) else s?.second ?: 25,
                average = if (d.type == "number") r?.averageSeconds() ?: 0 else 0,
            )
        }
        // A needle's scale being set up, in the user's units: the draft's, else the kind's start.
        fun needleScale(d: TileDraft): GaugeScale? {
            if (d.type != "number" || d.path.isEmpty()) return null
            val v = values[d.path]
            val kind = v?.optString("kind")?.takeIf { it.isNotEmpty() } ?: d.kind
            if (kind == "text" || kind == "bearing") return null
            val start = gaugeStart(d.path, kind, (v?.opt("value") as? Number)?.toDouble() ?: Double.NaN)
            fun r(x: Double) = Math.round(units.shownOf(kind, x) * 100) / 100.0
            return GaugeScale(
                d.lo ?: r(start.lo), d.hi ?: r(start.hi),
                d.bands ?: start.bands.map { Band(it.c, r(it.lo), r(it.hi)) },
            )
        }
        fun saveDraft() {
            val d = draft ?: return
            if (d.path.isEmpty()) return
            val label = d.label.trim()
            if (d.type == "anchor") {
                // The distance is the boat's setting, in metres; the label and chart the tile's.
                set("anchor.radius", (d.distance / heightFactor).coerceIn(SettingDefaults.range("anchor.radius")))
                rememberAnswers("anchor", JSONObject().put("label", label).put("chart", d.chart))
                if (d.mode == "add") addTile("anchor", d.x, d.y, JSONObject().put("label", label).put("chart", d.chart))
                else changeTile(d.id) { t -> t.put("label", label).put("chart", d.chart) }
                draft = null
                closeAdd()
                return
            }
            if (SimpleTiles.isOne(d.type)) {
                val extra = JSONObject().put("label", label).put("shape", d.shape)
                if (SimpleTiles.inZone(d.type)) extra.put("zone", d.zone).put("shape", "")
                if (d.type == "timer") {
                    // The boat's one timer takes the length (stopped and full again).
                    val seconds = d.shape.toIntOrNull()?.coerceAtLeast(1) ?: 300
                    if (chartFeed.timer?.optDouble("length_s") != seconds.toDouble()) send(JSONObject().put("cmd", "timer_set").put("seconds", seconds))
                    extra.put("seconds", seconds).put("shape", "")
                }
                rememberAnswers(d.type, JSONObject(extra.toString()))
                if (d.mode == "add") addTile(d.type, d.x, d.y, extra)
                else changeTile(d.id) { t -> extra.keys().forEach { k -> t.put(k, extra.get(k)) } }
                draft = null
                closeAdd()
                return
            }
            if (d.type == "sun") {
                rememberAnswers("sun", JSONObject().put("label", label).put("shape", d.shape).put("zone", d.zone))
                val extra = JSONObject().put("label", label).put("shape", d.shape).put("zone", d.zone)
                if (d.mode == "add") addTile("sun", d.x, d.y, extra)
                else changeTile(d.id) { t -> extra.keys().forEach { k -> t.put(k, extra.get(k)) } }
                draft = null
                closeAdd()
                return
            }
            if (d.type == "text" || d.type == "image") {
                val extra = if (d.type == "text") JSONObject().put("label", label).put("text", d.text.trim().take(500))
                    .put("shape", d.shape.ifEmpty { "center" }).put("size", if (d.size > 0) d.size.coerceIn(12, 120) else 0).put("box", d.box)
                else JSONObject().put("label", label).put("picture", d.picture)
                    .put("frame", d.frame?.let { org.json.JSONArray().put(it.first).put(it.second).put(it.third) } ?: JSONObject.NULL)
                if (d.mode == "add") addTile(d.type, d.x, d.y, extra)
                else changeTile(d.id) { t -> extra.keys().forEach { k -> t.put(k, extra.get(k)) } }
                draft = null
                closeAdd()
                return
            }
            if (d.type == "engine") {
                val parts = d.paths.ifEmpty { Engines.DEFAULT_PARTS }
                val redline = d.redline.coerceIn(500, 10000)
                rememberAll(mapOf(
                    "engine:${d.source}" to JSONObject().put("label", label).put("parts", org.json.JSONArray(parts)).put("redline", redline),
                    "engine" to JSONObject().put("last", d.source),
                ))
                val extra = JSONObject().put("source", d.source).put("paths", org.json.JSONArray(parts)).put("redline", redline).put("label", label)
                if (d.mode == "add") addTile("engine", d.x, d.y, extra)
                else changeTile(d.id) { t -> extra.keys().forEach { k -> t.put(k, extra.get(k)) } }
                draft = null
                closeAdd()
                return
            }
            if (d.type == "battery") {
                val shape = d.shape.ifEmpty { "ring" }
                // The low charge is the charge's limit, shared with its Percentage tile and bars.
                rememberAll(mapOf(
                    "battery:${d.source}" to JSONObject().put("label", label).put("shape", shape),
                    "battery" to JSONObject().put("last", d.source),
                    "${d.path}.capacity.stateOfCharge" to JSONObject().put("side", "below").put("level", d.lowCharge.coerceIn(0, 100)),
                ))
                val extra = JSONObject().put("source", d.source).put("shape", shape).put("label", label)
                if (d.mode == "add") addTile("battery", d.x, d.y, extra)
                else changeTile(d.id) { t -> extra.keys().forEach { k -> t.put(k, extra.get(k)) } }
                draft = null
                closeAdd()
                return
            }
            if (d.type == "bars") {
                if (d.paths.isEmpty()) return
                val shape = d.shape.ifEmpty { "vertical" }
                // Each value's limit is remembered for it (its Percentage tile uses the same), with
                // its own label for a bar; the look and label for the next bars tile. One write.
                val answers = mutableMapOf("bars" to JSONObject().put("shape", shape).put("label", label))
                val labels = JSONObject()
                for (p in d.paths) {
                    val (side, level) = d.limits[p] ?: ("" to 25)
                    val own = d.labels[p] ?: ""
                    answers[p] = JSONObject().put("side", side).put("level", level.coerceIn(0, 100)).put("barLabel", own)
                    if (own.isNotEmpty()) labels.put(p, own)
                }
                rememberAll(answers)
                val extra = JSONObject().put("paths", org.json.JSONArray(d.paths)).put("labels", labels).put("shape", shape).put("label", label)
                if (d.mode == "add") addTile("bars", d.x, d.y, extra)
                else changeTile(d.id) { t -> extra.keys().forEach { k -> t.put(k, extra.get(k)) } }
                draft = null
                closeAdd()
                return
            }
            if (d.type == "wind") {
                val shape = d.shape.ifEmpty { "dial" }
                val extra = JSONObject().put("label", label).put("shape", shape).put("source", d.source).put("average", d.average)
                rememberAnswers("wind", JSONObject(extra.toString()))
                if (d.mode == "add") addTile("wind", d.x, d.y, extra)
                else changeTile(d.id) { t -> extra.keys().forEach { k -> t.put(k, extra.get(k)) } }
                draft = null
                closeAdd()
                return
            }
            if (d.type == "tide") {
                val shape = d.shape.ifEmpty { "number" }
                rememberAnswers("tide", JSONObject().put("label", label).put("shape", shape))
                if (d.mode == "add") addTile("tide", d.x, d.y, JSONObject().put("label", label).put("shape", shape))
                else changeTile(d.id) { t -> t.put("label", label).put("shape", shape) }
                draft = null
                closeAdd()
                return
            }
            val extra = JSONObject().put("path", d.path).put("name", d.name).put("short", d.short).put("label", label)
                .put("minmax", d.minmax)
            if (d.type == "direction") {
                val shape = d.shape.ifEmpty { "rose" }
                // Its own key for the look: a percentage's is remembered under "shape".
                rememberAnswers(d.path, JSONObject().put("label", label).put("dirShape", shape).put("also", d.also).put("average", d.average))
                extra.put("shape", shape).put("also", d.also).put("average", d.average).remove("minmax")
            } else if (d.type == "percent") {
                val level = d.level.coerceIn(0, 100)
                val shape = d.shape.ifEmpty { "bar" }
                rememberAnswers(d.path, JSONObject().put("label", label).put("shape", shape).put("side", d.side).put("level", level))
                extra.put("shape", shape).put("warn", if (d.side.isNotEmpty()) JSONObject().put("side", d.side).put("level", level) else JSONObject.NULL)
            } else {
                val shape = if (d.shape in listOf("half", "dial", "graph")) d.shape else ""
                val kind = values[d.path]?.optString("kind")?.takeIf { it.isNotEmpty() } ?: d.kind
                val average = if (shape == "graph" || kind == "text") 0 else d.average
                // A graph asks nothing about averaging: what was answered before stays remembered.
                rememberAnswers(d.path, JSONObject().put("label", label).apply { if (shape != "graph") put("average", average) })
                extra.put("shape", shape).put("average", average)
                if (shape == "graph") {
                    extra.put("minmax", "").put("every", d.every).put("points", d.points).put("number", d.number).put("kind", kind)
                }
                val g = needleScale(d)
                if ((shape == "half" || shape == "dial") && g != null) {
                    val lo = min(g.lo, g.hi)
                    val hi = max(g.lo, g.hi).let { if (it == lo) lo + 1 else it }
                    extra.put("kind", kind)
                        .put("scale", JSONObject().put("lo", units.siOf(kind, lo)).put("hi", units.siOf(kind, hi)))
                        .put("bands", bandsJson(g.bands.map { Band(it.c, units.siOf(kind, min(it.lo, it.hi)), units.siOf(kind, max(it.lo, it.hi))) }))
                }
            }
            if (d.mode == "add") addTile(d.type, d.x, d.y, extra)
            else changeTile(d.id) { t -> extra.keys().forEach { k -> t.put(k, extra.get(k)) } }
            draft = null
            closeAdd()
        }

        // The tools in the menu's place: what they're for, and what they do.
        val hasTile = pickedTile != null
        val canSetUp = pickedTile != null && pickedTile.optString("type") !in NothingToSetUp
        LaunchedEffect(hasTile, canSetUp) {
            editor.hasTile = hasTile
            editor.canSetUp = canSetUp
        }
        // (A plain function, not Compose state: set as the page composes.)
        androidx.compose.runtime.SideEffect {
            editor.act = { what ->
                if (what != "more") moreOpen = false
                when (what) {
                    "add" -> { addAt = null; addOpen = true }
                    "style" -> styleOpen = true
                    "more" -> moreOpen = !moreOpen
                    "setup" -> pickedTile?.let(::openTile)
                    "remove" -> removePicked()
                    "done" -> editor.editing = false
                }
            }
        }

        // Swiping between dashboards (locked): the board follows the finger; let go past a fifth
        // of the page, the next one slides in from that side.
        val scope = rememberCoroutineScope()
        val swipe = remember { Animatable(0f) }
        fun slideTo(dir: Int) {
            if (dashes.size < 2) return
            scope.launch {
                swipe.animateTo(-dir * pageW, tween(160))
                show(index + dir)
                swipe.snapTo(dir * pageW)
                swipe.animateTo(0f, tween(200))
            }
        }

        // Editing, the tiles stay where they are, as the tools take the menu's place. Only a
        // dashboard bigger than the screen (made upright and shown on its side, or on a bigger
        // screen) is shrunk to fit, in both directions, and centered across, so every tile is in
        // reach. (The desktop slides a part of it into view instead, Move view.)
        val boardW = 2 * pad + grid.cols * grid.cellW
        val boardH = 2 * pad + grid.rows * grid.cellH
        // Beside a sheet at the side, all of it is in view there.
        val sheetSide = sideSheetWidth()
        val besideSheet = styleOpen || draft != null
        val freeW = if (editing && besideSheet) max(1f, pageW - sheetSide.value) else pageW
        val editScale = if (editing) min(pageH / boardH, freeW / boardW).coerceIn(0.25f, 1f) else 1f
        // Where a point on the board is, in cells of the dashboard.
        fun cellAt(p: Offset): Pair<Int, Int> =
            ((p.x / density.density - pad) / grid.cellW).toInt() + ox to ((p.y / density.density - pad) / grid.cellH).toInt() + oy

        // The chart tiles' boxes on the page, in pixels: a touch there is the chart's (it pans and
        // zooms; the desktop's "a chart takes its own drags"), not a swipe or the controls.
        // A chart's or the timeline's: a touch starting there is that tile's (its drags pan or
        // move the time), not the page's swipe or tap.
        val chartRects = tiles.filter { it.optString("type") == "chart" || it.optString("type") == "timeline" }.mapNotNull { Cells.of(it) }.map { c ->
            val d = density.density
            androidx.compose.ui.geometry.Rect(
                (pad + (c.x - ox) * grid.cellW + gap / 2) * d, (pad + (c.y - oy) * grid.cellH + gap / 2) * d,
                (pad + (c.x + c.w - ox) * grid.cellW - gap / 2) * d, (pad + (c.y + c.h - oy) * grid.cellH - gap / 2) * d,
            )
        }
        fun onChart(p: Offset) = chartRects.any { it.contains(p) }
        Box(
            Modifier.fillMaxSize().background(pageColor)
                .pointerInput(editing, chartRects) { if (!editing) detectTapGestures(onTap = { p -> if (!onChart(p)) poke() }) }
                .pointerInput(dashes.size, index, editing, chartRects) {
                    if (editing) return@pointerInput
                    awaitEachGesture {
                        val down = awaitFirstDown(requireUnconsumed = false)
                        if (onChart(down.position)) return@awaitEachGesture
                        // How far the finger has gone, dp: what decides the swipe. (The board's
                        // slide follows it in steps run a moment later, so it can lag a quick one.)
                        var total = 0f
                        val start = awaitHorizontalTouchSlopOrCancellation(down.id) { change, over ->
                            change.consume()
                            total += over / density.density
                            val to = total
                            scope.launch { swipe.snapTo(to) }
                        } ?: return@awaitEachGesture
                        val ended = horizontalDrag(start.id) { change ->
                            // (Read before it's consumed: a consumed change reports no movement.)
                            total += change.positionChange().x / density.density
                            change.consume()
                            val to = total
                            scope.launch { swipe.snapTo(to) }
                        }
                        if (ended && abs(total) > pageW * 0.2f && dashes.size > 1) slideTo(if (total < 0) 1 else -1)
                        else scope.launch { swipe.animateTo(0f, tween(150)) }
                    }
                }
        ) {
            // The dashboard's picture behind its tiles (Style → Picture), framed as the Style
            // dialog's small screen shows it: by default the screen filled.
            if (backgroundPicture != null && !editing) {
                val (pz, px, py) = frameOf(style.optJSONArray("picture_frame"), 1.0)
                PictureFrame(backgroundPicture, pz, px, py, Modifier.fillMaxSize())
            }
            // The board: the dashboard's tiles on its grid.
            Box(
                (if (editing) Modifier.wrapContentSize(Alignment.TopStart, unbounded = true).requiredSize(boardW.dp, boardH.dp)
                else Modifier.fillMaxSize())
                    .graphicsLayer {
                        translationX = swipe.value * density.density
                        if (editing) {
                            scaleX = editScale
                            scaleY = editScale
                            transformOrigin = androidx.compose.ui.graphics.TransformOrigin(0f, 0f)
                            translationX = (freeW - boardW * editScale) / 2 * density.density
                        }
                    }
                    .background(if (backgroundPicture != null && !editing) androidx.compose.ui.graphics.Color.Transparent else pageColor)
                    // Editing: a tap on a tile chooses it; elsewhere, with one chosen, lets it go;
                    // else on an empty space, adds one there.
                    .pointerInput(editing, tiles.toString(), grid, ox, oy) {
                        if (!editing) return@pointerInput
                        detectTapGestures(onTap = { p ->
                            val (cx, cy) = cellAt(p)
                            val hit = tiles.firstOrNull { t -> Cells.of(t)?.let { cx in it.x until it.x + it.w && cy in it.y until it.y + it.h } == true }
                            if (hit != null) pickTile(hit)
                            else if (editor.picked.isNotEmpty()) editor.picked = ""
                            else if (cx in 0 until grid.cols && cy in 0 until grid.rows) { addAt = cx to cy; addOpen = true }
                        })
                    }
            ) {
                // Editing: the cells, so the empty spaces can be seen.
                if (editing) {
                    val line = tcIn(0xFFD5DBE0, tilePalette)
                    Canvas(Modifier.fillMaxSize()) {
                        val d = density.density
                        for (cx in 0..grid.cols) {
                            val x = (pad + cx * grid.cellW) * d
                            drawLine(line, Offset(x, pad * d), Offset(x, (pad + grid.rows * grid.cellH) * d), 1f)
                        }
                        for (cy in 0..grid.rows) {
                            val y = (pad + cy * grid.cellH) * d
                            drawLine(line, Offset(pad * d, y), Offset((pad + grid.cols * grid.cellW) * d, y), 1f)
                        }
                    }
                }
                // A tile's box on the board, in dp, from its cells.
                fun boxOf(c: Cells, cw: Int = c.w, ch: Int = c.h) = floatArrayOf(
                    pad + (c.x - ox) * grid.cellW + gap / 2, pad + (c.y - oy) * grid.cellH + gap / 2,
                    cw * grid.cellW - gap, ch * grid.cellH - gap,
                )
                // The tiles drawn: those at least partly on the part shown.
                val drawn = tiles.mapNotNull { t ->
                    val c = Cells.of(t) ?: return@mapNotNull null
                    if (c.x + c.w <= ox || c.y + c.h <= oy || c.x - ox >= grid.cols || c.y - oy >= grid.rows) null else t to c
                }
                // Three layers: the tiles; while editing, each tile's move; then on top of
                // everything the chosen one's outline and the dots it's resized by, which take the
                // touches there before the tile (or a neighbour) can.
                for ((t, c) in drawn) {
                    val (x, y, w, h) = boxOf(c).toList()
                    if (w <= 0 || h <= 0) continue
                    androidx.compose.runtime.key(dash.optString("id") + "/" + c.id) {
                        Box(
                            Modifier.offset(x.dp, y.dp).size(w.dp, h.dp).clip(RoundedCornerShape(tileRadius.dp)).then(
                                // A text tile without its box: the words on the dashboard itself.
                                if (t.optString("type") == "text" && !t.optBoolean("box", true)) Modifier
                                else Modifier.background(tcIn(0xFFFFFFFF, tilePalette))
                                    .border(tileBorder.dp, tcIn(0xFFD5DBE0, tilePalette), RoundedCornerShape(tileRadius.dp))
                            )
                        ) {
                          // Who worked out what it shows, marked in its corner; nothing for a
                          // value from the instruments (FR-DAT-015).
                          val mark = markOf(markedValues(t, shownValues))
                          val markSize = (min(w, h) * 0.1f).coerceIn(14f, 20f)
                          androidx.compose.runtime.CompositionLocalProvider(LocalMarkRoom provides if (mark.isEmpty()) 0f else markSize + 6) {
                            if (t.optString("type") == "chart") {
                                val now = chartsNow[c.id] ?: emptyMap()
                                ChartTile(
                                    dash.optString("id") + "/" + c.id, t, chartFeed,
                                    now = now, onNow = { k, on -> chartsNow[c.id] = (chartsNow[c.id] ?: emptyMap()) + (k to on) }, send = send,
                                )
                            } else if (t.optString("type") == "timeline") {
                                // While editing it takes no touch: the tile is moved, not the time.
                                Box(Modifier.fillMaxSize()) {
                                    timeline(windHere)
                                    if (editing) Box(Modifier.fillMaxSize().pointerInput(Unit) {
                                        awaitPointerEventScope { while (true) awaitPointerEvent().changes.forEach { it.consume() } }
                                    })
                                }
                            } else if (t.optString("type") == "text") {
                                TextTile(t, tilePalette, far, labelAlign, tileBorder, h)
                            } else if (t.optString("type") == "image") {
                                PictureTile(t, chartFeed.picturesDir, tilePalette, h)
                            } else if (t.optString("type") == "plotter") {
                                PlotterTile(t, shownValues, units, tilePalette, far, labelAlign, tileBorder, h)
                            } else if (t.optString("type") == "sunpath") {
                                SunPathTile(t, chartFeed, tilePalette, far, labelAlign, tileBorder, h)
                            } else if (t.optString("type") == "daylight") {
                                DayNightTile(t, chartFeed, tilePalette, far, labelAlign, tileBorder, h)
                            } else if (t.optString("type") == "eta") {
                                EtaTile(t, chartFeed, tilePalette, far, labelAlign, valueAlign, tileBorder, h)
                            } else if (t.optString("type") == "follow") {
                                FollowTile(chartFeed, tilePalette, editing, tileBorder, h) { on -> send(JSONObject().put("cmd", "route_follow").put("on", on)) }
                            } else if (t.optString("type") == "mob") {
                                MobTile(mobOf(chartFeed.alarm), tilePalette, editing, chartFeed.onMob)
                            } else if (t.optString("type") == "timer") {
                                TimerTile(t, chartFeed.timer, tilePalette, far, labelAlign, editing, tileBorder, h, send)
                            } else if (t.optString("type") == "tidetimes") {
                                TideTimesTile(dash.optString("id"), t, chartFeed, send, tilePalette, far, labelAlign, tileBorder, h)
                            } else if (t.optString("type") == "current") {
                                CurrentTile(dash.optString("id"), t, chartFeed, send, tilePalette, far, labelAlign, tileBorder, h)
                            } else if (t.optString("type") == "tidedepth") {
                                val (v, at) = tideDepthValue(dash.optString("id"), t, chartFeed, send, values)
                                val ctx = androidx.compose.ui.platform.LocalContext.current
                                NumberTile(
                                    name = if (at != null) "Depth at " + Units(settings, ctx).clock(at)
                                    else t.optString("label").ifEmpty { if (shortLabels) "DEPTH" else "Depth with tide" },
                                    shown = units.shown(v), stale = v?.optBoolean("stale") == true, fraction = -1f, limitSide = "", limitLevel = 0f,
                                    shape = "", rangeTexts = emptyList(), palette = tilePalette, far = far, labelAlign = labelAlign, valueAlign = valueAlign,
                                    labelSize = if (far) (h * 0.18f).coerceIn(16f, 56f) else (h * 0.14f).coerceIn(13f, 40f), width = w, height = h, border = tileBorder,
                                )
                            } else if (t.optString("type") == "engine") {
                                EngineTileFor(t, shownValues, units, { unitName("engine", it) }, tilePalette, far, labelAlign, tileBorder, h)
                            } else if (t.optString("type") == "battery") {
                                BatteryTileFor(
                                    t, shownValues, units, { unitName("battery", it) }, ::limitFor, tilePalette, far, labelAlign,
                                    if (far) (h * 0.18f).coerceIn(16f, 56f) else (h * 0.14f).coerceIn(13f, 40f), tileBorder,
                                )
                            } else if (t.optString("type") == "bars") {
                                val paths = t.optJSONArray("paths")?.let { a -> (0 until a.length()).map { a.optString(it) } } ?: emptyList()
                                val own = t.optJSONObject("labels")
                                BarsTile(
                                    t.optString("label").ifEmpty { "Levels" },
                                    barsOf(paths, paths.mapNotNull { p -> own?.optString(p)?.takeIf { it.isNotEmpty() }?.let { p to it } }.toMap(),
                                        shownValues, units, shortLabels, ::limitFor),
                                    t.optString("shape") == "horizontal", tilePalette, far, labelAlign, tileBorder, h,
                                )
                            } else if (t.optString("type") == "wind") {
                                WindTileFor(t, shownValues, units, chartFeed, tilePalette, far, shortLabels, labelAlign, tileBorder, h)
                            } else if (t.optString("type") == "clock") {
                                ClockTile(t, chartFeed, tilePalette, far, labelAlign, valueAlign, tileBorder, h)
                            } else if (t.optString("type") == "position") {
                                PositionTile(t, chartFeed, tilePalette, far, shortLabels, labelAlign, valueAlign, tileBorder, h)
                            } else if (t.optString("type") == "moon") {
                                MoonTile(t, chartFeed, tilePalette, far, labelAlign, tileBorder, w, h)
                            } else if (t.optString("type") == "sun") {
                                SunTile(t, chartFeed, tilePalette, far, labelAlign, tileBorder, h)
                            } else if (t.optString("type") == "tide") {
                                TideTile(
                                    dash.optString("id"), t, chartFeed, send, tilePalette, far, labelAlign, valueAlign, tileBorder, w, h, dpPerMm,
                                )
                            } else if (t.optString("type") == "anchor") {
                                AnchorTile(
                                    dash.optString("id") + "/" + c.id, t,
                                    if (notNow) chartFeed.copy(vessel = chartFeed.vessel?.let { JSONObject(it.toString()).apply { remove("position") } }) else chartFeed, tilePalette, labelAlign, editing, w, h,
                                    onDropHere = { send(JSONObject().put("cmd", "anchor_drop")) },
                                    onTypePosition = { anchorTyping = true },
                                    onRaise = { raiseAsked = true },
                                    onAdjust = { anchorAdjusting = anchorAdjustStart(chartFeed.alarm, chartFeed.vessel) },
                                )
                            } else {
                                TileContent(
                                    t, shownValues, units, tilePalette, shortLabels, far, labelAlign, valueAlign, tileBorder, w, h, chartFeed.timeOffset,
                                    editing = editing, onEdit = ::showLock, graphs = chartFeed.graphs,
                                )
                            }
                          }
                          if (mark.isNotEmpty()) Box(Modifier.align(Alignment.BottomEnd).padding((7 + tileBorder).dp)) {
                              RowIcon(sourceIcon(mark), tcIn(0xFF5B6670, tilePalette), markSize.dp)
                          }
                        }
                    }
                }
                // Resetting: each tile showing a lowest and highest marked; a tap on one asks.
                if (resetting && !editing) for ((t, c) in drawn) {
                    if (!showsRange(t)) continue
                    val (x, y, w, h) = boxOf(c).toList()
                    if (w <= 0 || h <= 0) continue
                    val orange = tk(0xFFEA580C)
                    Box(
                        Modifier.offset(x.dp, y.dp).size(w.dp, h.dp)
                            .background(tk(0x26EA580C), RoundedCornerShape(tileRadius.dp))
                            .border(4.dp, orange, RoundedCornerShape(tileRadius.dp))
                            .clickable {
                                val path = t.optString("path")
                                resetAsk = path to t.optString("label").ifEmpty {
                                    values[path]?.optString("name")?.takeIf { it.isNotEmpty() } ?: DashLayout.nameFromPath(path)
                                }
                            },
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(
                            "Tap to reset", Modifier.background(orange, RoundedCornerShape(20.dp)).padding(horizontal = 14.dp, vertical = 8.dp),
                            fontSize = 17.dp.sp(), fontWeight = FontWeight.Bold, color = tk(0xFFFFFFFF),
                        )
                    }
                }
                if (editing) {
                    // A + in the biggest empty space. (Only a mark: a tap there is the board's.)
                    remember(cells, grid) { DashLayout.biggestFree(cells, grid.cols, grid.rows) }?.let { f ->
                        val (x, y, w, h) = boxOf(f).toList()
                        val size = min(48f / editScale, min(w, h))
                        Box(
                            Modifier.offset((x + (w - size) / 2).dp, (y + (h - size) / 2).dp).size(size.dp)
                                .shadow(2.dp, CircleShape).clip(CircleShape).background(LookCard),
                            contentAlignment = Alignment.Center,
                        ) { RowIcon(AppIcons.ZoomIn, LookInk, (size / 2).dp) }
                    }
                    // A drag on a tile moves it. It stays where it is while the finger moves: where
                    // it would go is outlined (below), never past the grid's edges, and it goes
                    // there when let go if it fits.
                    for ((_, c) in drawn) {
                        val (x, y, w, h) = boxOf(c).toList()
                        if (w <= 0 || h <= 0) continue
                        androidx.compose.runtime.key("edit/" + dash.optString("id") + "/" + c.id) {
                            Box(
                                Modifier.offset(x.dp, y.dp).size(w.dp, h.dp)
                                    .pointerInput(c, grid, ox, oy) {
                                        var by = Offset.Zero
                                        detectDragGestures(
                                            onDragStart = { by = Offset.Zero; editor.picked = c.id },
                                            onDragEnd = { dropWanted(c.id, "move") },
                                            onDragCancel = { wanted = null },
                                        ) { change, delta ->
                                            change.consume()
                                            by += delta / density.density
                                            wanted = Wanted(
                                                c.id, "move",
                                                (c.x + Math.round(by.x / grid.cellW)).coerceIn(0, max(0, grid.cols - c.w)),
                                                (c.y + Math.round(by.y / grid.cellH)).coerceIn(0, max(0, grid.rows - c.h)),
                                                c.w, c.h,
                                            )
                                        }
                                    }
                            )
                        }
                    }
                    // Where a drag would put a tile: green if it fits there, red if not (it goes back).
                    wanted?.let { wt ->
                        val free = DashLayout.free(cells, grid.cols, grid.rows, wt.x, wt.y, wt.w, wt.h, wt.id)
                        val (x, y, w, h) = boxOf(Cells(wt.id, wt.x, wt.y, wt.w, wt.h)).toList()
                        Box(
                            Modifier.offset(x.dp, y.dp).size(w.dp, h.dp)
                                .background(if (free) tk(0x3316A34A) else tk(0x33DC2626), RoundedCornerShape(tileRadius.dp))
                                .border(3.dp, if (free) tk(0xFF16A34A) else tk(0xFFDC2626), RoundedCornerShape(tileRadius.dp))
                        )
                    }
                    // A dashboard bigger than the screen: a dashed line where the screen's edge
                    // falls, over the tiles.
                    if (grid.cols > screen.cols || grid.rows > screen.rows) {
                        val edge = tk(0xFFEA580C)
                        Canvas(Modifier.fillMaxSize()) {
                            val d = this.density
                            drawRect(
                                edge, Offset(pad * d, pad * d), Size(screen.cols * grid.cellW * d, screen.rows * grid.cellH * d),
                                style = Stroke(3 * d / editScale, pathEffect = PathEffect.dashPathEffect(floatArrayOf(12 * d / editScale, 8 * d / editScale))),
                            )
                        }
                    }
                    // The chosen tile: outlined, with a dot on each side to resize it by, as a
                    // widget on a phone's home screen.
                    pickedTile?.let { t ->
                        val c = Cells.of(t) ?: return@let
                        val (x, y, w, h) = boxOf(c).toList()
                        if (w <= 0 || h <= 0) return@let
                        val (minW, minH) = DashLayout.minOf(t.optString("type"))
                        Box(
                            Modifier.offset(x.dp, y.dp).size(w.dp, h.dp)
                                .border((3f / editScale).dp, tk(0xFFEA580C), RoundedCornerShape(tileRadius.dp))
                        )
                        for (side in listOf("left", "top", "right", "bottom")) androidx.compose.runtime.key("dot/" + c.id + side) {
                            SizeDot(side, x, y, w, h, boardW, boardH, editScale, c to grid, onEnd = { dropWanted(c.id, "resize") }, onCancel = { wanted = null }) { by ->
                                val dx = Math.round(by.x / grid.cellW)
                                val dy = Math.round(by.y / grid.cellH)
                                // Its far side stays: from the left or top, it starts elsewhere too.
                                val nx = if (side == "left") (c.x + dx).coerceIn(0, max(0, c.x + c.w - minW)) else c.x
                                val ny = if (side == "top") (c.y + dy).coerceIn(0, max(0, c.y + c.h - minH)) else c.y
                                wanted = Wanted(
                                    c.id, "resize", nx, ny,
                                    if (side == "right") (c.w + dx).coerceIn(minW, max(minW, grid.cols - c.x)) else c.x + c.w - nx,
                                    if (side == "bottom") (c.h + dy).coerceIn(minH, max(minH, grid.rows - c.y)) else c.y + c.h - ny,
                                )
                            }
                        }
                    }
                }
            }
            // Above the tools: a tile just removed (while its place is still free), or More.
            if (editing) removed?.takeIf { r ->
                val c = Cells.of(r.tile)
                !moreOpen && r.dash == dash.optString("id") && c != null && cells.none { it.id == c.id } &&
                    DashLayout.free(cells, grid.cols, grid.rows, c.x, c.y, c.w, c.h)
            }?.let { r ->
                RemovedNote(r.name, onUndo = {
                    removed = null
                    saveTiles(tiles + r.tile)
                    editor.picked = r.tile.optString("id")
                }, Modifier.align(Alignment.BottomCenter).padding(horizontal = 12.dp).padding(bottom = 4.dp))
            }
            if (editing && moreOpen) {
                // A tap beside it closes it.
                Box(Modifier.fillMaxSize().pointerInput(Unit) { detectTapGestures { moreOpen = false } })
                DashMoreCard(
                    dash.optString("name"), canHide = dashes.size > 1,
                    onRename = { moreOpen = false; renameOpen = true }, onNew = { moreOpen = false; newAsked = true },
                    onHide = { moreOpen = false; hideAsked = true }, onClose = { moreOpen = false },
                    Modifier.align(Alignment.BottomCenter).padding(horizontal = 12.dp).padding(bottom = 4.dp),
                )
            }
            // Back: a step at a time, then out of editing.
            androidx.activity.compose.BackHandler(enabled = editing) {
                if (moreOpen) moreOpen = false
                else if (editor.picked.isNotEmpty()) editor.picked = ""
                else editor.editing = false
            }
            // While resetting: what to do, and Done.
            if (resetting && !editing) {
                Row(
                    Modifier.align(Alignment.BottomCenter).padding(bottom = 16.dp, start = 12.dp, end = 12.dp)
                        .shadow(10.dp, RoundedCornerShape(36.dp), clip = false).background(tc(0xFFFFFFFF), RoundedCornerShape(36.dp))
                        .border(2.dp, tc(0xFF1E2A33), RoundedCornerShape(36.dp)).padding(start = 20.dp, end = 10.dp, top = 10.dp, bottom = 10.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(14.dp),
                ) {
                    Text("Tap a tile to reset its min and max", Modifier.weight(1f, fill = false), fontSize = 17.dp.sp(), color = tc(TileInk))
                    BarButton("Done", tc(0xFF1E2A33), tc(0xFFFFFFFF), { resetting = false })
                }
            }
            // The controls: ◀ the name and dots ▶, and the padlock, at the bottom, while shown.
            AnimatedVisibility(
                controlsShown && !editing && !resetting, Modifier.align(Alignment.BottomCenter).padding(bottom = 16.dp),
                enter = fadeIn(tween(200)), exit = fadeOut(tween(200)),
            ) {
                DashControls(
                    dash.optString("name"), dashes.size, index, lockHint, onPoke = ::poke, onSlide = ::slideTo, onUnlock = { editor.editing = true },
                    onReset = if (tiles.any(::showsRange)) ({ controlsShown = false; resetting = true }) else null,
                    onMoveView = if (grid.cols > screen.cols || grid.rows > screen.rows) ({ controlsShown = false; viewPicking = true }) else null,
                )
            }
        }

        // ---- Dialogs: one window, its content the step reached ----
        val at = addAt
        val d = draft
        val step = when {
            renameOpen -> "rename"
            chartSetupId.isNotEmpty() -> "chartSetup"
            styleOpen -> "style"
            newAsked -> "new"
            hideAsked -> "hide"
            raiseAsked -> "raise"
            anchorTyping -> "anchorType"
            anchorAdjusting != null -> "anchorAdjust"
            resetAsk != null -> "reset"
            viewPicking -> "moveView"
            d != null && choosingValue -> "list"
            d != null && choosingZone -> "zones"
            d != null && barEdit != null -> "barEdit"
            d != null -> "setup"
            addOpen -> "add"
            else -> ""
        }
        if (step.isNotEmpty()) {
            fun back() {
                when (step) {
                    "rename" -> renameOpen = false
                    "chartSetup" -> chartSetupId = ""
                    "style" -> styleOpen = false
                    "new" -> newAsked = false
                    "hide" -> hideAsked = false
                    "raise" -> raiseAsked = false
                    "anchorType" -> anchorTyping = false
                    "anchorAdjust" -> anchorAdjusting = null
                    "reset" -> resetAsk = null
                    "moveView" -> viewPicking = false
                    "list" -> {
                        choosingValue = false
                        // A new tile with no value yet: back to the Add dialog.
                        if (d?.path.isNullOrEmpty()) draft = null
                    }
                    "zones" -> choosingZone = false
                    "barEdit" -> barEdit = null
                    "setup" -> { draft = null; closeAdd() }
                    else -> closeAdd()
                }
            }
            // (These are passed on as lambdas, `{ setStyles(it) }`, not `::setStyles`. Two
            // references to a function are equal whatever it captured, so Compose kept the first,
            // with the dashboard as it was: a second change of style undid the one before.)
            if (step == "chartSetup") {
                tiles.firstOrNull { it.optString("id") == chartSetupId }?.let { ct ->
                    ChartSetupSheet(
                        ct,
                        JSONObject().put("ais", settings.settingOn("map.ais")).put("tides", settings.settingOn("map.tides"))
                            .put("currents", settings.settingOn("map.currents")),
                        chartFeed.phone,
                        onChange = { k, v -> changeTile(chartSetupId) { tt -> if (v == null) tt.remove(k) else tt.put(k, v) } },
                        onClose = { back() },
                    )
                } ?: run { chartSetupId = "" }
            } else if (step == "add") {
                AddTileSheet(
                    why = { type ->
                        when {
                            type == "chart" && tiles.count { it.optString("type") == "chart" } >= 2 -> "Two per dashboard"
                            at == null -> if (placeFor(type) == null) "No room" else ""
                        fitsAt(type, at.first, at.second) -> ""
                            else -> DashLayout.minOf(type).let { (w, h) -> "Needs $w × $h spaces" }
                        }
                    },
                    onPick = { type ->
                    // The cell tapped, else wherever it fits.
                    @Suppress("NAME_SHADOWING") val at = addAt ?: placeFor(type)
                        if (at != null && (type == "chart" || type == "timeline" || type == "follow" || type == "mob")) {
                            // Nothing to set up.
                            addTile(type, at.first, at.second, JSONObject().apply { if (type == "chart") put("wind", false) })
                            closeAdd()
                        } else if (at != null && SimpleTiles.isOne(type)) {
                            val r = remembered.optJSONObject(type)
                            draft = TileDraft(
                                type = type, mode = "add", x = at.first, y = at.second, path = type, name = SimpleTiles.names[type] ?: type,
                                label = r?.optString("label") ?: "",
                                shape = if (type == "timer") ((chartFeed.timer?.optDouble("length_s") ?: 300.0).toInt()).toString()
                                else if (r != null && r.has("shape") && !SimpleTiles.inZone(type)) r.optString("shape") else SimpleTiles.usual(type),
                                zone = if (r != null && r.has("zone")) r.optString("zone") else "boat",
                            )
                        } else if (at != null && type == "sun") {
                            val r = remembered.optJSONObject("sun")
                            draft = TileDraft(
                                type = "sun", mode = "add", x = at.first, y = at.second, path = "sun", name = "Sun",
                                label = r?.optString("label") ?: "", shape = r?.optString("shape") ?: "",
                                zone = if (r != null && r.has("zone")) r.optString("zone") else "boat",
                            )
                        } else if (at != null && (type == "text" || type == "image")) {
                            // The message, or the picture, is given in its setup.
                            draft = TileDraft(type = type, mode = "add", x = at.first, y = at.second, path = type, shape = if (type == "text") "center" else "")
                        } else if (at != null && (type == "engine" || type == "battery")) {
                            // Which one: the last chosen, else the first the boat sends.
                            val ids = unitIds(type)
                            val last = remembered.optJSONObject(type)?.optString("last") ?: ""
                            val id = if (last in ids) last else ids.firstOrNull() ?: if (type == "engine") "main" else "house"
                            draft = withUnit(TileDraft(type = type, mode = "add", x = at.first, y = at.second), type, id)
                        } else if (at != null && type == "bars") {
                            // The values are chosen one at a time, each with its limit.
                            val r = remembered.optJSONObject("bars")
                            draft = TileDraft(
                                type = "bars", mode = "add", x = at.first, y = at.second, name = "Bars", label = r?.optString("label") ?: "",
                                shape = r?.optString("shape")?.takeIf { it.isNotEmpty() } ?: "vertical",
                            )
                            choosingValue = true
                        } else if (at != null && type == "wind") {
                            val r = remembered.optJSONObject("wind")
                            draft = TileDraft(
                                type = "wind", mode = "add", x = at.first, y = at.second, path = "wind", name = "Wind",
                                label = r?.optString("label") ?: "", shape = r?.optString("shape")?.takeIf { it.isNotEmpty() } ?: "dial",
                                source = r?.optString("source")?.takeIf { it.isNotEmpty() } ?: "apparent",
                                // A masthead sensor swings with every wave.
                                average = if (r != null && r.has("average")) r.averageSeconds() else 5,
                            )
                        } else if (at != null && type == "tide") {
                            val r = remembered.optJSONObject("tide")
                            draft = TileDraft(
                                type = "tide", mode = "add", x = at.first, y = at.second, path = "tide", name = "Tide",
                                label = r?.optString("label") ?: "", shape = r?.optString("shape")?.takeIf { it.isNotEmpty() } ?: "number",
                            )
                        } else if (at != null && type == "anchor") {
                            val r = remembered.optJSONObject("anchor")
                            draft = TileDraft(
                                type = "anchor", mode = "add", x = at.first, y = at.second, path = "anchor", name = "Anchor alarm",
                                label = r?.optString("label") ?: "", distance = anchorDistance(), chart = r?.optBoolean("chart") == true,
                            )
                        } else if (at != null) {
                            draft = TileDraft(type = type, mode = "add", x = at.first, y = at.second, shape = if (type == "percent") "bar" else "")
                            choosingValue = true
                        }
                    },
                    onClose = { back() },
                )
            } else DashWindow(
                step, side = sheetSide, keeps = step == "setup" || step == "barEdit", lightTop = pageColor.luminance() > 0.5f,
                onDismiss = { back() }, alarm = chartFeed.alarmPanel,
            ) {
                when (step) {
                    "rename" -> RenameDashDialog(dash.optString("name"), onSave = { n ->
                        saveDash(JSONObject(dash.toString()).put("name", n))
                        renameOpen = false
                    }, onCancel = { back() })
                    "style" -> StyleSheet(
                        style, pageW / max(1f, pageH), chartFeed.picturesDir, chartFeed.pictureAdded, send,
                        onSetAll = { setStyles(it) }, onClose = { back() },
                    )
                    "new" -> NewDashDialog(
                        onChart = { newAsked = false; newDashboard(true) }, onEmpty = { newAsked = false; newDashboard(false) }, onCancel = { back() },
                    )
                    "hide" -> HideDashDialog(dash.optString("name"), onHide = {
                        hideAsked = false
                        editor.editing = false
                        hideDash(dash.optString("id"))
                    }, onCancel = { back() })
                    "raise" -> RaiseAnchorDialog(onRaise = {
                        send(JSONObject().put("cmd", "anchor_raise"))
                        raiseAsked = false
                    }, onCancel = { back() })
                    "anchorType" -> {
                        val p = chartFeed.vessel?.optJSONObject("position")?.optJSONObject("value")
                        AnchorTypeDialog(
                            p?.let { coordText(it.optDouble("lat"), true) } ?: "", p?.let { coordText(it.optDouble("lon"), false) } ?: "",
                            onDrop = { a, b ->
                                send(JSONObject().put("cmd", "anchor_drop").put("lat", a).put("lon", b))
                                anchorTyping = false
                            },
                            onCancel = { back() },
                        )
                    }
                    "moveView" -> {
                        // (Its own offset while editing is the top left; the one kept is shown here.)
                        val kept = DashLayout.clampOffset(offsets.optJSONArray(dash.optString("id")), grid, screen)
                        MoveViewDialog(tiles, grid, screen, kept, onMove = { x, y ->
                            val o = JSONObject(offsets.toString())
                            if (x == 0 && y == 0) o.remove(dash.optString("id")) else o.put(dash.optString("id"), org.json.JSONArray().put(x).put(y))
                            set("dashboards.offsets", o)
                        }, onDone = { viewPicking = false })
                    }
                    "reset" -> resetAsk?.let { (path, name) ->
                        DashDialog("Reset min and max") {
                            Text("Reset the min and max of $name? They start again from now.", fontSize = 17.dp.sp(), color = tc(TileInk))
                            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                                BarButton("Reset", tc(0xFF1E2A33), tc(0xFFFFFFFF), {
                                    send(JSONObject().put("cmd", "value_range_reset").put("path", path))
                                    resetAsk = null
                                    if (tiles.count(::showsRange) <= 1) resetting = false
                                })
                                BarButton("Cancel", null, tc(TileInk), { back() }, bold = false)
                            }
                        }
                    }
                    "anchorAdjust" -> anchorAdjusting?.let { a ->
                        AnchorAdjustDialog(
                            a, unitLine(Units.choiceOf(chartFeed.settings), "height").factor,
                            onChange = { anchorAdjusting = it },
                            onSave = {
                                send(JSONObject().put("cmd", "anchor_move").put("lat", a.lat).put("lon", a.lon))
                                anchorAdjusting = null
                            },
                            onCancel = { back() },
                        )
                    }
                    "list" -> ValueListDialog(
                        values.values.toList(), when (d?.type) { "percent", "bars" -> "percent"; "direction" -> "bearing"; else -> "" },
                        units, skNames, { set("dashboards.signalk_names", it) },
                        onPick = { valuePicked(it) }, onBack = { back() },
                    )
                    "zones" -> if (d != null) {
                        val inZone = d.type == "sun" || SimpleTiles.inZone(d.type)
                        ZoneListDialog(
                            if (inZone) d.zone else d.shape,
                            onPick = { draft = if (inZone) d.copy(zone = it) else d.copy(shape = it); choosingZone = false },
                            onBack = { back() },
                        )
                    }
                    "barEdit" -> barEdit?.let { e ->
                        BarEditDialog(
                            e, values[e.path]?.optString("name")?.takeIf { it.isNotEmpty() } ?: DashLayout.nameFromPath(e.path),
                            onChange = { barEdit = it },
                            onSave = {
                                val dd = draft
                                if (dd != null) draft = dd.copy(
                                    limits = dd.limits + (e.path to (e.side to e.level)),
                                    labels = if (e.label.trim().isEmpty()) dd.labels - e.path else dd.labels + (e.path to e.label.trim()),
                                )
                                barEdit = null
                            },
                            onCancel = { back() },
                        )
                    }
                    "setup" -> if (d != null && d.type == "text") TextSetupDialog(
                        d, onChange = { draft = it }, onSave = { saveDraft() }, onCancel = { back() },
                    ) else if (d != null && d.type == "image") PictureSetupDialog(
                        d,
                        // The frame is the tile's shape: the one being set up, else a new one's.
                        (tiles.firstOrNull { it.optString("id") == d.id }?.let { Cells.of(it) }?.let { it.w.toFloat() / it.h }
                            ?: DashLayout.sizeOf("image").let { (a, b) -> a.toFloat() / b }),
                        chartFeed.picturesDir, chartFeed.pictureAdded, send,
                        onChange = { draft = it }, onSave = { saveDraft() }, onCancel = { back() },
                    ) else if (d != null && (d.type == "engine" || d.type == "battery")) EngineBatterySetupDialog(
                        d, (unitIds(d.type) + d.source).distinct().map { it to unitName(d.type, it) },
                        // An engine's parts: what it sends, and those chosen.
                        Engines.PARTS.filter { p -> p.id in d.paths || values.containsKey("propulsion.${d.source}.${p.id}") },
                        onChange = { draft = it }, onChooseUnit = { id -> draft = withUnit(d, d.type, id) },
                        onSave = { saveDraft() }, onCancel = { back() },
                    ) else if (d != null && d.type == "bars") BarsSetupDialog(
                        d, nameOf = { p -> values[p]?.optString("name")?.takeIf { it.isNotEmpty() } ?: DashLayout.nameFromPath(p) },
                        onChange = { draft = it }, onAdd = { choosingValue = true },
                        onEditBar = { p ->
                            val (side, level) = d.limits[p] ?: ("" to 25)
                            barEdit = BarEdit(p, d.labels[p] ?: "", side, level)
                        },
                        onSave = { saveDraft() }, onCancel = { back() },
                    ) else if (d != null && d.type == "anchor") AnchorSetupDialog(
                        d, anchorFeet, onChange = { draft = it }, onSave = { saveDraft() }, onCancel = { back() },
                    ) else if (d != null && SimpleTiles.isOne(d.type)) SimpleSetupDialog(
                        d, onChange = { draft = it }, onChooseZone = { choosingZone = true }, onSave = { saveDraft() }, onCancel = { back() },
                    ) else if (d != null && d.type == "sun") SunSetupDialog(
                        d, onChange = { draft = it }, onChooseZone = { choosingZone = true }, onSave = { saveDraft() }, onCancel = { back() },
                    ) else if (d != null && d.type == "wind") WindSetupDialog(
                        d, values, skNames, onChange = { draft = it }, onSave = { saveDraft() }, onCancel = { back() },
                    ) else if (d != null && d.type == "tide") TideSetupDialog(
                        d, onChange = { draft = it }, onSave = { saveDraft() }, onCancel = { back() },
                    ) else if (d != null && d.type == "direction") DirectionSetupDialog(
                        d, values, skNames,
                        // What it can mark beside its own: the other directions the boat sends.
                        listOf("" to "Nothing") + values.values.filter { it.optString("kind") == "bearing" && it.optString("path") != d.path }
                            .map { it.optString("path") to it.shortName().ifEmpty { it.optString("name") } }
                            .let { l -> if (d.also.isNotEmpty() && l.none { it.first == d.also }) l + (d.also to (DashLayout.usualShort(d.also) ?: DashLayout.nameFromPath(d.also))) else l },
                        onChange = { draft = it }, onChooseValue = { choosingValue = true }, onSave = { saveDraft() }, onCancel = { back() },
                    ) else if (d != null) TileSetupDialog(
                        d, values[d.path], skNames, values[d.path]?.optString("kind")?.takeIf { it.isNotEmpty() } ?: d.kind, needleScale(d),
                        (values[d.path]?.optString("kind")?.takeIf { it.isNotEmpty() } ?: d.kind).let { k ->
                            units.shownAs(k, d.path, gaugeStart(d.path, k, Double.NaN).hi).unit
                        },
                        onChange = { draft = it }, onChooseValue = { choosingValue = true },
                        onSave = { saveDraft() }, onCancel = { back() },
                    )
                }
            }
        }
    }
}

/** A tile's face, by its type. */
@Composable
private fun TileContent(
    t: JSONObject, values: Map<String, JSONObject>, units: DashUnits, palette: String, shortLabels: Boolean, far: Boolean,
    labelAlign: String, valueAlign: String, border: Float, w: Float, h: Float, shiftS: Double, editing: Boolean, onEdit: () -> Unit,
    graphs: GraphHistory,
) {
    val type = t.optString("type")
    // A tile's name size, from its height: tiles of a height alike, taller
    // ones larger; larger with the far layout. Too long for the tile, a name ends in "…".
    val labelSize = if (far) (h * 0.18f).coerceIn(16f, 56f) else (h * 0.14f).coerceIn(13f, 40f)
    when (type) {
        "number", "percent" -> {
            val path = t.optString("path")
            val v = averaged(values[path], t.averageSeconds())
            val fullName = v?.optString("name")?.takeIf { it.isNotEmpty() }
                ?: t.optString("name").ifEmpty { DashLayout.nameFromPath(path) }
            val shortName = v?.shortName()?.takeIf { it.isNotEmpty() }
                ?: t.shortName().ifEmpty { DashLayout.usualShort(path) ?: "" }
            val name = t.optString("label").ifEmpty { if (shortLabels && shortName.isNotEmpty()) shortName else fullName }
            val level = (v?.opt("value") as? Number)?.toFloat()
            val warn = t.optJSONObject("warn")
            val minmax = when (val m = t.opt("minmax")) {
                true -> "both"
                "low", "high", "both" -> m as String
                else -> ""
            }
            val shape = t.optString("shape")
            val kind = v?.optString("kind")?.takeIf { it.isNotEmpty() } ?: t.optString("kind").ifEmpty { "number" }
            if (type == "number" && (shape == "half" || shape == "dial")) {
                val start = gaugeStart(path, kind, Double.NaN)
                val sc = t.optJSONObject("scale")
                fun shownOf(x: Double) = units.shownOf(kind, x)
                val value = (v?.opt("value") as? Number)?.toDouble() ?: Double.NaN
                fun mark(key: String, which: List<String>) =
                    if (minmax in which) (v?.opt(key) as? Number)?.toDouble()?.let(::shownOf) ?: Double.NaN else Double.NaN
                GaugeTile(
                    name = name, dial = shape == "dial",
                    scale = GaugeScale(
                        shownOf(sc?.optDouble("lo")?.takeIf { it.isFinite() } ?: start.lo),
                        shownOf(sc?.optDouble("hi")?.takeIf { it.isFinite() } ?: start.hi),
                        (if (sc != null) bandsOf(t.optJSONArray("bands")) else start.bands).map { it.copy(lo = shownOf(it.lo), hi = shownOf(it.hi)) },
                    ),
                    value = if (value.isNaN()) value else shownOf(value), shown = units.shown(v),
                    low = mark("low", listOf("low", "both")), high = mark("high", listOf("high", "both")),
                    rangeTexts = if (minmax.isNotEmpty()) units.rangeLine(v, minmax) else emptyList(),
                    stale = v?.optBoolean("stale") == true, palette = palette, labelAlign = labelAlign, labelSize = labelSize,
                    border = border, h = h,
                )
                return
            }
            if (type == "number" && shape == "graph") {
                GraphTile(
                    name = name, path = path, kind = kind, every = t.optInt("every", 10).takeIf { it in GraphHistory.EVERY } ?: 10,
                    shownPoints = t.optInt("points", 0), numberAt = t.optString("number").ifEmpty { "above" }, shiftS = shiftS,
                    units = units, nowShown = units.shown(v), stale = v?.optBoolean("stale") == true && shiftS == 0.0,
                    palette = palette, far = far, labelAlign = labelAlign, valueAlign = valueAlign, labelSize = labelSize,
                    border = border, h = h, graphs = graphs,
                )
                return
            }
            NumberTile(
                name = name, shown = units.shown(v), stale = v?.optBoolean("stale") == true,
                fraction = if (type == "percent" && level != null) level.coerceIn(0f, 1f) else -1f,
                limitSide = warn?.optString("side") ?: "", limitLevel = warn?.optDouble("level", 0.0)?.toFloat() ?: 0f,
                shape = t.optString("shape").ifEmpty { "bar" },
                rangeTexts = if (minmax.isNotEmpty()) units.rangeLine(v, minmax) else emptyList(),
                palette = palette, far = far, labelAlign = labelAlign, valueAlign = valueAlign,
                labelSize = labelSize, width = w, height = h, border = border,
            )
        }
        "direction" -> {
            val path = t.optString("path")
            val v = averaged(values[path], t.averageSeconds())
            val alsoPath = t.optString("also")
            val second = if (alsoPath.isNotEmpty()) averaged(values[alsoPath], t.averageSeconds()) else null
            fun deg(x: JSONObject?) = (x?.opt("value") as? Number)?.toDouble()?.let { Math.toDegrees(it) } ?: Double.NaN
            val fullName = v?.optString("name")?.takeIf { it.isNotEmpty() } ?: t.optString("name").ifEmpty { DashLayout.nameFromPath(path) }
            val shortName = v?.shortName()?.takeIf { it.isNotEmpty() } ?: t.shortName().ifEmpty { DashLayout.usualShort(path) ?: "" }
            // The second's short name; magnetic is shown by the "M" after the number.
            val alsoLabel = when {
                alsoPath.isEmpty() -> ""
                second != null -> second.shortName().ifEmpty { second.optString("name") }.removeSuffix(" M")
                else -> (DashLayout.usualShort(alsoPath) ?: DashLayout.nameFromPath(alsoPath)).removeSuffix(" M")
            }
            DirectionTile(
                name = t.optString("label").ifEmpty { if (shortLabels && shortName.isNotEmpty()) shortName else fullName },
                shape = t.optString("shape").ifEmpty { "rose" },
                d = DirData(
                    deg(v), path.endsWith("Magnetic"), deg(second), alsoPath.endsWith("Magnetic"), alsoLabel,
                    v?.optBoolean("stale") == true || second?.optBoolean("stale") == true,
                    tcIn(0xFF1B1F24, palette), tcIn(0xFF5B6670, palette), tcIn(0xFFD5DBE0, palette),
                    tcIn(0xFFEA580C, palette, keep = true), tcIn(0xFF0B6FA4, palette), tcIn(0xFFFFFFFF, palette),
                ),
                palette = palette, far = far, labelAlign = labelAlign, height = h, border = border,
            )
        }
        "welcome" -> WelcomeTile(palette, w, h, editing, onEdit)
        else -> ComingTile(t.optString("label").ifEmpty { t.optString("name") }.ifEmpty { DashLayout.titleOf(type) ?: type }, palette, w, h)
    }
}

/** Where a drag while editing would put a tile: "move" or "resize", and its cells. */
private data class Wanted(val id: String, val kind: String, val x: Int, val y: Int, val w: Int, val h: Int)

/** A tile just removed: from which dashboard, what to call it, and the tile, for Undo. */
private data class Removed(val dash: String, val name: String, val tile: JSONObject)

/** Kinds of tile with nothing to set up. */
private val NothingToSetUp = setOf("timeline", "follow", "mob", "welcome")

/**
 * A dot on one side of the chosen tile (its box in dp on a board `boardW` by `boardH`), dragged to
 * resize it: 24 dp drawn, 48 to touch on the screen however small the board (`scale`), though
 * never over more than a quarter of the tile, so a small one can still be moved. `key`: when the
 * drag starts afresh. `onBy`: how far the finger has gone, in the board's dp.
 */
@Composable
private fun SizeDot(
    side: String, x: Float, y: Float, w: Float, h: Float, boardW: Float, boardH: Float, scale: Float, key: Any,
    onEnd: () -> Unit, onCancel: () -> Unit, onBy: (Offset) -> Unit,
) {
    val density = LocalDensity.current
    val r = 12f / scale
    val touch = 48f / scale
    val across = side == "left" || side == "right"
    // Along its side, and how far in from it.
    val along = min(touch, if (across) h else w)
    val inside = min(touch / 2, (if (across) w else h) / 4)
    val deep = touch / 2 + inside
    val left = when (side) { "left" -> x - touch / 2; "right" -> x + w - inside; else -> x + (w - along) / 2 }
    val top = when (side) { "top" -> y - touch / 2; "bottom" -> y + h - inside; else -> y + (h - along) / 2 }
    // Its middle: on the side, but all of it on the board.
    val cx = (when (side) { "left" -> x; "right" -> x + w; else -> x + w / 2 }).coerceIn(r, max(r, boardW - r))
    val cy = (when (side) { "top" -> y; "bottom" -> y + h; else -> y + h / 2 }).coerceIn(r, max(r, boardH - r))
    val latest by androidx.compose.runtime.rememberUpdatedState(Triple(onBy, onEnd, onCancel))
    Box(
        Modifier.offset(left.dp, top.dp).size((if (across) deep else along).dp, (if (across) along else deep).dp)
            // (At the screen's edge, a drag on it isn't Android's Back.)
            .systemGestureExclusion()
            .pointerInput(key) {
                var by = Offset.Zero
                detectDragGestures(
                    onDragStart = { by = Offset.Zero }, onDragEnd = { latest.second() }, onDragCancel = { latest.third() },
                ) { change, delta ->
                    change.consume()
                    by += delta / density.density
                    latest.first(by)
                }
            }
    ) {
        Box(
            Modifier.offset((cx - r - left).dp, (cy - r - top).dp).requiredSize((2 * r).dp)
                .shadow(2.dp, CircleShape).background(tk(0xFFEA580C), CircleShape).border((3f / scale).dp, tk(0xFFFFFFFF), CircleShape)
        )
    }
}

@Composable
private fun DashControls(
    name: String, count: Int, index: Int, lockHint: Boolean, onPoke: () -> Unit, onSlide: (Int) -> Unit, onUnlock: () -> Unit,
    onReset: (() -> Unit)?, onMoveView: (() -> Unit)?,
) {
  // With Reset or Move view the buttons sit closer, and with both they're smaller, so the bar fits
  // a phone 360 dp wide.
  val extras = listOfNotNull(onReset, onMoveView).size
  val crowded = extras > 0
  val b = if (extras > 1) 48.dp else 56.dp
  Column(horizontalAlignment = Alignment.End) {
    // What to do, over the padlock, pointing at it.
    if (lockHint) {
        val orange = tk(0xFFEA580C)
        Box(Modifier.padding(bottom = 14.dp).offset(x = 8.dp)) {
            Text(
                "Tap the lock to edit this dashboard",
                Modifier.background(orange, RoundedCornerShape(10.dp)).padding(horizontal = 16.dp, vertical = 12.dp),
                fontSize = 17.dp.sp(), fontWeight = FontWeight.Bold, color = tk(0xFFFFFFFF),
            )
            // The point, under the padlock: its middle 42 in from the pill's end, the tip 8 past it.
            Canvas(Modifier.align(Alignment.BottomEnd).offset(x = (-40).dp, y = 9.dp).size(20.dp, 10.dp)) {
                drawPath(Path().apply { moveTo(0f, 0f); lineTo(size.width, 0f); lineTo(size.width / 2, size.height); close() }, orange)
            }
        }
    }
    // Solid, with a dark edge and a shadow, so it stands out over tiles and charts alike
    //.
    Row(
        Modifier.height(72.dp).shadow(10.dp, RoundedCornerShape(36.dp), clip = false).background(tc(0xFFFFFFFF), RoundedCornerShape(36.dp))
            .border(2.dp, tc(0xFF1E2A33), RoundedCornerShape(36.dp))
            .pointerInput(Unit) { detectTapGestures { onPoke() } }
            .padding(horizontal = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(if (crowded) 4.dp else 8.dp),
    ) {
        RoundButton("◀", count > 1, b) { onPoke(); onSlide(-1) }
        Column(
            Modifier.widthIn(min = if (crowded) 80.dp else 140.dp, max = if (crowded) 120.dp else 240.dp).padding(horizontal = 6.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Text(name, fontSize = 18.dp.sp(), fontWeight = FontWeight.Bold, color = tc(TileInk), maxLines = 1, overflow = TextOverflow.Ellipsis)
            Spacer(Modifier.height(6.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                repeat(count) { i ->
                    Box(Modifier.size(8.dp).clip(CircleShape).background(if (i == index) tc(0xFF1E2A33) else tc(0xFFB8C1C9)))
                }
            }
        }
        RoundButton("▶", count > 1, b) { onPoke(); onSlide(1) }
        Box(Modifier.width(1.dp).height(40.dp).background(tc(0xFFD5DBE0)))
        // Reset lows and highs, with a tile showing them: marks those tiles, and a tap on one resets it.
        if (onReset != null) Box(
            Modifier.size(b).clip(CircleShape).background(tc(0xFFF4F6F8)).border(1.dp, tc(0xFFD5DBE0), CircleShape).clickable(onClick = onReset),
            contentAlignment = Alignment.Center,
        ) { ResetIcon(tc(TileInk)) }
        // Move view, for a dashboard bigger than the screen: the whole, and the part shown.
        if (onMoveView != null) Box(
            Modifier.size(b).clip(CircleShape).background(tc(0xFFF4F6F8)).border(1.dp, tc(0xFFD5DBE0), CircleShape).clickable(onClick = onMoveView),
            contentAlignment = Alignment.Center,
        ) {
            val ink = tc(TileInk)
            val orange = tk(0xFFEA580C)
            Canvas(Modifier.size(26.dp, 20.dp)) {
                val u = size.width / 26f
                drawRoundRect(ink, Offset(1 * u, 1 * u), Size(24 * u, 18 * u), androidx.compose.ui.geometry.CornerRadius(3 * u), style = Stroke(2 * u))
                drawRoundRect(orange, Offset(9 * u, 3 * u), Size(12 * u, 9 * u), androidx.compose.ui.geometry.CornerRadius(2 * u))
            }
        }
        // The padlock: unlock to edit. While hinted, an orange ring that swells and fades.
        Box(contentAlignment = Alignment.Center) {
            if (lockHint) {
                val pulse = androidx.compose.animation.core.rememberInfiniteTransition(label = "lock")
                val k by pulse.animateFloat(
                    0f, 1f, androidx.compose.animation.core.infiniteRepeatable(tween(700), androidx.compose.animation.core.RepeatMode.Reverse),
                    label = "glow",
                )
                val orange = tk(0xFFEA580C)
                Canvas(Modifier.size(68.dp)) {
                    drawCircle(orange.copy(alpha = 1f - 0.65f * k), size.width / 2 * (0.9f + 0.35f * k) - 2.dp.toPx(), style = Stroke(4.dp.toPx()))
                }
            }
            Box(
                Modifier.size(b).clip(CircleShape).background(tc(0xFFF4F6F8))
                    .border(1.dp, tc(0xFFD5DBE0), CircleShape).clickable(onClick = onUnlock),
                contentAlignment = Alignment.Center,
            ) { Padlock(tc(TileInk)) }
        }
    }
  }
}

/** Showing a lowest or highest: a number or percentage tile with Min/Max on. */
private fun showsRange(t: JSONObject) = t.optString("type") in setOf("number", "percent") &&
    when (val m = t.opt("minmax")) { true -> true; "low", "high", "both" -> true; else -> false }

/**
 * Reset (the desktop's ResetIcon): a circular arrow, most of a turn, its head at the top right.
 */
@Composable
private fun ResetIcon(ink: Color) {
    Canvas(Modifier.size(26.dp)) {
        val u = size.width / 26f
        drawArc(ink, -60f, -270f, false, Offset(4 * u, 4 * u), Size(18 * u, 18 * u), style = Stroke(2.6f * u, cap = StrokeCap.Round))
        drawPath(Path().apply { moveTo(17.5f * u, 1 * u); lineTo(23 * u, 7.5f * u); lineTo(14.5f * u, 9.5f * u); close() }, ink)
    }
}

/**
 * A padlock (the desktop's Padlock, drawn the same): shut, both legs of the shackle in the
 * body; open, one leg lifted out to the right.
 */
@Composable
internal fun Padlock(ink: Color, open: Boolean = false) {
    Canvas(Modifier.size(26.dp, 30.dp)) {
        val u = size.width / 26f
        val stroke = Stroke(2.5f * u, cap = StrokeCap.Round)
        val top = if (open) 8f else 10f
        drawPath(Path().apply {
            moveTo(7f * u, 15f * u)
            lineTo(7f * u, top * u)
            arcTo(androidx.compose.ui.geometry.Rect(7f * u, (top - 6f) * u, 19f * u, (top + 6f) * u), 180f, 180f, false)
            lineTo(19f * u, (if (open) 11f else 15f) * u)
        }, ink, style = stroke)
        drawRect(ink, Offset(3f * u, 15f * u), Size(20f * u, 13f * u))
    }
}

@Composable
private fun RoundButton(label: String, enabled: Boolean, size: Dp, onTap: () -> Unit) {
    Box(
        Modifier.size(size).clip(CircleShape).background(tc(0xFFF4F6F8))
            .border(1.dp, tc(0xFFD5DBE0), CircleShape)
            .graphicsLayer { alpha = if (enabled) 1f else 0.35f }
            .clickable(enabled = enabled, onClick = onTap),
        contentAlignment = Alignment.Center,
    ) { Text(label, fontSize = 20.dp.sp(), color = tc(TileInk)) }
}

/**
 * dp as sp, so a tile's text keeps its size whatever the phone's font size (it's sized to fit
 * its tile, as the desktop's in pixels).
 */
@Composable
private fun Dp.sp() = with(LocalDensity.current) { this@sp.toSp() }

@Composable
private fun Float.dpSp() = with(LocalDensity.current) { this@dpSp.dp.toSp() }

private fun alignment(a: String) = when (a) { "left" -> TextAlign.Left; "right" -> TextAlign.Right; else -> TextAlign.Center }

/**
 * A number tile (docs/10 §10.5, §10.12), as the desktop's NumberTile.qml: one of the boat's
 * values with its name and unit, in the user's units. The name sits at the top, the number fills
 * the room under it; a line at the bottom for the lowest and highest, a
 * level's limit, or Not updating. A value not sent (yet) shows "--"; one that has stopped
 * updating is grayed and says so, never shown as if it were live. A percentage (`fraction` 0 to
 * 1) also shows its level as a bar or a ring, highlighted beyond its limit: a mark on the tile,
 * never an alarm.
 */
@Composable
private fun NumberTile(
    name: String, shown: Shown, stale: Boolean, fraction: Float, limitSide: String, limitLevel: Float,
    shape: String, rangeTexts: List<String>, palette: String, far: Boolean, labelAlign: String,
    valueAlign: String, labelSize: Float, width: Float, height: Float, border: Float,
) {
    fun c(day: Long) = tcIn(day, palette)
    val hasLevel = fraction >= 0
    val hasBar = hasLevel && shape == "bar"
    val hasRing = hasLevel && shape == "ring"
    val beyond = hasLevel && limitSide.isNotEmpty() &&
        (if (limitSide == "below") fraction * 100 < limitLevel else fraction * 100 > limitLevel)
    val margin = 8f + border
    val inner = width - 2 * margin
    val measurer = rememberTextMeasurer()
    val density = LocalDensity.current
    fun widthOf(text: String, sizeDp: Float, bold: Boolean): Float = with(density) {
        measurer.measure(text, TextStyle(fontSize = sizeDp.dp.toSp(), fontWeight = if (bold) FontWeight.Bold else FontWeight.Normal))
            .size.width.toDp().value
    }
    val numberColor = when { stale -> c(0xFF9AA3AB); beyond -> c(0xFFD92D20); else -> c(TileInk) }

    if (hasRing) {
        // A circle: the label above it, and a ring that fills as the level does with the number in it.
        Column(Modifier.fillMaxSize().padding(margin.dp)) {
            Text(
                name + if (beyond) " · " + (if (limitSide == "below") "Low" else "High") else "",
                Modifier.fillMaxWidth(), fontSize = labelSize.dpSp(), maxLines = 1, overflow = TextOverflow.Ellipsis,
                textAlign = alignment(labelAlign), fontWeight = if (far || beyond) FontWeight.Bold else FontWeight.Normal,
                color = if (beyond) c(0xFFD92D20) else if (far) c(TileInk) else c(TileSoft),
            )
            BoxWithConstraints(Modifier.fillMaxSize().padding(top = 4.dp), contentAlignment = Alignment.Center) {
                val d = max(16f, min(maxWidth.value, maxHeight.value))
                val stroke = max(4f, d * 0.13f)
                val track = c(0xFFD5DBE0)
                val levelColor = if (stale) c(0xFF9AA3AB) else if (beyond) c(0xFFD92D20) else c(0xFF0B6FA4)
                val mark = c(TileInk)
                Canvas(Modifier.size(d.dp)) {
                    val s = stroke * density.density
                    val r = Size(size.width - s, size.height - s)
                    val tl = Offset(s / 2, s / 2)
                    drawArc(track, -90f, 359.9f, false, tl, r, style = Stroke(s))
                    drawArc(levelColor, -90f, min(359.9f, 360f * fraction), false, tl, r, style = Stroke(s, cap = StrokeCap.Round))
                    if (limitSide.isNotEmpty()) {
                        val a = Math.toRadians((limitLevel / 100 * 360 - 90).toDouble())
                        val cx = size.width / 2
                        val rad = size.width / 2
                        val o = Offset(cx + (rad + 2 * density.density) * kotlin.math.cos(a).toFloat(), cx + (rad + 2 * density.density) * kotlin.math.sin(a).toFloat())
                        val i = Offset(cx + (rad - s - 2 * density.density) * kotlin.math.cos(a).toFloat(), cx + (rad - s - 2 * density.density) * kotlin.math.sin(a).toFloat())
                        drawLine(mark, o, i, strokeWidth = 3 * density.density)
                    }
                }
                val text = shown.text + shown.unit
                val room = d - 2 * stroke - 6
                val size = min(d * 0.3f, room / max(0.5f, widthOf(text, 100f, true) / 100f))
                Text(text, fontSize = max(8f, size).dpSp(), fontWeight = FontWeight.Bold, color = numberColor, maxLines = 1)
            }
        }
        return
    }

    // The bottom line: Not updating, the limit passed, the lowest and highest (the first form that fits).
    val footSize = (labelSize * 0.6f).coerceIn(12f, 20f)
    val beyondText = if (beyond && !stale) (if (limitSide == "below") "Below " else "Above ") + Math.round(limitLevel) + " %" else ""
    val beyondW = if (beyondText.isNotEmpty()) widthOf(beyondText, footSize, true) + 6 else 0f
    val markRoom = LocalMarkRoom.current
    // Beside the mark; centered across the tile where there's room for that.
    fun footRoom(text: String) = inner - markRoom * if (labelAlign == "center" && widthOf(text, footSize, false) <= inner - 2 * markRoom - beyondW) 2 else 1
    val range = if (stale || rangeTexts.isEmpty()) "" else rangeTexts.firstOrNull { widthOf(it, footSize, false) <= inner - markRoom - beyondW } ?: rangeTexts.last()
    val hasFoot = stale || beyondText.isNotEmpty() || range.isNotEmpty()

    Column(Modifier.fillMaxSize().padding(margin.dp)) {
        Text(
            name, Modifier.fillMaxWidth(), fontSize = labelSize.dpSp(), fontWeight = FontWeight.Bold, color = c(TileInk),
            maxLines = 1, overflow = TextOverflow.Ellipsis, textAlign = alignment(labelAlign),
        )
        // The number: as tall as fits, as wide as fits, up to a limit.
        BoxWithConstraints(Modifier.weight(1f).fillMaxWidth().padding(top = 2.dp, bottom = 2.dp), contentAlignment = Alignment.Center) {
            val roomH = max(10f, maxHeight.value)
            val roomW = maxWidth.value
            val unitShare = if (shown.side.isNotEmpty()) 0.45f else 0.38f
            val across = (widthOf(shown.text, 100f, true) +
                (if (shown.unit.isNotEmpty()) unitShare * widthOf(shown.unit, 100f, shown.side.isNotEmpty()) + 6 else 0f)) / 100f
            val size = max(14f, minOf(roomH / 1.2f, if (far) 260f else 180f, (roomW - if (shown.unit.isNotEmpty()) 6f else 0f) / max(0.5f, across)))
            Row(Modifier.fillMaxWidth(), horizontalArrangement = when (valueAlign) {
                "left" -> Arrangement.Start; "right" -> Arrangement.End; else -> Arrangement.Center
            }) {
                Text(shown.text, Modifier.alignByBaseline(), fontSize = size.dpSp(), fontWeight = FontWeight.Bold, color = numberColor, maxLines = 1, softWrap = false)
                if (shown.unit.isNotEmpty()) {
                    Spacer(Modifier.width(6.dp))
                    Text(
                        shown.unit, Modifier.alignByBaseline(), fontSize = max(11f, size * unitShare).dpSp(), maxLines = 1, softWrap = false,
                        fontWeight = if (shown.side.isNotEmpty()) FontWeight.Bold else FontWeight.Normal,
                        color = when {
                            stale -> c(0xFF9AA3AB)
                            shown.side == "port" -> tcIn(0xFFC81E1E, palette, keep = true)
                            shown.side == "starboard" -> tcIn(0xFF15803D, palette, keep = true)
                            else -> c(TileSoft)
                        },
                    )
                }
            }
        }
        // The level: a bar, with a mark at the limit, above the bottom line.
        if (hasBar) {
            val track = c(0xFFD5DBE0)
            val fill = if (beyond) c(0xFFD92D20) else c(0xFF0B6FA4)
            val mark = c(TileInk)
            Canvas(Modifier.fillMaxWidth().height(26.dp)) {
                val dp = density.density
                val r = androidx.compose.ui.geometry.CornerRadius(6 * dp)
                drawRoundRect(track, Offset(0f, 10 * dp), Size(size.width, 12 * dp), r)
                drawRoundRect(fill, Offset(0f, 10 * dp), Size(size.width * fraction, 12 * dp), r)
                if (limitSide.isNotEmpty()) {
                    val x = (limitLevel / 100 * size.width - 1.5f * dp).coerceIn(0f, size.width - 3 * dp)
                    drawRect(mark, Offset(x, 5 * dp), Size(3 * dp, 22 * dp))
                }
            }
        }
        if (hasFoot) {
            val twoSided = markRoom > 0 && footRoom(range) < inner - markRoom
            Row(Modifier.fillMaxWidth().padding(start = if (twoSided) markRoom.dp else 0.dp, end = markRoom.dp), horizontalArrangement = when (labelAlign) {
                "left" -> Arrangement.Start; "right" -> Arrangement.End; else -> Arrangement.Center
            }) {
                if (stale) Text("Not updating", fontSize = footSize.dpSp(), color = c(0xFF9A3412), maxLines = 1)
                if (beyondText.isNotEmpty()) Text(beyondText, fontSize = footSize.dpSp(), fontWeight = FontWeight.Bold, color = c(0xFFD92D20), maxLines = 1)
                if (beyondText.isNotEmpty() && range.isNotEmpty()) Spacer(Modifier.width(6.dp))
                if (range.isNotEmpty()) Text(range, fontSize = footSize.dpSp(), color = c(TileSoft), maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
    }
}

/**
 * The Getting started tile: on the Default dashboard, how to make it your
 * own, with a button that unlocks it for editing. Like any tile, removed once read.
 */
@Composable
private fun WelcomeTile(palette: String, width: Float, height: Float, editing: Boolean, onEdit: () -> Unit) {
    val body = (min(height * 0.075f, width * 0.05f)).coerceIn(13f, 22f)
    Column(
        Modifier.fillMaxSize().padding(start = 10.dp, end = 10.dp, bottom = 10.dp, top = 10.dp),
        verticalArrangement = Arrangement.spacedBy((body * 0.5f).dp),
    ) {
        Text(
            if (editing) "Editing your dashboard" else "Make this dashboard yours",
            fontSize = (body * 1.3f).dpSp(), fontWeight = FontWeight.Bold, color = tcIn(TileInk, palette),
        )
        Text(
            if (editing) "• Drag a tile to move it.\n• Tap a tile to set it up or remove it, this one too.\n• Then drag a dot on its side to resize it.\n" +
                "• Tap Add, or an empty space, to add a tile.\n\nTap Done when you've finished."
            else "Show the numbers you care about, the tide, the wind, and more. Swipe left or right for your other dashboards.",
            fontSize = body.dpSp(), color = tcIn(0xFF3D4650, palette), lineHeight = (body * 1.3f).dpSp(),
        )
        if (!editing) {
            Box(
                Modifier.padding(top = (body * 0.5f).dp).height(max(44f, body * 2.4f).dp)
                    .clip(RoundedCornerShape(8.dp)).background(tk(0xFFEA580C)).clickable(onClick = onEdit).padding(horizontal = 20.dp),
                contentAlignment = Alignment.Center,
            ) { Text("Edit dashboard", fontSize = body.dpSp(), fontWeight = FontWeight.Bold, color = tk(0xFFFFFFFF)) }
        }
    }
}

/** A kind of tile this app doesn't show yet: its name, and that it's coming. */
@Composable
private fun ComingTile(title: String, palette: String, width: Float, height: Float) {
    val size = (min(height * 0.12f, width * 0.08f)).coerceIn(13f, 24f)
    Column(Modifier.fillMaxSize().padding(10.dp), verticalArrangement = Arrangement.Center, horizontalAlignment = Alignment.CenterHorizontally) {
        Text(title, fontSize = size.dpSp(), fontWeight = FontWeight.Bold, color = tcIn(TileInk, palette), maxLines = 2, textAlign = TextAlign.Center)
        Text("Not on Android yet", fontSize = (size * 0.75f).dpSp(), color = tcIn(TileSoft, palette), maxLines = 1)
    }
}
