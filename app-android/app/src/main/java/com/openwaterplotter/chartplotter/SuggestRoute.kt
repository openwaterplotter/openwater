package com.openwaterplotter.chartplotter

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableDoubleStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import org.json.JSONObject
import kotlin.math.max
import kotlin.math.min

// A suggested route (FR-NAV-015, as the desktop's):
// worked out in the core (suggest.rs) around shallow water, dangers, low bridges and traffic lanes,
// from the boat or from the route's last route point to a tapped place. The tap card offers it; a
// dialog shows the values it will use, each changeable for this route; then a card in the drawer:
// check it against the chart, its hazards (Review), Change limits, and Accept.

private val Ink get() = tc(0xFF1B1F24)
private val Soft get() = tc(0xFF5B6670)
private val Rule get() = tc(0xFFE1E6EB)
private val Orange get() = tk(0xFFEA580C)

/** The core's suggestion (state "suggested_route"): its stage, or "" when there's none. */
internal fun suggestStage(s: JSONObject?): String = s?.optString("stage").orEmpty()

/**
 * Lengths for the suggestion: the boat's own (depth, mast) in metres to a tenth, or whole feet;
 * the margin whole, stepping by 5 m or 10 ft (the desktop's boatU and marginStep).
 */
private class SuggestUnits(units: Units) {
    val metres = units.depthMetres
    val factor = units.heightFactor
    val boat = units::boat
    val whole = units::wholeHeight
    val boatStep = if (metres) 0.5 else 1.0
    val marginStep = if (metres) 5.0 else 10.0
    /** One −/+ step in the unit shown, landing on a round value there. */
    fun step(value: Double, direction: Int, step: Double): Double =
        max(0.0, Math.round((value * factor + direction * step) / step) * step / factor)
}

private fun datums(s: JSONObject, key: String): String {
    val a = s.optJSONArray(key) ?: return ""
    return (0 until a.length()).map { a.optString(it) }.filter { it.isNotEmpty() }.joinToString(" or ")
}

private fun problemText(p: String): String = when (p) {
    "no_way" -> "There's no way through with these values. Try a smaller depth or distance from dangers, or check the mast height."
    "too_far" -> "That's too far for one route (over 100 nm). Add a route point partway, then route from it."
    "no_chart_at_start" -> "There's no chart where the route starts. Install charts for that area first."
    "no_chart_at_end" -> "There's no chart at the place you tapped. Install charts for that area first."
    "no_charts" -> "There are no charts on this device yet."
    "no_position" -> "The boat's position isn't known yet."
    "no_route" -> "There's no route point to start from."
    "following" -> "Stop following the route first."
    else -> "No route could be calculated."
}

/**
 * The tap card's way in: "Route from boat" and "Continue route" (from the last route point), each
 * a picture and a short label, no long wording, at the end of the card.
 */
@Composable
internal fun RouteFromButtons(fromBoat: Boolean, fromRoute: Int, onPick: (Boolean) -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        HorizontalDivider(color = Rule)
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            if (fromBoat) RouteFromButton(true, 0, "Route from boat", Modifier.weight(1f)) { onPick(true) }
            if (fromRoute > 0) RouteFromButton(false, fromRoute, "Continue route", Modifier.weight(1f)) { onPick(false) }
            // One alone keeps half the width, as the desktop's.
            if (!fromBoat || fromRoute == 0) Spacer(Modifier.weight(1f))
        }
    }
}

@Composable
private fun RouteFromButton(boat: Boolean, number: Int, label: String, modifier: Modifier, onClick: () -> Unit) {
    val ground = if (boat) tc(0xFFFFF1E8) else tc(0xFFE9EFFC)
    TouchArea(onClick, modifier, label = label) { press ->
        Column(
            Modifier.fillMaxWidth().heightIn(min = 80.dp).background(ground, RoundedCornerShape(12.dp)).then(press)
                .padding(top = 6.dp, bottom = 10.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            Box(Modifier.size(90.dp, 33.dp)) {
                val ink = if (boat) Orange else tk(RouteBlue)
                val ring = Ink
                val boatFill = tk(0xFFD93A26)
                val boatLine = tk(0xFF7A1D12)
                Canvas(Modifier.matchParentSize()) {
                    val k = size.width / 120f
                    fun o(x: Float, y: Float) = Offset(x * k, y * k)
                    // From here to the tapped place: a dashed way.
                    val way = Path().apply { moveTo(30 * k, 24 * k); cubicTo(55 * k, 6 * k, 70 * k, 40 * k, 94 * k, 22 * k) }
                    drawPath(way, ink, style = Stroke(3 * k, cap = StrokeCap.Round, pathEffect = PathEffect.dashPathEffect(floatArrayOf(6 * k, 4.8f * k))))
                    if (boat) {
                        val arrow = Path().apply { moveTo(14 * k, 8 * k); lineTo(5 * k, 34 * k); lineTo(14 * k, 28 * k); lineTo(23 * k, 34 * k); close() }
                        drawPath(arrow, boatFill)
                        drawPath(arrow, boatLine, style = Stroke(1.2f * k))
                    }
                    // The place: a ring with ticks, as the tap's ring.
                    drawCircle(ring, 10 * k, o(106f, 22f), style = Stroke(2 * k))
                    for ((a, b) in listOf(o(106f, 7f) to o(106f, 13f), o(106f, 31f) to o(106f, 37f), o(91f, 22f) to o(97f, 22f), o(115f, 22f) to o(121f, 22f)))
                        drawLine(ring, a, b, 2 * k)
                }
                if (!boat) Box(Modifier.padding(start = 13.dp, top = 8.dp)) { NumberDisc("$number", tk(RouteBlue), 11.sp, tk(0xFFFFFFFF)) }
            }
            Text(label, fontSize = 15.sp, fontWeight = FontWeight.Bold, color = Ink, textAlign = TextAlign.Center)
        }
    }
}

/**
 * The values it will plan with (stage "ask"), while it works ("working"), or why it couldn't
 * ("failed"). Changes to the numbers are for this route only; the core remembers the shipping lanes choice.
 */
@Composable
internal fun SuggestDialog(s: JSONObject, units: Units, settings: JSONObject, routePoints: Int, send: (JSONObject) -> Unit) {
    val u = remember(units.depthMetres) { SuggestUnits(units) }
    val stage = suggestStage(s)
    var depth by remember { mutableDoubleStateOf(s.optDouble("safety_depth", 0.0)) }
    var mast by remember { mutableDoubleStateOf(s.optDouble("mast_height", 0.0)) }
    var margin by remember { mutableDoubleStateOf(30.0) }
    var lanes by remember { mutableStateOf(true) }
    LaunchedEffect(stage) {
        if (stage == "ask") {
            depth = s.optDouble("safety_depth", 0.0)
            mast = s.optDouble("mast_height", 0.0)
            margin = u.step(s.optDouble("margin_m", 30.0), 0, u.marginStep)
            lanes = s.optBoolean("avoid_lanes", true)
        }
    }
    val working = stage == "working"
    // Failed for a reason other values can't fix: only Close.
    val stuck = stage == "failed" && s.optString("problem") != "no_way"
    fun close() = send(JSONObject().put("cmd", "suggest_route_close"))
    val settingDepth = settings.settingNumber("boat.safety_depth")
    val settingMast = settings.settingNumber("boat.mast_height")
    // The phone's full width less a margin: Android's narrower default left the words a word a line.
    Dialog(onDismissRequest = { if (!working) close() }, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Surface(shape = RoundedCornerShape(16.dp), color = tc(0xFFFFFFFF), modifier = Modifier.padding(16.dp).widthIn(max = 560.dp)) {
            Column(Modifier.verticalScroll(rememberScrollState()).padding(20.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text("Suggested route", Modifier.weight(1f), fontSize = 22.sp, fontWeight = FontWeight.Bold, color = Ink)
                    IconButton(onClick = ::close) { Icon(AppIcons.Close, contentDescription = "Close", tint = Ink) }
                }
                if (!stuck) {
                    Text(
                        (if (s.optBoolean("from_boat")) "From the boat" else "From route point $routePoints") +
                            " to the place you tapped, " + units.distance(s.optDouble("distance_m", 0.0)) +
                            " away. OpenWater will plan around these:",
                        fontSize = 15.sp, color = Soft,
                    )
                    SuggestRow(
                        "depth", "Water at least ${u.boat(depth)} deep",
                        if (kotlin.math.abs(depth - settingDepth) < 0.005) "Safety depth, from Settings, Boat"
                        else "Changed for this route (Settings, Boat: ${u.boat(settingDepth)})",
                        u.boat(depth), working,
                    ) { d -> depth = u.step(depth, d, u.boatStep) }
                    SuggestRow(
                        "mast", if (mast > 0) "Under bridges and lines, mast ${u.boat(mast)}" else "Bridges and lines not checked",
                        when {
                            kotlin.math.abs(mast - settingMast) >= 0.005 ->
                                "Changed for this route (Settings, Boat: " + (if (settingMast > 0) u.boat(settingMast) else "not set") + ")"
                            mast > 0 -> "Mast height, from Settings, Boat"
                            else -> "No mast height in Settings, Boat"
                        },
                        if (mast > 0) u.boat(mast) else "—", working,
                    ) { d -> mast = u.step(mast, d, u.boatStep) }
                    SuggestRow(
                        "margin", "Keep ${u.whole(margin)} from dangers and shore",
                        if (kotlin.math.abs(margin - u.step(30.0, 0, u.marginStep)) < 0.5)
                            "OpenWater's choice; less in a narrow passage" else "Changed for this route; less in a narrow passage",
                        u.whole(margin), working,
                    ) { d -> margin = min(500.0, u.step(margin, d, u.marginStep)) }
                    SuggestRow(
                        "lanes", if (lanes) "Stay out of shipping lanes" else "Shipping lanes allowed",
                        if (lanes) "Crosses them straight across where it must" else "The route may run along them",
                        null, working, switchOn = lanes,
                    ) { lanes = !lanes }
                    HorizontalDivider(color = Rule)
                    val depthDatum = datums(s, "depth_datum")
                    val heightDatum = datums(s, "height_datum")
                    Text(
                        "Depths are as charted" + (if (depthDatum.isNotEmpty()) ", at $depthDatum" else "") +
                            (if (heightDatum.isNotEmpty() && mast > 0) ". Bridge and cable clearances are at $heightDatum" else "") +
                            ". The tide isn't added. Changes to the numbers are for this route only; the shipping lanes choice is remembered.",
                        fontSize = 14.sp, color = Soft,
                    )
                }
                if (stage == "failed") {
                    Text(problemText(s.optString("problem")), fontSize = 15.sp, fontWeight = FontWeight.Bold, color = tc(0xFFB42318))
                }
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp, Alignment.End)) {
                    DrawerButton(if (stuck) "Close" else "Cancel", ButtonLook.Plain, ::close)
                    if (!stuck) {
                        if (working) DrawerButton("Calculating…", ButtonLook.Tonal, {}, enabled = false)
                        else DrawerButton("Plan route", ButtonLook.Main, {
                            send(
                                JSONObject().put("cmd", "suggest_route_plan").put("safety_depth", depth).put("mast_height", mast)
                                    .put("margin_m", margin).put("avoid_lanes", lanes)
                            )
                        })
                    }
                }
            }
        }
    }
}

/**
 * One value: a picture, what it means for the route and where it comes from, and −/+ (or a
 * switch, `switchOn`).
 */
@Composable
private fun SuggestRow(
    art: String, title: String, source: String, value: String?, working: Boolean,
    switchOn: Boolean? = null, onStep: (Int) -> Unit,
) {
    val control: @Composable () -> Unit = {
        if (switchOn != null) {
            Switch(checked = switchOn, onCheckedChange = { if (!working) onStep(0) }, enabled = !working, colors = switchColors())
        } else Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            StepButton("−", "Less", !working) { onStep(-1) }
            Text(value.orEmpty(), Modifier.widthIn(min = 56.dp), fontSize = 17.sp, fontWeight = FontWeight.Bold, color = Ink, textAlign = TextAlign.Center)
            StepButton("+", "More", !working) { onStep(1) }
        }
    }
    Column {
        HorizontalDivider(color = Rule)
        // On a phone the −/+ go under the words, at the right, else the words had a word a line.
        BoxWithConstraints(Modifier.fillMaxWidth()) {
            val beside = maxWidth >= 440.dp || (switchOn != null && maxWidth >= 300.dp)
            Column(Modifier.fillMaxWidth().padding(vertical = 8.dp), horizontalAlignment = Alignment.End) {
                Row(Modifier.fillMaxWidth().heightIn(min = 48.dp), verticalAlignment = Alignment.CenterVertically) {
                    SuggestArt(art, Modifier.size(36.dp))
                    Spacer(Modifier.width(14.dp))
                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        Text(title, fontSize = 16.sp, fontWeight = FontWeight.Bold, color = Ink)
                        Text(source, fontSize = 13.sp, color = Soft)
                    }
                    if (beside) { Spacer(Modifier.width(10.dp)); control() }
                }
                if (!beside) control()
            }
        }
    }
}

@Composable
private fun StepButton(text: String, label: String, enabled: Boolean, onClick: () -> Unit) {
    TouchArea(onClick, Modifier.size(48.dp), label = label, enabled = enabled) { press ->
        Box(Modifier.size(44.dp).background(tc(0xFFEEF1F3), CircleShape).then(press), contentAlignment = Alignment.Center) {
            Text(text, fontSize = 24.sp, color = if (enabled) Ink else Soft)
        }
    }
}

/**
 * The rows' pictures (the desktop's): water at a depth, a mast under a bridge, a danger in a
 * dashed ring, a route across a lane.
 */
@Composable
private fun SuggestArt(art: String, modifier: Modifier) {
    val ink = Ink
    val water = tk(0xFF5B8FC9)
    val danger = Orange
    val lane = tk(0xFFC0479B)
    val route = tk(RouteBlue)
    Canvas(modifier) {
        val k = size.width / 36f
        fun o(x: Float, y: Float) = Offset(x * k, y * k)
        fun line(c: Color, w: Float, p: List<Offset>, dash: FloatArray? = null) {
            val path = Path().apply { moveTo(p[0].x, p[0].y); for (q in p.drop(1)) lineTo(q.x, q.y) }
            drawPath(path, c, style = Stroke(w * k, cap = StrokeCap.Round, pathEffect = dash?.let { d -> PathEffect.dashPathEffect(d.map { it * k }.toFloatArray()) }))
        }
        when (art) {
            "depth" -> {
                line(water, 2f, listOf(o(4f, 10f), o(32f, 10f)))
                line(ink, 2f, listOf(o(18f, 10f), o(18f, 30f)))
                line(ink, 2f, listOf(o(13f, 25f), o(18f, 30f), o(23f, 25f)))
            }
            "mast" -> {
                line(ink, 3f, listOf(o(2f, 6f), o(34f, 6f)))
                line(ink, 2f, listOf(o(18f, 31f), o(18f, 12f), o(27f, 26f), o(18f, 26f)))
                line(ink, 2f, listOf(o(9f, 31f), o(27f, 31f)))
            }
            "margin" -> {
                drawCircle(danger, 15 * k, o(18f, 18f), style = Stroke(2 * k, pathEffect = PathEffect.dashPathEffect(floatArrayOf(4 * k, 3 * k))))
                line(ink, 2f, listOf(o(13f, 13f), o(23f, 23f)))
                line(ink, 2f, listOf(o(23f, 13f), o(13f, 23f)))
            }
            "lanes" -> {
                line(lane, 2f, listOf(o(9f, 2f), o(17f, 34f)), dash = floatArrayOf(5f, 4f))
                line(lane, 2f, listOf(o(21f, 2f), o(29f, 34f)), dash = floatArrayOf(5f, 4f))
                line(route, 2.5f, listOf(o(2f, 22f), o(34f, 14f)))
            }
        }
    }
}

/**
 * The suggested route on the chart (stage "done"), in the drawer: check it, what it kept to, how
 * many hazards (Review lists them; a tap shows one), Change limits, and Accept.
 */
@Composable
internal fun SuggestCard(
    s: JSONObject, route: RouteInfo, units: Units, selectedHazard: Int,
    review: Boolean, onReview: (Boolean) -> Unit, onHazard: (JSONObject) -> Unit, send: (JSONObject) -> Unit,
) {
    val u = remember(units.depthMetres) { SuggestUnits(units) }
    Column(
        // (The drawer is its card: no border of its own, as the desktop's floating one has.)
        Modifier.fillMaxWidth().padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Row(Modifier.fillMaxWidth().background(tc(0xFFFFF4E5), RoundedCornerShape(8.dp)).padding(10.dp)) {
            HazardIcon(Modifier.size(22.dp))
            Spacer(Modifier.width(10.dp))
            val mast = s.optDouble("mast_height", 0.0)
            val depthDatum = datums(s, "depth_datum")
            val heightDatum = datums(s, "height_datum")
            Text(
                buildAnnotatedString {
                    withStyle(SpanStyle(fontWeight = FontWeight.Bold)) { append("Suggested route.") }
                    append(
                        " Check it against the chart before you follow it. Water ${u.boat(s.optDouble("safety_depth", 0.0))} or deeper" +
                            (if (mast > 0) ", under ${u.boat(mast)}" else "") +
                            ", ${u.whole(s.optDouble("margin_m", 0.0))} from dangers" +
                            (if (s.optBoolean("avoid_lanes")) ", out of shipping lanes" else "") + ". Depths are as charted" +
                            (if (depthDatum.isNotEmpty()) " at $depthDatum" else "") +
                            (if (heightDatum.isNotEmpty() && mast > 0) " and clearances at $heightDatum" else "") +
                            "; the tide wasn't added."
                    )
                },
                fontSize = 14.sp, color = Ink,
            )
        }
        val count = route.hazards.size
        Text(
            when (count) {
                0 -> "No hazards found along the route."
                1 -> "There is 1 hazard for you to verify along the route."
                else -> "There are $count hazards for you to verify along the route."
            },
            fontSize = 15.sp, fontWeight = FontWeight.Bold, color = Ink,
        )
        if (review) for (h in route.hazards) {
            val picked = h.optInt("id") == selectedHazard
            Row(
                Modifier.fillMaxWidth().heightIn(min = 48.dp)
                    .background(if (picked) tc(0xFFFDF1C4) else tc(0xFFF6F7F9), RoundedCornerShape(8.dp))
                    .then(if (picked) Modifier.border(1.5.dp, tk(0xFF7A4A00), RoundedCornerShape(8.dp)) else Modifier)
                    .clickable { onHazard(h) }.padding(horizontal = 10.dp, vertical = 7.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                HazardIcon(Modifier.size(26.dp))
                Spacer(Modifier.width(10.dp))
                Text(
                    buildAnnotatedString {
                        withStyle(SpanStyle(fontWeight = FontWeight.Bold)) { append(h.optString("title") + ".") }
                        append(" " + h.optString("reason"))
                    },
                    fontSize = 14.sp, color = Ink,
                )
            }
        }
        @OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class)
        androidx.compose.foundation.layout.FlowRow(
            Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(10.dp, Alignment.End),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            if (count > 0) DrawerButton(if (review) "Hide" else "Review", ButtonLook.Plain, { onReview(!review) })
            DrawerButton("Change limits", ButtonLook.Plain, { send(JSONObject().put("cmd", "suggest_route_change")) })
            DrawerButton("Accept", ButtonLook.Main, { send(JSONObject().put("cmd", "suggest_route_close")) })
        }
    }
}
