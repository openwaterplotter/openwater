package com.openwaterplotter.chartplotter

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.selection.selectable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.json.JSONArray

// ---- The speed strip's figures (mock-ups on the canvas, page "strip"): a tap
// on the strip shows every figure in a card under it, grouped (the boat, the next route point, the
// end of the route), with "Choose what the strip shows": up to three on a phone (five on a wide
// screen), in order, kept on this device (the core's setting "chart.strip"). ----

private val Ink get() = tc(0xFF1B1F24)
private val Soft get() = tc(0xFF5B6670)
private val Dark get() = tc(0xFF1E2A33)

/** What the strip can show, by id, and its name. */
internal val StripChoices = listOf(
    "speed" to "Speed",
    "course" to "Course",
    "depth" to "Depth",
    "wind" to "Wind",
    "next_distance" to "Distance to route point",
    "next_time" to "Time to route point",
    // (VMG, as the route bar had it.)
    "next_vmg" to "VMG to route point",
    "end_distance" to "Distance to route end",
    "end_arrival" to "Estimated arrival time",
)

/**
 * The strip as it was before it could be chosen: the speed, the next route point, and on a wide
 * screen the end.
 */
internal fun stripDefaults(wide: Boolean) =
    listOf("speed", "next_distance", "next_time") + if (wide) listOf("end_distance", "end_arrival") else emptyList()

internal fun stripMost(wide: Boolean) = if (wide) 5 else 3

/** The boat's own figures, as the strip and its card show them. */
internal class StripFigures(
    val speed: String?,
    /** "Course" or "Heading", and the bearing. */
    val course: Pair<String, String>?,
    val depth: Shown?,
    val wind: Shown?,
) {
    companion object {
        fun of(boat: BoatState?, values: JSONArray, units: Units, dash: DashUnits): StripFigures {
            val fresh = boat?.takeIf { !it.stale }
            val way = when (fresh?.orientationSource) {
                "heading" -> "Heading"
                "cog", "last_cog" -> "Course"
                else -> null
            }
            fun value(vararg paths: String) = paths.firstNotNullOfOrNull { p ->
                values.objects().firstOrNull { it.optString("path") == p && !it.optBoolean("stale") }
            }?.let { dash.shown(it) }
            return StripFigures(
                speed = fresh?.sog?.let(units::speed),
                course = if (way != null && fresh?.orientationDeg != null) way to units.bearing(fresh.orientationDeg).removeSuffix(" T") else null,
                depth = value("environment.depth.belowTransducer", "environment.depth.belowKeel", "environment.depth.belowSurface"),
                wind = value("environment.wind.speedApparent"),
            )
        }
    }
}

/**
 * One figure's text, as the strip shows it: "—" when it has no value yet (no depth from the
 * boat, no time to the route point while still), so what was chosen keeps its place and three
 * chosen always show three. Null only for the route's figures when not following.
 */
internal fun stripText(id: String, route: RouteInfo?, units: Units, f: StripFigures): String? {
    val following = route != null && route.following
    val next = route?.next.takeIf { following }
    return when (id) {
        "speed" -> f.speed ?: "—"
        "course" -> f.course?.second ?: "—"
        "depth" -> f.depth?.let { it.text + " " + it.unit } ?: "—"
        "wind" -> f.wind?.let { it.text + " " + it.unit } ?: "—"
        "next_distance" -> next?.let {
            route?.json?.optJSONObject("to_next")?.optDouble("distance_m")?.takeIf { it.isFinite() }?.let(units::distance) ?: "—"
        }
        "next_time" -> next?.let { units.duration(route?.num("next_eta_s")) }
        "next_vmg" -> next?.let { route?.num("vmg_knots")?.let(units::speed) ?: "—" }
        "end_distance" -> if (following) route.num("remaining_m")?.let(units::distance) ?: "—" else null
        "end_arrival" -> if (following) route.num("final_eta_s")?.let(units::clockIn) ?: "—" else null
        else -> null
    }
}

/** The strip's cells for `ids`, in order; the route's only while following. */
internal fun stripCells(ids: List<String>, route: RouteInfo?, units: Units, f: StripFigures): List<@Composable () -> Unit> =
    ids.mapNotNull { id -> stripText(id, route, units, f)?.let { stripCell(id, it, route) } }

/**
 * One cell of the strip, `t` its text. (The chooser draws the same, so what it shows is the strip.)
 */
internal fun stripCell(id: String, t: String, route: RouteInfo?): @Composable () -> Unit = when (id) {
    "next_distance" -> ({ route?.next?.takeIf { route.following }?.let { CardPointNumber(it + 1) }; Figures(t) })
    // "VMG" small before it, so it isn't taken for the boat's speed.
    "next_vmg" -> ({ Figures("VMG $t") })
    "end_distance" -> ({ RowIcon(AppIcons.Flag, tt(RouteBlue)); Figures(t) })
    else -> ({ Figures(t) })
}

/** Every figure, grouped, under the strip. */
@Composable
internal fun StripCard(route: RouteInfo?, units: Units, f: StripFigures) {
    val tall = LocalConfiguration.current.screenHeightDp.dp * 0.7f
    Surface(
        shape = RoundedCornerShape(20.dp), color = LookCard, shadowElevation = 6.dp,
        modifier = Modifier.padding(horizontal = 16.dp).widthIn(max = 420.dp).fillMaxWidth(),
    ) {
        Column(Modifier.heightIn(max = tall).verticalScroll(rememberScrollState()).padding(start = 12.dp, end = 12.dp, top = 0.dp, bottom = 12.dp)) {
            // Panels (mock-up "1 · Panels"): each group a gray panel with lines
            // between its figures, its name a small label above; no notes under the names.
            CardGroup("The boat", listOfNotNull(
                "Speed" to (f.speed ?: "—"),
                f.course?.let { (way, b) -> way to b },
                f.depth?.let { "Depth" to it.text + " " + it.unit },
                f.wind?.let { "Wind" to it.text + " " + it.unit },
            ))
            if (route != null && route.following) {
                route.next?.let { n ->
                    val leg = route.json.optJSONObject("to_next")
                    CardGroup("To route point ${n + 1}", listOfNotNull(
                        leg?.optDouble("distance_m")?.takeIf { it.isFinite() }?.let { "Distance" to units.distance(it) },
                        "Time" to units.duration(route.num("next_eta_s")),
                        leg?.optDouble("bearing_deg")?.takeIf { it.isFinite() }?.let { "Bearing" to units.bearing(it) },
                        "Velocity made good" to (route.num("vmg_knots")?.let(units::speed) ?: "—"),
                    ), point = n + 1)
                }
                route.num("remaining_m")?.let { d ->
                    CardGroup("To the end", listOfNotNull(
                        "Distance" to units.distance(d),
                        "Arrives" to (route.num("final_eta_s")?.let(units::clockIn) ?: "—"),
                    ), flag = true)
                }
            }
        }
    }
}

@Composable
private fun CardGroup(title: String, rows: List<Pair<String, String>>, point: Int? = null, flag: Boolean = false) {
    Row(Modifier.padding(start = 4.dp, top = 12.dp, bottom = 6.dp), verticalAlignment = Alignment.CenterVertically) {
        if (point != null) { CardPointNumber(point); Spacer(Modifier.width(8.dp)) }
        if (flag) { RowIcon(AppIcons.Flag, tt(RouteBlue), 18.dp); Spacer(Modifier.width(8.dp)) }
        Text(title.uppercase(), fontSize = 12.sp, fontWeight = FontWeight.Bold, letterSpacing = 0.7.sp, color = LookSoft)
    }
    Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp)).background(tc(0xFFF1F4F6)).padding(horizontal = 12.dp)) {
        rows.forEachIndexed { i, (name, value) ->
            if (i > 0) Box(Modifier.fillMaxWidth().height(1.dp).background(LookLine))
            Row(Modifier.fillMaxWidth().heightIn(min = 44.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(name, Modifier.weight(1f), style = MaterialTheme.typography.bodyLarge, color = LookInk)
                Figures(value)
            }
        }
    }
}

/**
 * `ids` with `id` put in `place`: one already elsewhere swaps with what was there; an empty place
 * (past the end) takes it at the end; null clears the place.
 */
internal fun stripPut(ids: List<String>, place: Int, id: String?): List<String> {
    val out = ids.toMutableList()
    if (id == null) { if (place < out.size) out.removeAt(place); return out }
    val was = out.indexOf(id)
    if (place < out.size) {
        if (was >= 0) out[was] = out[place]
        out[place] = id
    } else {
        if (was >= 0) out.removeAt(was)
        out.add(id)
    }
    return out
}

private val Places = listOf("first", "second", "third", "fourth", "fifth")

/**
 * Choosing what the strip shows (mock-up B on the canvas "Strip chooser
 * mockups"): the strip itself, drawn as it is (a figure with no value yet "—"), with `most`
 * places; tap one (orange ring), then pick its figure from the list under it (check), each with
 * its value now. No words needed. A pick is kept at once (a choice, not typed: no Save);
 * Done or Back ends it.
 */
@Composable
internal fun StripEditor(
    ids: List<String>, most: Int, route: RouteInfo?, units: Units, f: StripFigures,
    modifier: Modifier, onChange: (List<String>) -> Unit, onDone: () -> Unit,
) {
    var place by remember { mutableIntStateOf(0) }
    val shown = ids.take(most)
    val chosen = shown.getOrNull(place)
    // (The pill as HelmStrip draws it: same shape, padding, cells and lines between them.)
    val shape = RoundedCornerShape(28.dp)
    var stripH by remember { mutableIntStateOf(0) }
    Box(
        modifier.onSizeChanged { stripH = it.height }.shadow(4.dp, shape).clip(shape).background(LookCard)
            .heightIn(min = 56.dp).padding(4.dp),
        contentAlignment = Alignment.Center,
    ) {
        FitWidth { Row(verticalAlignment = Alignment.CenterVertically) {
            for (i in 0 until most) {
                val id = shown.getOrNull(i)
                val slot = RoundedCornerShape(24.dp)
                if (i > 0) Box(Modifier.width(1.dp).height(28.dp).background(LookLine))
                Row(
                    Modifier.heightIn(min = 48.dp).clip(slot)
                        .then(if (i == place) Modifier.border(3.dp, tc(0xFFEA580C), slot) else Modifier)
                        .clickable(onClickLabel = "Change the ${Places[i]} place") { place = i }
                        .padding(horizontal = 12.dp),
                    verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    if (id == null) RowIcon(AppIcons.ZoomIn, Soft)
                    else stripCell(id, stripText(id, route, units, f) ?: "—", route)()
                }
            }
        } }
        androidx.compose.ui.window.Popup(
            alignment = Alignment.TopCenter,
            offset = androidx.compose.ui.unit.IntOffset(0, stripH + with(LocalDensity.current) { 6.dp.roundToPx() }),
            // (Not focusable: the places above stay tappable. Back is the chart page's.)
            properties = androidx.compose.ui.window.PopupProperties(focusable = false, dismissOnClickOutside = false),
        ) {
            val tall = LocalConfiguration.current.screenHeightDp.dp * 0.62f
            Surface(
                shape = RoundedCornerShape(20.dp), color = LookCard, shadowElevation = 6.dp,
                modifier = Modifier.padding(horizontal = 16.dp).widthIn(max = 420.dp).fillMaxWidth(),
            ) {
                Column(Modifier.heightIn(max = tall).padding(horizontal = 16.dp, vertical = 12.dp)) {
                    Column(Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState())) {
                        for ((id, name) in StripChoices) {
                            val at = shown.indexOf(id)
                            // (The route's, not following: say when they apply, so "—" isn't
                            // taken for missing data.)
                            ChoiceRow(name, stripText(id, route, units, f) ?: "When following", here = id == chosen, elsewhere = at.takeIf { it >= 0 && it != place }) {
                                onChange(stripPut(shown, place, id))
                            }
                        }
                        // Fewer places: only one that holds something, and never the last one left.
                        if (chosen != null && shown.size > 1) {
                            ChoiceRow("Nothing", "", here = false, elsewhere = null) { onChange(stripPut(shown, place, null)) }
                        }
                    }
                    Row(Modifier.fillMaxWidth().padding(top = 8.dp), horizontalArrangement = Arrangement.End) {
                        BarButton("Done", Dark, tc(0xFFFFFFFF), onDone)
                    }
                }
            }
        }
    }
}

@Composable
private fun ChoiceRow(name: String, value: String, here: Boolean, elsewhere: Int?, onPick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().heightIn(min = 48.dp).clip(RoundedCornerShape(10.dp))
            .background(if (here) tc(0xFFFDF0E8) else Color.Transparent)
            .selectable(here, role = Role.RadioButton, onClick = onPick)
            .padding(horizontal = 6.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        // A check here; elsewhere on the strip, that place's number (a pick swaps them).
        Box(Modifier.width(24.dp), contentAlignment = Alignment.Center) {
            if (here) RowIcon(AppIcons.Check, tc(0xFFEA580C))
            else if (elsewhere != null) NumberDisc("${elsewhere + 1}", Dark, 12.sp, tc(0xFFFFFFFF))
        }
        Text(name, Modifier.weight(1f), fontSize = 16.sp, color = Ink, fontWeight = if (here) FontWeight.Medium else FontWeight.Normal)
        Text(value, fontSize = 15.sp, color = Soft, fontWeight = FontWeight.Medium)
    }
}
