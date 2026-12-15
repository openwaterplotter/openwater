package com.openwaterplotter.chartplotter

import org.json.JSONArray
import org.json.JSONObject
import uniffi.chartcore_uniffi.dashCall
import uniffi.chartcore_uniffi.shownValue
import uniffi.chartcore_uniffi.unitLine
import java.util.Locale
import kotlin.math.abs
import kotlin.math.floor
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

// The dashboard's grid in pixels (docs/10 §10.3, §10.6, §10.12), as the desktop's
// DashLayout.js, and the dashboards' rules, which are the core's (`dashRule`): no Compose. A dashboard is the same JSON on every platform
// (setting "dashboards.list", and .owdash files): {id, name, style, layouts: [{cols, rows,
// tiles: [{id, type, x, y, w, h, ...}]}]}, so it's kept as JSON here too, and a tile's fields
// this app doesn't know yet are kept as they are.

/** A grid of `cols` x `rows` cells, each `cellW` x `cellH` pixels. */
internal data class DashGrid(val cols: Int, val rows: Int, val cellW: Float, val cellH: Float)

internal object DashLayout {
    /** A cell is about 1 cm on the screen (docs/10 §10.3), never smaller than a finger's 9 mm. */
    const val CELL_MM = 10f

    /** A kind of tile (the core's): its smallest and usual size in cells, and its name in Add. */
    private class Kind(val min: Pair<Int, Int>, val size: Pair<Int, Int>, val title: String)
    // The kinds don't change: asked of the core once each.
    private val kinds = java.util.concurrent.ConcurrentHashMap<String, Kind>()
    private fun kind(type: String): Kind = kinds.getOrPut(type) {
        val k = dashRule("kind", JSONObject().put("type", type)) as? JSONObject
        fun pair(n: String) = k?.optJSONArray(n)?.let { it.optInt(0, 1) to it.optInt(1, 1) } ?: (1 to 1)
        Kind(pair("min"), pair("size"), k?.optString("title") ?: "")
    }

    /** A kind's smallest size, [w, h] in cells. */
    fun minOf(type: String): Pair<Int, Int> = kind(type).min
    /**
     * A new tile's usual size, in a look that may be wide or tall (a wind strip, a tide curve).
     */
    fun sizeOf(type: String, shape: String = ""): Pair<Int, Int> =
        (dashRule("size_for", JSONObject().put("type", type).put("shape", shape)) as? JSONArray)
            ?.let { it.optInt(0, 2) to it.optInt(1, 2) } ?: kind(type).size
    /** What a kind of tile is called (the Add list); null for one not known. */
    fun titleOf(type: String): String? = kind(type).title.ifEmpty { null }

    /**
     * The grid for a page of width x height pixels at pxPerMm: whole cells of about CELL_MM,
     * stretched a little so they fill the page exactly ("a bigger window has more cells, not
     * bigger ones"). At least 1 x 1.
     */
    fun grid(width: Float, height: Float, pxPerMm: Float): DashGrid {
        val cell = max(1f, CELL_MM * pxPerMm)
        val cols = max(1, floor(width / cell).toInt())
        val rows = max(1, floor(height / cell).toInt())
        return DashGrid(cols, rows, width / cols, height / rows)
    }

    /** How far a layout's tiles reach, cols to rows (at least one cell each way). */
    fun reach(layout: JSONObject?): Pair<Int, Int> {
        var cols = 1
        var rows = 1
        tilesOf(layout).forEach { cols = max(cols, it.x + it.w); rows = max(rows, it.y + it.h) }
        return cols to rows
    }

    /**
     * The grid a dashboard is on: `screen`'s cells, or as far as any tile reaches when that's
     * farther, so a dashboard made on a bigger screen is all there, past this one's edges.
     */
    fun fullGrid(screen: DashGrid, layout: JSONObject?): DashGrid {
        val (c, r) = reach(layout)
        return screen.copy(cols = max(screen.cols, c), rows = max(screen.rows, r))
    }

    /**
     * Whether a layout's tiles stop short of `screen`'s edges, so "Fill the screen" would stretch
     * them; a layout with no tiles never does.
     */
    fun stretches(screen: DashGrid, layout: JSONObject?): Boolean {
        if (tilesOf(layout).isEmpty()) return false
        val (c, r) = reach(layout)
        return c < screen.cols || r < screen.rows
    }

    /**
     * The grid such a layout is stretched on: along a way its tiles stop short, only as many cells
     * as they reach, each wider (or taller) so they meet the screen's edge.
     */
    fun stretchedGrid(screen: DashGrid, layout: JSONObject?): DashGrid {
        val (c, r) = reach(layout)
        val full = fullGrid(screen, layout)
        val across = c < screen.cols
        val down = r < screen.rows
        return DashGrid(
            if (across) c else full.cols, if (down) r else full.rows,
            if (across) screen.cellW * screen.cols / c else screen.cellW,
            if (down) screen.cellH * screen.rows / r else screen.cellH,
        )
    }

    /**
     * Which part of a `full` grid bigger than `screen` shows: the cell at the screen's top left,
     * kept so the screen stays on the grid. Anything not a pair of numbers: 0, 0.
     */
    fun clampOffset(o: JSONArray?, full: DashGrid, screen: DashGrid): Pair<Int, Int> {
        val x = (o?.opt(0) as? Number)?.toDouble()?.roundToInt() ?: 0
        val y = (o?.opt(1) as? Number)?.toDouble()?.roundToInt() ?: 0
        return x.coerceIn(0, max(0, full.cols - screen.cols)) to y.coerceIn(0, max(0, full.rows - screen.rows))
    }

    /** Tiles as the core reads them: their ids and places. */
    private fun json(tiles: List<Cells>): JSONArray = JSONArray().apply {
        tiles.forEach { put(JSONObject().put("id", it.id).put("x", it.x).put("y", it.y).put("w", it.w).put("h", it.h)) }
    }
    private fun cellsOf(o: Any?): Cells? = (o as? JSONObject)?.let { Cells.of(it) }

    /**
     * Whether a w x h tile fits at x, y on a cols x rows grid without covering any of `tiles`
     * (the one with id `ignore`, the tile being moved, aside).
     */
    fun free(tiles: List<Cells>, cols: Int, rows: Int, x: Int, y: Int, w: Int, h: Int, ignore: String = ""): Boolean =
        dashRule(
            "free",
            JSONObject().put("tiles", json(tiles)).put("cols", cols).put("rows", rows)
                .put("x", x).put("y", y).put("w", w).put("h", h).put("ignore", ignore),
        ) == true

    /** The biggest free space (in cells) between `tiles`; null if there's none. */
    fun biggestFree(tiles: List<Cells>, cols: Int, rows: Int): Cells? =
        cellsOf(dashRule("biggest_free", JSONObject().put("tiles", json(tiles)).put("cols", cols).put("rows", rows)))

    /**
     * Where a new tile of `type` goes and how big (as the desktop): at the
     * tapped cell (x, y), or with none (x < 0) on the screen (screenCols x screenRows) first, at
     * its look's usual size or smaller down to its least. Null if it fits nowhere.
     */
    fun newTile(tiles: List<Cells>, grid: DashGrid, screen: DashGrid, type: String, shape: String, x: Int, y: Int): Cells? =
        cellsOf(
            dashRule(
                "new_tile",
                JSONObject().put("tiles", json(tiles)).put("cols", grid.cols).put("rows", grid.rows)
                    .put("screen_cols", screen.cols).put("screen_rows", screen.rows)
                    .put("type", type).put("shape", shape).put("x", x).put("y", y),
            )
        )

    /** The arrangement to show: the dashboard's latest. Null when it has none. */
    fun layoutOf(dash: JSONObject?): JSONObject? =
        if (dash == null) null else dashRule("layout_of", JSONObject().put("dash", dash)) as? JSONObject

    /** A layout's tiles, where they are (a tile without a whole place is left out). */
    fun tilesOf(layout: JSONObject?): List<Cells> = layout?.optJSONArray("tiles").objects().mapNotNull { Cells.of(it) }

    /**
     * The dashboard (a copy) with `tiles` as its one arrangement, its grid reaching every tile.
     */
    fun withTiles(dash: JSONObject, cols: Int, rows: Int, tiles: List<JSONObject>): JSONObject =
        dashRule(
            "with_tiles",
            JSONObject().put("dash", dash).put("cols", cols).put("rows", rows).put("tiles", JSONArray(tiles)),
        ) as? JSONObject ?: JSONObject(dash.toString())

    /**
     * The Default dashboard for a cols x rows grid (docs/10 §10.12), from the values the boat
     * sends (`paths`, with the core's names and short names).
     */
    fun makeDefault(cols: Int, rows: Int, paths: List<String>, names: Map<String, String>, shorts: Map<String, String>): JSONObject =
        dashRule(
            "make_default",
            JSONObject().put("cols", cols).put("rows", rows).put("paths", JSONArray(paths))
                .put("names", JSONObject(names as Map<*, *>)).put("shorts", JSONObject(shorts as Map<*, *>)),
        ) as? JSONObject ?: JSONObject()

    /** The second dashboard a new install has: at anchor. */
    fun anchoringDashboard(): JSONObject = dashRule("anchoring") as? JSONObject ?: JSONObject()

    /**
     * Words for a value from its Signal K path, for a tile whose value isn't being sent (so the
     * core hasn't named it): "environment.depth.belowKeel" -> "Depth below keel".
     */
    fun nameFromPath(path: String): String = dashRule("name_from_path", JSONObject().put("path", path)) as? String ?: path
    /** A usual value's short name ("SOG"), null for the rest. */
    fun usualShort(path: String): String? =
        (dashRule("usual_short", JSONObject().put("path", path)) as? String)?.ifEmpty { null }

    /** A new tile id in a layout: "t" and the next free number. */
    fun newTileId(tiles: List<Cells>): String = dashRule("new_tile_id", JSONObject().put("tiles", json(tiles))) as? String ?: "t1"

    /** The most dashboards kept. */
    val MOST_DASHBOARDS: Int get() = (dashRule("most_dashboards") as? Number)?.toInt() ?: 20

    /** The list with dashboard `id` moved `by` places (-1: up, earlier in the swipe order). */
    fun moved(dashes: List<JSONObject>, id: String, by: Int): List<JSONObject> =
        (dashRule("moved", JSONObject().put("dashes", JSONArray(dashes)).put("id", id).put("by", by)) as? JSONArray)
            .objects().ifEmpty { dashes }

    /**
     * `dashes` with `incoming` (from a file) added at the end, each with an id of its own and a
     * name not already used; as many as there's room for: the list, how many were added and
     * how many weren't.
     */
    fun withImported(dashes: List<JSONObject>, incoming: List<JSONObject>): Triple<List<JSONObject>, Int, Int> {
        val r = dashRule("with_imported", JSONObject().put("dashes", JSONArray(dashes)).put("incoming", JSONArray(incoming))) as? JSONObject
            ?: return Triple(dashes, 0, incoming.size)
        return Triple(r.optJSONArray("list").objects(), r.optInt("added"), r.optInt("skipped"))
    }

    /**
     * What a dashboard was made on: its grid (cols x rows, as laid out), the screen that is
     * roughly, corner to corner, in inches, and its tiles' count.
     */
    class Made(val cols: Int, val rows: Int, val inches: Int, val tiles: Int)
    fun madeOn(dash: JSONObject): Made? = (dashRule("made_on", JSONObject().put("dash", dash)) as? JSONObject)?.let {
        Made(it.optInt("cols"), it.optInt("rows"), it.optInt("inches"), it.optInt("tiles"))
    }

    /** A new dashboard id: "d" and the next free number. */
    fun newDashId(dashes: List<JSONObject>): String = dashRule("new_dash_id", JSONObject().put("dashes", JSONArray(dashes))) as? String ?: "d1"
}

/**
 * A dashboard rule by name, the core's (chartcore dash.rs), the desktop's too:
 * the answer (a JSONObject, JSONArray, String, Number or Boolean), null for none or a bad call.
 */
internal fun dashRule(op: String, args: JSONObject = JSONObject()): Any? {
    val r = dashCall(op, args.put("app", "android").toString())
    if (r.isEmpty()) return null
    return JSONObject(r).opt("r").takeUnless { it == JSONObject.NULL }
}

/** A tile's place on the grid, in cells, and its id. */
internal data class Cells(val id: String, val x: Int, val y: Int, val w: Int, val h: Int) {
    companion object {
        fun of(t: JSONObject?): Cells? {
            if (t == null) return null
            fun n(k: String) = (t.opt(k) as? Number)?.toInt()
            val x = n("x") ?: return null
            val y = n("y") ?: return null
            val w = n("w") ?: return null
            val h = n("h") ?: return null
            return Cells(t.optString("id"), x, y, w, h)
        }
    }
}

/**
 * A value as a tile shows it: the number, its unit, and for an angle its side ("port",
 * "starboard"), for the P and S in red and green.
 */
internal data class Shown(val text: String, val unit: String, val side: String = "")

/**
 * A boat value (the core's state.boat_values) in the user's units (docs/10 §10.4: a tile never
 * hard-codes knots or feet), as the desktop's valueText. Values come in SI units.
 */
internal class DashUnits(settings: JSONObject) {
    private val choice = Units.choiceOf(settings)

    fun shown(v: JSONObject?): Shown {
        if (v == null || v.isNull("value")) return Shown("--", "")
        val kind = v.optString("kind")
        if (kind == "text") return Shown(v.optString("value"), "")
        val x = (v.opt("value") as? Number)?.toDouble() ?: return Shown(v.optString("value"), "")
        return shownAs(kind, v.optString("path"), x)
    }

    /** The core writes it (chartcore::text, the desktop's too). */
    fun shownAs(kind: String, path: String, x: Double): Shown =
        shownValue(choice, kind, path, x).let { Shown(it.text, it.unit, it.side) }

    /**
     * A kind's unit as a line, shown = SI × f + o (f, o): the units `shownAs` writes, for a
     * needle's scale typed in the user's units and kept in SI, and a graph's line.
     */
    fun conv(kind: String): Pair<Double, Double> = unitLine(choice, kind).let { it.factor to it.offset }
    fun shownOf(kind: String, si: Double) = conv(kind).let { (f, o) -> si * f + o }
    fun siOf(kind: String, shown: Double) = conv(kind).let { (f, o) -> (shown - o) / f }

    /**
     * The lowest and highest since a reset as a line, longest form first: the first that fits
     * is shown. `which`: "low", "high" or "both".
     */
    fun rangeLine(v: JSONObject?, which: String): List<String> {
        if (v == null || which.isEmpty()) return emptyList()
        val low = (v.opt("low") as? Number)?.toDouble() ?: return emptyList()
        val high = (v.opt("high") as? Number)?.toDouble() ?: return emptyList()
        val kind = v.optString("kind")
        val path = v.optString("path")
        val a = shownAs(kind, path, low)
        val b = shownAs(kind, path, high)
        val u = if (b.side.isEmpty() && b.unit.isNotEmpty()) " " + b.unit else ""
        return when (which) {
            "low" -> listOf("Min ${a.text}$u", "Min ${a.text}")
            "high" -> listOf("Max ${b.text}$u", "Max ${b.text}")
            else -> {
                // "to" before a negative number: "-1.3 – -1.0" reads badly.
                val dash = if (b.text.startsWith("-")) " to " else " – "
                listOf("Min ${a.text} · Max ${b.text}$u", "${a.text}$dash${b.text}$u", "${a.text}$dash${b.text}")
            }
        }
    }
}

/**
 * A latitude (`isLat`) or longitude as degrees and decimal minutes, "47°40.912′ N" (the
 * desktop's positionText, "dm").
 */
internal fun coordText(v: Double, isLat: Boolean): String {
    if (!v.isFinite()) return "--"
    val a = abs(v)
    var deg = a.toInt()
    var min = Math.round((a - deg) * 60000) / 1000.0
    if (min >= 60) { deg += 1; min -= 60 }
    val side = if (isLat) (if (v < 0) "S" else "N") else (if (v < 0) "W" else "E")
    return deg.toString().padStart(if (isLat) 2 else 3, '0') + "°" + "%06.3f".format(Locale.US, min) + "′ " + side
}

/**
 * A latitude (`isLat`) or longitude typed by hand (the anchor tile; the desktop's parseCoord), in
 * any of the ways it's usually written: "47 41.107 N", "47°41.107′ N", "47 41 06.4 N", "47.6851",
 * "-122.5", "N 47 41.107". NaN when it isn't one, or is out of range.
 */
internal fun parseCoord(text: String, isLat: Boolean): Double {
    var s = text.trim().uppercase(Locale.US)
    if (s.isEmpty()) return Double.NaN
    var sign = 1
    val sides = if (isLat) "NS" else "EW"
    val letters = Regex("[NSEW]").findAll(s).map { it.value }.toList()
    if (letters.isNotEmpty()) {
        if (letters.size > 1 || letters[0] !in sides) return Double.NaN
        // First or last, not between the numbers.
        if (!Regex("^[NSEW]|[NSEW]$").containsMatchIn(s)) return Double.NaN
        if (letters[0] == "S" || letters[0] == "W") sign = -1
        s = s.replaceFirst(Regex("[NSEW]"), " ")
    }
    if (Regex("""^\s*-""").containsMatchIn(s)) {
        if (sign < 0) return Double.NaN
        sign = -1
        s = s.replaceFirst("-", " ")
    }
    // Commas as decimal points, the degree, minute and second marks as spaces.
    s = s.replace(',', '.').replace(Regex("[°º'′’\"″”:]"), " ").trim()
    if (!Regex("""^\d+(\.\d+)?(\s+\d+(\.\d+)?){0,2}$""").matches(s)) return Double.NaN
    val parts = s.split(Regex("""\s+""")).map { it.toDouble() }
    // Minutes and seconds under 60; only the last part may have a fraction.
    for (i in 1 until parts.size) if (parts[i] >= 60) return Double.NaN
    for (j in 0 until parts.size - 1) if (parts[j] % 1 != 0.0) return Double.NaN
    val v = parts[0] + (parts.getOrNull(1) ?: 0.0) / 60 + (parts.getOrNull(2) ?: 0.0) / 3600
    if (v > (if (isLat) 90 else 180)) return Double.NaN
    return sign * v
}

