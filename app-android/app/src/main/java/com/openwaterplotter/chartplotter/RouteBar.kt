package com.openwaterplotter.chartplotter

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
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
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.foundation.clickable
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInWindow
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.SubcomposeLayout
import androidx.compose.ui.unit.Density
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.PlatformTextStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.LineHeightStyle
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import org.json.JSONObject
import java.util.TimeZone

// The route: on the Chart page, the helm strip and the drawer's rows; on a
// dashboard's chart tile, the route bar (as the desktop's). Before following: its size and, at the boat's planning speed and fuel burn, how long it
// takes and when you'd arrive leaving now, with Settings and Follow. Following: the next route
// point and the end, each with the time to go big, and Stop.

private val Dark get() = tc(0xFF1B1F24)
private val Gray get() = tc(0xFF5B6670)
private val Blue get() = tc(RouteBlue)
private val Red get() = tc(0xFFB42318)

/** The device's offset from UTC in minutes, for the dates the core writes in route names. */
internal fun utcOffsetMin(): Int = TimeZone.getDefault().getOffset(System.currentTimeMillis()) / 60_000

@Composable
internal fun BarButton(text: String, fill: Color?, ink: Color, onClick: () -> Unit, bold: Boolean = true) {
    Surface(
        onClick = onClick,
        shape = RoundedCornerShape(8.dp),
        color = fill ?: Color.Transparent,
        border = if (fill == null) BorderStroke(1.5.dp, ink) else null,
        modifier = Modifier.heightIn(min = 48.dp),
    ) {
        Box(Modifier.padding(horizontal = 18.dp, vertical = 12.dp), contentAlignment = Alignment.Center) {
            Text(text, fontSize = 16.sp, fontWeight = if (bold) FontWeight.Bold else null, color = ink)
        }
    }
}

/**
 * "1 h 19 min" or "6.2 kn" as figures: the numbers big, what's between them small (a clock
 * time's AM or PM too).
 */
@Composable
internal fun Figures(text: String) {
    Row {
        text.split(" ").forEachIndexed { i, part ->
            val number = part.firstOrNull()?.let { it.isDigit() || it == '-' || it == '—' } == true
            Text(
                part, Modifier.alignByBaseline().padding(start = if (i == 0) 0.dp else 3.dp),
                style = if (number) MaterialTheme.typography.headlineMedium else MaterialTheme.typography.bodyMedium,
                fontWeight = if (number) FontWeight.Bold else FontWeight.Medium,
                color = if (number) LookInk else LookSoft, maxLines = 1, softWrap = false,
            )
        }
    }
}

/** A route point's number as on the chart; the circle grows with its text. */
@Composable
internal fun PointNumber(n: Int) = NumberDisc("$n", tm(RouteBlue), 14.sp)

/**
 * The same on a card or the strip: the route's blue turned, not kept, so it stays clear at dusk
 * and night, where it goes light and the number dark.
 */
@Composable
internal fun CardPointNumber(n: Int) = NumberDisc("$n", tt(RouteBlue), 14.sp, tc(0xFFFFFFFF))

/**
 * A number in a disc (a route point's, a place in an order): as big as its text needs at any
 * text size, a circle for one digit and longer for more, the digits in its exact middle, at
 * large text sizes too. Android
 * fonts carry space above and below the letters; trimming it to the line centers them.
 */
@Composable
internal fun NumberDisc(text: String, fill: Color, fontSize: TextUnit, ink: Color = LookWhite) {
    val side = with(LocalDensity.current) { (fontSize * 1.7f).toDp() }
    Box(
        Modifier.heightIn(min = side).widthIn(min = side).background(fill, RoundedCornerShape(50)).padding(horizontal = side * 0.22f),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text, maxLines = 1, softWrap = false, color = ink,
            style = TextStyle(
                fontSize = fontSize, fontWeight = FontWeight.Bold, lineHeight = fontSize,
                platformStyle = PlatformTextStyle(includeFontPadding = false),
                lineHeightStyle = LineHeightStyle(LineHeightStyle.Alignment.Center, LineHeightStyle.Trim.Both),
            ),
        )
    }
}

/**
 * The helm strip: a small pill at the top of the chart, only as wide as its
 * figures (`cells`, chosen: StripCard.kt). When they don't fit (a narrow phone, large text),
 * all of them are drawn smaller. With no position, why (`calm`: it's not a warning). A tap (`onTap`) opens
 * `card` under it, every figure, until tapped again or anywhere else.
 */
@Composable
internal fun HelmStrip(
    cells: List<@Composable () -> Unit>, status: String?, modifier: Modifier = Modifier, calm: Boolean = false,
    onTap: (() -> Unit)? = null, card: (@Composable () -> Unit)? = null, onCardClose: () -> Unit = {},
    onChoose: (() -> Unit)? = null,
) {
    val shape = RoundedCornerShape(28.dp)
    var stripH by remember { mutableIntStateOf(0) }
    var stripW by remember { mutableIntStateOf(0) }
    var stripAt by remember { mutableStateOf(androidx.compose.ui.geometry.Offset.Zero) }
    val choosing = card != null && onChoose != null
    Box(
        modifier.onSizeChanged { stripH = it.height; stripW = it.width }
            .onGloballyPositioned { stripAt = it.positionInWindow() }.shadow(4.dp, shape).clip(shape).background(LookCard)
            .then(if (onTap != null) Modifier.clickable(onClickLabel = "Show every figure", onClick = onTap) else Modifier)
            .heightIn(min = 56.dp).padding(4.dp),
        contentAlignment = Alignment.Center,
    ) {
        if (card != null) androidx.compose.ui.window.Popup(
            // Its top on the strip's top, centered on it (window positions, so the strip's own
            // padding can't shift it).
            popupPositionProvider = object : androidx.compose.ui.window.PopupPositionProvider {
                override fun calculatePosition(
                    anchorBounds: androidx.compose.ui.unit.IntRect, windowSize: androidx.compose.ui.unit.IntSize,
                    layoutDirection: androidx.compose.ui.unit.LayoutDirection, popupContentSize: androidx.compose.ui.unit.IntSize,
                ) = androidx.compose.ui.unit.IntOffset(
                    (stripAt.x + stripW / 2f - popupContentSize.width / 2f).toInt().coerceIn(0, (windowSize.width - popupContentSize.width).coerceAtLeast(0)),
                    stripAt.y.toInt(),
                )
            },
            onDismissRequest = onCardClose,
            properties = androidx.compose.ui.window.PopupProperties(focusable = true),
        ) {
            // The popup starts over the strip, so the choose button, drawn
            // here, sits in the room the strip keeps for it: the open card takes every touch, so
            // a button in the strip itself couldn't be tapped. The rest of the strip closes it.
            val d = LocalDensity.current
            Column(horizontalAlignment = Alignment.CenterHorizontally) {
                Box(
                    Modifier.size(with(d) { stripW.toDp() }, with(d) { stripH.toDp() })
                        .clickable(interactionSource = null, indication = null, onClickLabel = "Close", onClick = onCardClose),
                    contentAlignment = Alignment.CenterEnd,
                ) {
                    if (choosing) Box(
                        Modifier.padding(end = 6.dp).size(40.dp).clip(CircleShape).background(tc(0xFFE6EDFD))
                            .clickable(onClickLabel = "Choose what the strip shows", onClick = onChoose),
                        contentAlignment = Alignment.Center,
                    ) { RowIcon(AppIcons.Edit, tc(0xFF1A43B8), 20.dp) }
                }
                Spacer(Modifier.height(4.dp))
                card()
            }
        }
        if (status != null) {
            Row(
                Modifier.padding(horizontal = 16.dp, vertical = 4.dp),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                if (!calm) RowIcon(AppIcons.Warn, LookRed)
                Text(status, Modifier.weight(1f, fill = false), style = MaterialTheme.typography.titleMedium, color = if (calm) LookInk else LookRed)
            }
            return@Box
        }
        // Every one chosen, made smaller when they don't fit, so none is dropped on a phone with
        // large text.
        FitWidth {
            Row(verticalAlignment = Alignment.CenterVertically) {
                cells.forEachIndexed { i, cell ->
                    if (i > 0) Box(Modifier.width(1.dp).height(28.dp).background(LookLine))
                    Row(
                        Modifier.padding(horizontal = 12.dp), verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                    ) { cell() }
                }
                // While the card is open: choose what the strip shows (in place
                // of a long button at the card's foot).
                // (Room only: the button is drawn by the card's popup, above.)
                if (choosing) {
                    Box(Modifier.width(1.dp).height(28.dp).background(LookLine))
                    Spacer(Modifier.width(48.dp).height(40.dp))
                }
            }
        }
    }
}

/**
 * `content` at its own size, or, when wider than there's room for, all of it smaller to fit: text,
 * spacing and icons alike. (SubcomposeLayout composes content while measuring, so it
 * can measure once, then compose again with a smaller density, which scales every dp and sp.)
 */
@Composable
internal fun FitWidth(content: @Composable () -> Unit) {
    val density = LocalDensity.current
    SubcomposeLayout { limits ->
        val full = subcompose("full", content).map { it.measure(Constraints()) }
        val wide = full.maxOfOrNull { it.width } ?: 0
        val shown = if (wide <= limits.maxWidth) full else {
            val small = Density(density.density * limits.maxWidth / wide * 0.98f, density.fontScale)
            subcompose("small") { CompositionLocalProvider(LocalDensity provides small, content = content) }
                .map { it.measure(Constraints(maxWidth = limits.maxWidth)) }
        }
        val width = (shown.maxOfOrNull { it.width } ?: 0).coerceIn(limits.minWidth, limits.maxWidth)
        val height = (shown.maxOfOrNull { it.height } ?: 0).coerceIn(limits.minHeight, limits.maxHeight)
        layout(width, height) {
            for (c in shown) c.placeRelative((width - c.width) / 2, (height - c.height) / 2)
        }
    }
}

/**
 * The route's own row in the drawer: how far and how long it is, and when you'd arrive (following:
 * what's left of it), with Follow or Stop, and the bell when there are messages.
 */
@Composable
internal fun RouteRow(
    route: RouteInfo,
    units: Units,
    plan: JSONObject?,
    timelineOpen: Boolean,
    planShift: Double,
    messages: Int,
    onMessages: () -> Unit,
    onFollow: (Boolean) -> Unit,
) {
    val title: String
    val sub: String
    if (route.following) {
        title = listOfNotNull(route.num("remaining_m")?.let(units::distance), units.duration(route.num("final_eta_s"))).joinToString(" · ")
        sub = listOfNotNull(route.num("final_eta_s")?.let { "ETA " + units.clockIn(it) }, route.num("final_fuel_l")?.let(units::fuel)).joinToString(" · ")
    } else {
        val n = route.points.size
        title = if (n == 1) "1 route point" else "$n route points · " + units.distance(route.legsMetres)
        // With the timeline open or a leave time ahead: when it leaves and arrives, following the
        // grip as it moves.
        val leave = plan?.optDouble("leave_unix")?.takeIf { it.isFinite() }
        val arrive = (plan?.opt("arrive_unix") as? Number)?.toDouble()
        val ahead = timelineOpen || (leave ?: 0.0) > System.currentTimeMillis() / 1000.0 + 60
        sub = route.num("plan_s")?.let { s ->
            (if (leave != null && arrive != null && ahead) "Leave " + units.dayAndTime(leave + planShift) + " · Arrive " + units.dayAndTime(arrive + planShift)
            else units.duration(s) + " · ETA " + units.clockIn(s)) + (route.num("plan_fuel_l")?.let { " · " + units.fuel(it) } ?: "")
        } ?: ""
    }
    DrawerRow(title, sub = sub, line = false, icon = { RowIcon(AppIcons.Flag, tt(RouteBlue)) }) {
        if (messages > 0) DrawerIcon(AppIcons.Bell, if (messages == 1) "1 message" else "$messages messages", onMessages, count = messages)
        if (route.following) DrawerButton("Stop", ButtonLook.Stop, { onFollow(false) })
        else DrawerButton("Follow", ButtonLook.Main, { onFollow(true) })
    }
}

/** More of the route, with the drawer open: following, the next route point; else its settings. */
@Composable
internal fun RouteMore(route: RouteInfo, units: Units, onSettings: () -> Unit) {
    if (!route.following) {
        DrawerRow("Route settings", onClick = onSettings, icon = { RowIcon(AppIcons.Settings, LookSoft) })
        return
    }
    val next = route.next ?: return
    val to = route.json.optJSONObject("to_next")
    DrawerRow(
        listOfNotNull(to?.optDouble("distance_m")?.takeIf { it.isFinite() }?.let(units::distance), units.duration(route.num("next_eta_s"))).joinToString(" · "),
        sub = listOfNotNull(
            route.num("next_eta_s")?.let { "ETA " + units.clockIn(it) },
            to?.optDouble("bearing_deg")?.takeIf { it.isFinite() }?.let(units::bearing),
            route.num("vmg_knots")?.let { "VMG " + units.speed(it) },
            route.num("next_fuel_l")?.let(units::fuel),
        ).joinToString(" · "),
        icon = { PointNumber(next + 1) },
    )
}

/**
 * What a route point's card shows (a point tapped): its number, and from the boat how far,
 * which way and how long at the boat's speed.
 */
@Composable
internal fun RoutePointFigures(index: Int, count: Int, fromBoat: JSONObject?, sogKnots: Double?, units: Units) {
    Text("Route point ${index + 1} of $count", fontSize = 18.sp, fontWeight = FontWeight.Bold, color = Dark)
    val d = fromBoat?.optDouble("distance_m")?.takeIf { it.isFinite() }
    val speed = (sogKnots ?: 0.0) * 1852 / 3600
    val moving = d != null && speed > 0.15
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        for ((big, small) in listOf(
            (d?.let(units::distance) ?: "—") to "distance",
            (fromBoat?.optDouble("bearing_deg")?.takeIf { it.isFinite() }?.let(units::bearing) ?: "—") to "bearing",
            (if (moving) units.duration(d!! / speed) else "—") to (if (moving) "ETA " + units.clockIn(d!! / speed) else "time"),
        )) {
            Column(
                Modifier.weight(1f).background(tc(0xFFEEF1F3), RoundedCornerShape(8.dp)).padding(vertical = 8.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                Text(big, fontSize = 18.sp, fontWeight = FontWeight.Bold, color = Dark)
                Text(small, fontSize = 12.sp, color = Gray)
            }
        }
    }
}

/**
 * A hazard on the route (FR-NAV-015): what it is and why to check it, in a box of its own, with
 * Ack on the right: checked, its mark goes.
 */
@Composable
internal fun HazardBox(hazard: JSONObject, onAck: () -> Unit) {
    Column(
        Modifier.fillMaxWidth().background(tc(0xFFEEF3F8), RoundedCornerShape(8.dp)).padding(10.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            HazardIcon(Modifier.size(28.dp))
            Spacer(Modifier.width(10.dp))
            Text(hazard.optString("title"), Modifier.weight(1f), fontSize = 17.sp, fontWeight = FontWeight.Bold, color = Dark)
            Spacer(Modifier.width(10.dp))
            BarButton("Ack", Blue, tk(0xFFFFFFFF), onAck)
        }
        Text(hazard.optString("reason"), fontSize = 15.sp, color = Dark)
    }
}

/**
 * The route's own settings (the bar's Settings, as the desktop's dialog): the planning speed and
 * fuel burn its estimates use, saving it (ADR-0009), and clearing it, asked first.
 */
@Composable
internal fun RouteSettingsDialog(
    route: RouteInfo,
    units: Units,
    settings: JSONObject,
    linked: JSONObject?,
    unsaved: Boolean,
    savedError: String?,
    suggestedName: String?,
    send: (JSONObject) -> Unit,
    onCleared: () -> Unit,
    onClose: () -> Unit,
) {
    var asking by remember { mutableStateOf<String?>(null) }   // "clear" or "reload"
    var justDone by remember { mutableStateOf<String?>(null) } // "Saved." or "Reloaded."
    var naming by remember { mutableStateOf(false) }
    fun set(key: String, value: Double) = send(JSONObject().put("cmd", "settings_set").put("key", key).put("value", value))
    fun askName() {
        send(JSONObject().put("cmd", "route_suggest_name").put("utc_offset_min", utcOffsetMin()))
        naming = true
    }
    Dialog(onDismissRequest = onClose) {
        Surface(shape = RoundedCornerShape(16.dp), color = tc(0xFFFFFFFF), modifier = Modifier.widthIn(max = 460.dp)) {
            Column(
                Modifier.verticalScroll(rememberScrollState()).padding(20.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text("Route settings", Modifier.weight(1f), fontSize = 22.sp, fontWeight = FontWeight.Bold, color = Dark)
                    IconButton(onClick = onClose) { Icon(AppIcons.Close, contentDescription = "Close", tint = Dark) }
                }
                Text("Used for estimates before following.", fontSize = 14.sp, color = Gray)
                val speed = settings.settingNumber("boat.cruise_speed")
                val fuel = settings.settingNumber("boat.fuel_per_hour")
                Stepper("Average speed", units.speed(speed)) { set("boat.cruise_speed", units.stepSpeed(speed, it)) }
                Stepper("Fuel burned per hour", if (fuel == 0.0) "Not set" else units.fuelRate(fuel)) {
                    set("boat.fuel_per_hour", units.stepFuel(fuel, it))
                }
                HorizontalDivider(color = tc(0xFFDDE3E8))
                linked?.let { Text(it.optString("name"), fontSize = 17.sp, fontWeight = FontWeight.Bold, color = Dark) }
                val status = when {
                    justDone != null && !unsaved -> justDone
                    linked != null && unsaved -> "Changed since it was saved."
                    else -> null
                }
                status?.let { Text(it, fontSize = 15.sp, color = if (justDone != null && !unsaved) Gray else tc(0xFFB45309)) }
                Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    val canSave = linked == null || unsaved
                    // Nothing to save while nothing has changed: faded.
                    BarButton("Save", null, if (canSave) Dark else Dark.copy(alpha = 0.35f), {
                        if (canSave) {
                            if (linked == null) askName() else {
                                send(JSONObject().put("cmd", "route_save").put("utc_offset_min", utcOffsetMin()))
                                justDone = "Saved."
                            }
                        }
                    }, bold = false)
                    BarButton("Save as", null, Dark, ::askName, bold = false)
                    if (linked != null && unsaved && !route.following) {
                        BarButton(if (asking == "reload") "Confirm reload" else "Reload", null, if (asking == "reload") Red else Dark, {
                            if (asking != "reload") asking = "reload" else {
                                send(JSONObject().put("cmd", "route_open").put("id", linked.optString("id")))
                                asking = null
                                justDone = "Reloaded."
                                onCleared()
                            }
                        }, bold = false)
                    }
                }
                if (asking == "reload") {
                    Text("Reload the saved route? The changes since you saved it are lost.", fontSize = 16.sp, fontWeight = FontWeight.Bold, color = Red)
                }
                savedError?.takeIf { it.isNotEmpty() }?.let { Text(it, fontSize = 14.sp, color = Red) }
                if (asking == "clear") {
                    Text(
                        when {
                            linked == null -> "Clear all ${route.points.size} route points? They aren't saved, so this can't be undone."
                            unsaved -> "Clear the route from the chart? It stays in Storage, but the changes since you saved it are lost."
                            else -> "Clear the route from the chart? It stays in Storage."
                        },
                        fontSize = 16.sp, fontWeight = FontWeight.Bold, color = Red,
                    )
                }
                Row(verticalAlignment = Alignment.CenterVertically) {
                    BarButton(
                        when (asking) { "clear" -> "Keep it"; "reload" -> "Keep changes"; else -> "Done" },
                        tc(0xFF1E2A33), tc(0xFFFFFFFF),
                        { if (asking != null) asking = null else onClose() }, bold = false,
                    )
                    Spacer(Modifier.weight(1f))
                    // Asking: the same button confirms what the question says.
                    BarButton(if (asking == "clear") "Confirm" else "Clear route", null, Red, {
                        if (asking != "clear") asking = "clear" else {
                            send(JSONObject().put("cmd", "route_clear"))
                            onCleared()
                            onClose()
                        }
                    }, bold = false)
                }
            }
        }
    }
    if (naming) {
        RouteNameDialog(suggestedName, onSave = { name ->
            send(JSONObject().put("cmd", "route_save").put("utc_offset_min", utcOffsetMin()).put("name", name))
            naming = false
            justDone = "Saved."
        }, onClose = { naming = false })
    }
}

/** The hazard mark (the desktop's HazardMark), on the card. */
@Composable
internal fun HazardIcon(modifier: Modifier) {
    androidx.compose.foundation.Canvas(modifier) {
        val k = size.minDimension / 22f
        fun o(x: Float, y: Float) = androidx.compose.ui.geometry.Offset(x * k, y * k)
        val tri = androidx.compose.ui.graphics.Path().apply {
            moveTo(11f * k, 2f * k); lineTo(21f * k, 20f * k); lineTo(1f * k, 20f * k); close()
        }
        drawPath(tri, tc(0xFFF5C518))
        drawPath(tri, tc(0xFF7A4A00), style = androidx.compose.ui.graphics.drawscope.Stroke(1.2f * k))
        val cap = androidx.compose.ui.graphics.StrokeCap.Round
        drawLine(tc(0xFF141A21), o(11f, 8f), o(11f, 14f), 2f * k, cap)
        drawLine(tc(0xFF141A21), o(11f, 16.5f), o(11f, 17.5f), 2f * k, cap)
    }
}

@Composable
private fun Stepper(label: String, value: String, onStep: (Int) -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Text(label, fontSize = 15.sp, color = Gray)
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            RoundButton("−") { onStep(-1) }
            Text(value, Modifier.width(150.dp), fontSize = 22.sp, fontWeight = FontWeight.Bold, color = Dark,
                textAlign = androidx.compose.ui.text.style.TextAlign.Center)
            RoundButton("+") { onStep(1) }
        }
    }
}

@Composable
private fun RoundButton(text: String, onClick: () -> Unit) {
    Surface(onClick = onClick, shape = CircleShape, color = tc(0xFFEEF1F3), modifier = Modifier.size(52.dp)) {
        Box(contentAlignment = Alignment.Center) { Text(text, fontSize = 26.sp, color = Dark) }
    }
}

/**
 * A name for the route, before saving it: the core's suggestion, typed over
 * at will. Save or Enter saves; Cancel or closing discards.
 */
@Composable
private fun RouteNameDialog(suggested: String?, onSave: (String) -> Unit, onClose: () -> Unit) {
    var text by remember { mutableStateOf(TextFieldValue(suggested ?: "")) }
    var typed by remember { mutableStateOf(false) }
    // The core's suggestion comes a moment after asking: shown unless the sailor has typed.
    LaunchedEffect(suggested) {
        if (!typed && suggested != null) text = TextFieldValue(suggested, TextRange(0, suggested.length))
    }
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) { focus.requestFocus() }
    fun save() { text.text.trim().takeIf { it.isNotEmpty() }?.let(onSave) }
    Dialog(onDismissRequest = onClose) {
        Surface(shape = RoundedCornerShape(16.dp), color = tc(0xFFFFFFFF), modifier = Modifier.widthIn(max = 460.dp)) {
            Column(Modifier.padding(20.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
                Text("Name the route", fontSize = 20.sp, fontWeight = FontWeight.Bold, color = Dark)
                OutlinedTextField(
                    value = text,
                    onValueChange = { text = it; typed = true },
                    singleLine = true,
                    colors = androidx.compose.material3.OutlinedTextFieldDefaults.colors(
                        focusedBorderColor = Dark, cursorColor = Dark,
                        selectionColors = androidx.compose.foundation.text.selection.TextSelectionColors(Dark, tc(0x403B82F6)),
                    ),
                    keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
                    keyboardActions = KeyboardActions(onDone = { save() }),
                    modifier = Modifier.fillMaxWidth().focusRequester(focus),
                )
                Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    BarButton("Save", tc(0xFF1E2A33), tc(0xFFFFFFFF), ::save, bold = false)
                    BarButton("Cancel", null, Dark, onClose, bold = false)
                }
            }
        }
    }
}
