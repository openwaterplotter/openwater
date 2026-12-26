package com.openwaterplotter.chartplotter

import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.TextMeasurer
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import kotlin.math.cos
import kotlin.math.sin

// The dashboards' pictures to choose by (pictures over words): every kind of
// tile, in the Add sheet, and the parts a chart tile shows, in its setup.

/**
 * The kinds of tile in the Add sheet, the most used first, their names, and the group each is in
 * beside All (those in neither are only there).
 */
private class Kind(val type: String, val name: String, val group: String = "")

private val Kinds = listOf(
    Kind("number", "Number", "Boat"), Kind("percent", "Percentage", "Boat"), Kind("wind", "Wind", "Weather"),
    Kind("chart", "Chart", "Boat"), Kind("tide", "Tide", "Weather"), Kind("direction", "Direction", "Boat"),
    Kind("bars", "Percentages", "Boat"), Kind("engine", "Engine", "Boat"), Kind("battery", "Battery", "Boat"),
    Kind("anchor", "Anchor alarm", "Boat"), Kind("clock", "Clock", "Time"), Kind("position", "Position", "Boat"),
    Kind("timeline", "Timeline", "Time"), Kind("timer", "Timer", "Time"), Kind("eta", "Arrival time", "Time"),
    Kind("follow", "Follow route", "Boat"), Kind("tidetimes", "Tide times", "Weather"), Kind("tidedepth", "Depth with tide", "Weather"),
    Kind("current", "Current", "Weather"), Kind("sun", "Sunrise and sunset", "Time"), Kind("sunpath", "Sun path", "Time"),
    Kind("daylight", "Day and night", "Time"), Kind("moon", "Moon", "Time"), Kind("text", "Text"), Kind("image", "Picture"),
    Kind("plotter", "This plotter", "Boat"), Kind("mob", "Crew overboard", "Boat"),
)

/** Add a tile: a picture of each kind. `why(type)`: why it can't be added, "" when it can. */
@Composable
internal fun AddTileSheet(why: (String) -> String, onPick: (String) -> Unit, onClose: () -> Unit) {
    var group by remember { mutableStateOf("All") }
    DashDrawer(onClose) {
        DrawerTitle("Add a tile", onClose = onClose)
        Row(
            Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).selectableGroup().padding(start = 16.dp, end = 16.dp, bottom = 4.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) { for (g in listOf("All", "Boat", "Weather", "Time")) GroupChip(g, g == group) { group = g } }
        LazyVerticalGrid(
            GridCells.Adaptive(if (stacked()) 140.dp else 100.dp), Modifier.fillMaxWidth(),
            contentPadding = PaddingValues(start = 10.dp, end = 10.dp, top = 4.dp, bottom = 24.dp),
        ) {
            items(Kinds.filter { group == "All" || it.group == group }, key = { it.type }) { k -> KindChoice(k, why(k.type)) { onPick(k.type) } }
        }
    }
}

@Composable
internal fun GroupChip(name: String, on: Boolean, role: Role = Role.RadioButton, onClick: () -> Unit) {
    val shape = RoundedCornerShape(20.dp)
    Box(
        Modifier.heightIn(min = TouchSize).then(
            if (role == Role.Checkbox) Modifier.toggleable(on, role = role) { onClick() }
            else Modifier.selectable(on, role = role, onClick = onClick)
        ),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            name,
            Modifier.clip(shape).background(if (on) tc(0xFF1E2A33) else LookCard).border(1.dp, if (on) tc(0xFF1E2A33) else tc(0xFF7B8791), shape)
                .padding(horizontal = 16.dp, vertical = 10.dp),
            style = MaterialTheme.typography.labelLarge, color = if (on) tc(0xFFFFFFFF) else LookInk,
        )
    }
}

@Composable
private fun KindChoice(kind: Kind, why: String, onClick: () -> Unit) {
    val shape = RoundedCornerShape(14.dp)
    Column(
        Modifier.clip(shape).clickable(enabled = why.isEmpty(), role = Role.Button, onClick = onClick).padding(6.dp),
        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        KindPicture(kind.type, Modifier.fillMaxWidth().alpha(if (why.isEmpty()) 1f else 0.4f).clip(shape).border(1.dp, tc(0xFF8B96A0), shape))
        Text(kind.name, style = MaterialTheme.typography.bodyMedium, color = if (why.isEmpty()) LookInk else LookSoft, textAlign = TextAlign.Center)
        if (why.isNotEmpty()) Text(why, style = MaterialTheme.typography.labelMedium, color = LookSoft, textAlign = TextAlign.Center)
    }
}

/** Drawing on a 112 by 72 grid, whatever size the picture is. */
internal class Pen(val d: DrawScope, val measurer: TextMeasurer) {
    val u = d.size.width / 112f
    fun at(x: Float, y: Float) = Offset(x * u, y * u)
    fun box(c: Color, x: Float, y: Float, w: Float, h: Float, r: Float = 0f, line: Float = 0f) =
        d.drawRoundRect(c, at(x, y), Size(w * u, h * u), CornerRadius(r * u), style = if (line > 0) Stroke(line * u) else androidx.compose.ui.graphics.drawscope.Fill)
    fun dot(c: Color, x: Float, y: Float, r: Float, line: Float = 0f) =
        d.drawCircle(c, r * u, at(x, y), style = if (line > 0) Stroke(line * u) else androidx.compose.ui.graphics.drawscope.Fill)
    /** From `from` degrees (0 to the right, clockwise). */
    fun arc(c: Color, x: Float, y: Float, r: Float, from: Float, sweep: Float, line: Float) =
        d.drawArc(c, from, sweep, false, at(x - r, y - r), Size(2 * r * u, 2 * r * u), style = Stroke(line * u, cap = StrokeCap.Round))
    fun line(c: Color, w: Float, vararg p: Float) {
        for (i in 0 until p.size / 2 - 1) d.drawLine(c, at(p[2 * i], p[2 * i + 1]), at(p[2 * i + 2], p[2 * i + 3]), w * u, StrokeCap.Round)
    }
    fun shape(c: Color, vararg p: Float, line: Float = 0f) {
        val path = Path().apply {
            for (i in 0 until p.size / 2) if (i == 0) moveTo(p[0] * u, p[1] * u) else lineTo(p[2 * i] * u, p[2 * i + 1] * u)
            close()
        }
        if (line > 0) d.drawPath(path, c, style = Stroke(line * u, join = StrokeJoin.Round)) else d.drawPath(path, c)
    }
    /**
     * Words centered on a point. (Part of the picture: their size follows the picture's, not the
     * phone's text size.)
     */
    fun words(s: String, x: Float, y: Float, size: Float, c: Color, bold: Boolean = true) = with(d) {
        val m = measurer.measure(s, TextStyle(c, (size * u).toSp(), if (bold) FontWeight.Bold else FontWeight.Medium), softWrap = false, maxLines = 1)
        drawText(m, topLeft = Offset(x * u - m.size.width / 2f, y * u - m.size.height / 2f))
    }
    /** A curve through high and low water, across the picture. */
    fun wave(): Path = Path().apply {
        moveTo(0f, 46 * u)
        cubicTo(18 * u, 46 * u, 20 * u, 18 * u, 40 * u, 18 * u)
        cubicTo(60 * u, 18 * u, 62 * u, 54 * u, 82 * u, 54 * u)
        cubicTo(98 * u, 54 * u, 100 * u, 32 * u, 112 * u, 30 * u)
    }
    /** Water and a shore, in the chart's colors. */
    fun sea() {
        d.drawRect(tm(0xFFCFE2F1))
        d.drawPath(Path().apply {
            moveTo(84 * u, 0f)
            cubicTo(78 * u, 24 * u, 100 * u, 40 * u, 92 * u, 72 * u)
            lineTo(112 * u, 72 * u); lineTo(112 * u, 0f); close()
        }, tm(0xFFE4D5A3))
    }
    fun route() {
        line(tm(RouteBlue), 3f, 14f, 58f, 44f, 30f, 74f, 44f)
        for ((x, y) in listOf(14f to 58f, 44f to 30f, 74f to 44f)) { dot(tm(0xFFFFFFFF), x, y, 6.5f); dot(tm(RouteBlue), x, y, 5f) }
    }
}

/** A picture of a kind of tile. */
@Composable
internal fun KindPicture(type: String, modifier: Modifier) {
    val measurer = rememberTextMeasurer()
    Canvas(modifier.aspectRatio(112f / 72f)) {
        val ink = LookInk
        val soft = LookSoft
        val pale = tc(0xFFDFE4E8)
        val blue = tt(RouteBlue)
        val orange = tk(0xFFEA580C)
        val red = tk(0xFFC81E1E)
        val green = tk(0xFF2F9E44)
        val sun = tk(0xFFF59E0B)
        drawRect(LookCard)
        with(Pen(this, measurer)) {
            fun dial(x: Float = 56f, r: Float = 28f) = dot(tc(0xFF7B8791), x, 36f, r, 2f)
            when (type) {
                "number" -> words("6.2", 56f, 36f, 32f, ink)
                "percent" -> {
                    arc(pale, 56f, 36f, 25f, 0f, 360f, 8f)
                    arc(blue, 56f, 36f, 25f, -90f, 270f, 8f)
                    words("75", 56f, 36f, 18f, ink)
                }
                "bars" -> for ((i, h) in listOf(40f, 24f, 32f).withIndex()) {
                    box(pale, 24f + i * 25, 12f, 15f, 48f, 3f)
                    box(if (i == 1) orange else blue, 24f + i * 25, 60f - h, 15f, h, 3f)
                }
                "wind" -> {
                    dial()
                    arc(red, 56f, 36f, 24f, -145f, 35f, 5f)
                    arc(green, 56f, 36f, 24f, -70f, 35f, 5f)
                    line(orange, 4f, 56f, 36f, 71f, 19f)
                }
                "direction" -> {
                    dial()
                    for (k in 0 until 12) {
                        val a = Math.toRadians(k * 30.0)
                        val c = cos(a).toFloat()
                        val s = sin(a).toFloat()
                        line(soft, 1.5f, 56 + c * 24, 36 + s * 24, 56 + c * 27, 36 + s * 27)
                    }
                    shape(ink, 56f, 17f, 65f, 50f, 56f, 43f, 47f, 50f)
                }
                "position" -> {
                    words("47°41.1′ N", 56f, 25f, 15f, ink)
                    words("122°24.9′ W", 56f, 47f, 15f, ink)
                }
                "chart" -> { sea(); route() }
                "engine" -> {
                    arc(pale, 56f, 42f, 28f, 160f, 220f, 7f)
                    arc(blue, 56f, 42f, 28f, 160f, 120f, 7f)
                    line(ink, 3f, 56f, 42f, 49f, 23f)
                    dot(ink, 56f, 42f, 4f)
                }
                "battery" -> {
                    box(ink, 26f, 21f, 54f, 30f, 5f, 3f)
                    box(ink, 82f, 30f, 5f, 12f, 2f)
                    box(green, 31f, 26f, 32f, 20f, 2f)
                }
                "anchor" -> {
                    dot(blue.copy(alpha = 0.12f), 56f, 36f, 30f)
                    dot(blue, 56f, 36f, 30f, 2f)
                    dot(ink, 56f, 19f, 4f, 2.5f)
                    line(ink, 3f, 56f, 23f, 56f, 53f)
                    line(ink, 3f, 47f, 30f, 65f, 30f)
                    arc(ink, 56f, 38f, 15f, 20f, 140f, 3f)
                }
                "follow" -> {
                    box(tk(RouteBlue), 12f, 20f, 88f, 32f, 10f)
                    words("Follow", 56f, 36f, 18f, tk(0xFFFFFFFF))
                }
                "mob" -> d.lifeRing(Offset(29 * u, 9 * u), 54 * u, tk(0xFFD3261B), tk(0xFFFFFFFF))
                "eta" -> {
                    line(ink, 3f, 22f, 56f, 22f, 16f)
                    shape(blue, 22f, 16f, 44f, 16f, 38f, 24f, 44f, 32f, 22f, 32f)
                    words("3:44", 74f, 40f, 22f, ink)
                }
                "clock" -> {
                    dot(ink, 56f, 36f, 27f, 3f)
                    line(ink, 3f, 56f, 20f, 56f, 36f, 67f, 43f)
                }
                "timer" -> {
                    box(ink, 50f, 4f, 12f, 5f, 2f)
                    dot(pale, 56f, 39f, 26f, 5f)
                    arc(orange, 56f, 39f, 26f, -90f, 230f, 5f)
                    words("5:00", 56f, 39f, 15f, ink)
                }
                "timeline" -> {
                    box(pale, 8f, 22f, 96f, 30f, 5f)
                    for (x in listOf(48f, 68f, 88f)) line(soft, 1.5f, x, 44f, x, 51f)
                    line(blue, 3f, 28f, 35f, 72f, 35f)
                    dot(blue, 72f, 35f, 5f)
                    line(ink, 3f, 28f, 22f, 28f, 52f)
                }
                "tide", "tidetimes", "tidedepth" -> if (type == "tidetimes") {
                    for ((i, t) in listOf("5:48", "11:20", "6:02").withIndex()) {
                        val y = 16f + i * 20
                        if (i % 2 == 0) shape(blue, 22f, y + 5, 28f, y - 5, 34f, y + 5) else shape(soft, 22f, y - 5, 28f, y + 5, 34f, y - 5)
                        words(t, 66f, y, 15f, ink)
                    }
                } else {
                    val fill = Path().apply { addPath(wave()); lineTo(size.width, size.height); lineTo(0f, size.height); close() }
                    drawPath(fill, tc(0xFFBCD7EF))
                    drawPath(wave(), tc(0xFF1F5F99), style = Stroke(2.5f * u))
                    if (type == "tidedepth") {
                        line(ink, 2.5f, 56f, 34f, 56f, 64f)
                        shape(ink, 51f, 37f, 56f, 29f, 61f, 37f)
                        shape(ink, 51f, 61f, 56f, 69f, 61f, 61f)
                    } else dot(red, 56f, 31f, 4.5f)
                }
                "current" -> {
                    line(blue, 6f, 24f, 52f, 78f, 22f)
                    line(blue, 6f, 60f, 19f, 79f, 21f, 72f, 39f)
                }
                "sun" -> {
                    line(soft, 2.5f, 16f, 50f, 96f, 50f)
                    drawArc(sun, 180f, 180f, true, at(38f, 32f), Size(36 * u, 36 * u))
                    for (a in listOf(200.0, 235.0, 270.0, 305.0, 340.0)) {
                        val c = cos(Math.toRadians(a)).toFloat()
                        val s = sin(Math.toRadians(a)).toFloat()
                        line(sun, 3f, 56 + c * 24, 50 + s * 24, 56 + c * 32, 50 + s * 32)
                    }
                }
                "sunpath" -> {
                    line(soft, 2f, 10f, 54f, 102f, 54f)
                    arc(soft, 56f, 54f, 38f, 180f, 180f, 2f)
                    dot(sun, 83f, 27f, 8f)
                }
                "daylight" -> {
                    box(tk(0xFF1E2A33), 8f, 24f, 96f, 24f, 6f)
                    box(tk(0xFF8EC5F0), 34f, 24f, 44f, 24f)
                    dot(sun, 56f, 36f, 7f)
                }
                "moon" -> {
                    dot(tk(0xFF1E2A33), 56f, 36f, 27f)
                    drawPath(Path().apply {
                        moveTo(56 * u, 9 * u)
                        cubicTo(92 * u, 9 * u, 92 * u, 63 * u, 56 * u, 63 * u)
                        cubicTo(70 * u, 52 * u, 70 * u, 20 * u, 56 * u, 9 * u)
                        close()
                    }, tk(0xFFF3EBD0))
                }
                "text" -> {
                    words("Aa", 34f, 36f, 28f, ink)
                    for ((i, w) in listOf(38f, 30f, 36f).withIndex()) box(soft, 62f, 22f + i * 11, w, 5f, 2.5f)
                }
                "image" -> {
                    box(tk(0xFF8EC5F0), 20f, 10f, 72f, 52f, 5f)
                    dot(sun, 40f, 25f, 6f)
                    shape(tk(0xFF2F7D4F), 20f, 58f, 44f, 34f, 58f, 48f, 70f, 38f, 92f, 58f)
                }
                "plotter" -> {
                    box(ink, 24f, 10f, 64f, 40f, 4f, 3f)
                    line(ink, 3f, 56f, 50f, 56f, 60f)
                    line(ink, 3f, 40f, 61f, 72f, 61f)
                    line(blue, 2.5f, 32f, 34f, 44f, 34f, 50f, 22f, 60f, 42f, 66f, 30f, 80f, 30f)
                }
            }
        }
    }
}

/**
 * A part a chart tile shows, on a small chart: "route", "route_bar" (the route's progress),
 * "info_card", "layers_button", "zoom_buttons", "follow_buttons" (back to the boat) or
 * "mob_button" (crew overboard).
 */
@Composable
internal fun ChartPartPicture(part: String, modifier: Modifier) {
    if (part == "wind") return WindPicture("colors", modifier)
    val measurer = rememberTextMeasurer()
    Canvas(modifier.aspectRatio(112f / 72f)) {
        val ink = LookInk
        val soft = LookSoft
        with(Pen(this, measurer)) {
            fun knob(x: Float, y: Float, r: Float) { dot(LookCard, x, y, r); dot(tc(0xFF7B8791), x, y, r, 1f) }
            sea()
            when (part) {
                "route" -> route()
                "route_bar" -> {
                    box(LookCard, 24f, 7f, 64f, 15f, 7.5f)
                    box(ink, 33f, 12f, 46f, 5f, 2.5f)
                    box(LookCard, 8f, 46f, 96f, 20f, 6f)
                    box(ink, 16f, 53f, 44f, 5f, 2.5f)
                    box(LookRed, 78f, 51f, 19f, 10f, 5f, 1.5f)
                }
                "info_card" -> {
                    dot(tm(0xFF141A21), 48f, 18f, 9f, 2.5f)
                    box(LookCard, 8f, 36f, 96f, 44f, 6f)
                    box(ink, 16f, 44f, 40f, 6f, 3f)
                    box(soft, 16f, 56f, 72f, 5f, 2.5f)
                }
                "layers_button" -> {
                    knob(56f, 36f, 18f)
                    shape(ink, 56f, 33f, 66f, 39f, 56f, 45f, 46f, 39f, line = 2.5f)
                    shape(ink, 56f, 26f, 66f, 32f, 56f, 38f, 46f, 32f, line = 2.5f)
                }
                "wind_button" -> {
                    knob(56f, 36f, 18f)
                    d.drawPath(Path().apply {
                        moveTo(45 * u, 33 * u); lineTo(58 * u, 33 * u)
                        cubicTo(64 * u, 33 * u, 64 * u, 25 * u, 58 * u, 25 * u)
                        cubicTo(56 * u, 25 * u, 55 * u, 26 * u, 55 * u, 27.5f * u)
                        moveTo(45 * u, 39 * u); lineTo(63 * u, 39 * u)
                        cubicTo(70 * u, 39 * u, 70 * u, 48 * u, 63 * u, 48 * u)
                        cubicTo(61 * u, 48 * u, 60 * u, 47 * u, 60 * u, 45.5f * u)
                    }, ink, style = Stroke(2.5f * u, cap = StrokeCap.Round))
                }
                "zoom_buttons" -> for (y in listOf(19f, 53f)) {
                    knob(56f, y, 14f)
                    line(ink, 2.5f, 50f, y, 62f, y)
                    if (y < 36f) line(ink, 2.5f, 56f, y - 6, 56f, y + 6)
                }
                "follow_buttons" -> {
                    knob(56f, 36f, 18f)
                    dot(ink, 56f, 36f, 6f, 2.5f)
                    line(ink, 2.5f, 56f, 25f, 56f, 30f)
                    line(ink, 2.5f, 56f, 42f, 56f, 47f)
                    line(ink, 2.5f, 45f, 36f, 50f, 36f)
                    line(ink, 2.5f, 62f, 36f, 67f, 36f)
                }
                "mob_button" -> {
                    knob(56f, 36f, 18f)
                    d.lifeRing(Offset(43 * u, 23 * u), 26 * u, tk(0xFFD3261B), tk(0xFFFFFFFF))
                }
            }
        }
    }
}
