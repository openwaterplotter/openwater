package com.openwaterplotter.chartplotter

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

// The app's places (docs/09 §9.3), dark in every palette: it's what makes the app recognizable at
// a glance. Two menus (Settings → Display → Menu): Mini, a pill of icons over
// the chart, at the bottom upright and at the left on its side, unless chosen otherwise on a phone;
// and Full, with names, unless chosen otherwise on a bigger screen: upright a bar along the bottom,
// on its side a rail down the left (a phone on its side is too short for it: always Mini there).

private val MenuColor get() = tc(0xFF1D2830)
private val MenuInk get() = tc(0xFFC9D3DB)
private val MenuPicked get() = tc(0xFFF5A04A)
private val MenuPill get() = tc(0xFF34444F)

internal enum class Place(val label: String, val icon: ImageVector) {
    Dashboard("Dashboard", AppIcons.Dashboard),
    Chart("Chart", AppIcons.Chart),
    Storage("Storage", AppIcons.Storage),
    Settings("Settings", AppIcons.Settings),
}

/** Full's bar and rail, and Mini at the bottom and at the side. */
internal enum class MenuShape { Bar, Rail, MiniBottom, MiniSide }

/** The names grow with the phone's text size as far as four fit side by side. */
private const val MaxNameScale = 1.5f

@Composable
internal fun nameSize(): Dp = 12.dp * LocalDensity.current.fontScale.coerceIn(0.85f, MaxNameScale)

/** The bar's height, without the room for the phone's own bar under it. */
@Composable
internal fun menuBarHeight(): Dp = 6.dp + 32.dp + 2.dp + nameSize() * 4 / 3 + 8.dp

internal val RailWidth = 88.dp
internal val MiniWidth = 64.dp

@Composable
private fun PlaceItem(p: Place, picked: Boolean, onPick: (Place) -> Unit, modifier: Modifier) {
    Column(
        modifier.selectable(picked, role = Role.Tab) { onPick(p) }.padding(top = 6.dp, bottom = 8.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        val shape = RoundedCornerShape(16.dp)
        Box(
            Modifier.size(width = 56.dp, height = 32.dp).then(if (picked) Modifier.background(MenuPill, shape) else Modifier),
            contentAlignment = Alignment.Center,
        ) { Icon(p.icon, contentDescription = null, Modifier.size(24.dp), tint = if (picked) MenuPicked else MenuInk) }
        val size = nameSize()
        val sp = with(LocalDensity.current) { size.toSp() }
        val line = with(LocalDensity.current) { (size * 4 / 3).toSp() }
        Text(
            p.label, fontSize = sp, lineHeight = line, fontWeight = FontWeight.Medium, letterSpacing = 0.sp,
            color = if (picked) MenuPicked else MenuInk, maxLines = 1, softWrap = false,
        )
    }
}

/** Along the bottom; `room` is what the phone's own bar (and a cutout) takes. */
@Composable
internal fun PlacesBar(picked: Place, onPick: (Place) -> Unit, room: PaddingValues, modifier: Modifier = Modifier) {
    Box(modifier.fillMaxWidth().background(MenuColor).padding(room)) {
        Row(Modifier.fillMaxWidth().height(menuBarHeight()).selectableGroup()) {
            for (p in Place.entries) PlaceItem(p, p == picked, onPick, Modifier.weight(1f).fillMaxHeight())
        }
    }
}

/** Down the left side of a wide screen. */
@Composable
internal fun PlacesRail(picked: Place, onPick: (Place) -> Unit, room: PaddingValues, modifier: Modifier = Modifier) {
    Box(modifier.fillMaxHeight().background(MenuColor).padding(room)) {
        Column(Modifier.width(RailWidth).padding(top = 8.dp).selectableGroup(), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            for (p in Place.entries) PlaceItem(p, p == picked, onPick, Modifier.fillMaxWidth())
        }
    }
}

/**
 * The mini menu: the places' icons in a pill over the chart, down its left (`side`) or across its
 * bottom.
 */
@Composable
internal fun PlacesMini(picked: Place, onPick: (Place) -> Unit, side: Boolean, modifier: Modifier = Modifier) {
    val shape = RoundedCornerShape(32.dp)
    val pill = modifier.shadow(4.dp, shape).clip(shape).background(MenuColor).padding(if (side) PaddingValues(vertical = 8.dp) else PaddingValues(horizontal = 8.dp))
        .selectableGroup()
    val items: @Composable () -> Unit = {
        for (p in Place.entries) {
            val on = p == picked
            Box(
                Modifier.size(width = MiniWidth, height = TouchSize).selectable(on, role = Role.Tab) { onPick(p) }
                    .semantics { contentDescription = p.label },
                contentAlignment = Alignment.Center,
            ) {
                val inner = RoundedCornerShape(20.dp)
                Box(
                    Modifier.size(width = 52.dp, height = 40.dp).then(if (on) Modifier.background(MenuPill, inner) else Modifier),
                    contentAlignment = Alignment.Center,
                ) { Icon(p.icon, contentDescription = null, Modifier.size(24.dp), tint = if (on) MenuPicked else MenuInk) }
            }
        }
    }
    if (side) Column(pill) { items() } else Row(pill) { items() }
}

/** A chart (114 by 168) for the pictures below: water, land and the boat. */
private fun DrawScope.drawChart(u: Float) {
    drawRect(tm(0xFFCFE2F1))
    drawPath(Path().apply {
        moveTo(78 * u, 0f)
        cubicTo(70 * u, 30 * u, 96 * u, 52 * u, 88 * u, 84 * u)
        cubicTo(80 * u, 116 * u, 104 * u, 130 * u, 98 * u, 168 * u)
        lineTo(114 * u, 168 * u); lineTo(114 * u, 0f); close()
    }, tm(0xFFE4D5A3))
    drawPath(Path().apply {
        moveTo(46 * u, 74 * u); lineTo(54 * u, 96 * u); lineTo(46 * u, 91 * u); lineTo(38 * u, 96 * u); close()
    }, tm(0xFFE0201B))
}

/**
 * Dark mode's choices: the same chart under light or dark controls; as the phone, half of each.
 */
@Composable
internal fun DarkPicture(mode: String, modifier: Modifier) {
    Canvas(modifier.aspectRatio(114f / 168f)) {
        val u = size.width / 114f
        drawChart(u)
        fun controls(p: String) {
            fun round(day: Long, x: Float, y: Float, w: Float, h: Float, r: Float) =
                drawRoundRect(tcIn(day, p), Offset(x * u, y * u), Size(w * u, h * u), CornerRadius(r * u))
            round(0xFFFFFFFF, 22f, 10f, 70f, 18f, 9f)
            round(0xFF141A21, 34f, 16f, 46f, 6f, 3f)
            round(0xFFFFFFFF, 8f, 112f, 98f, 48f, 10f)
            round(0xFF141A21, 18f, 124f, 78f, 6f, 3f)
            round(0xFF4A5560, 18f, 140f, 60f, 6f, 3f)
        }
        val middle = size.width / 2
        if (mode == "phone") {
            clipRect(right = middle) { controls("day") }
            clipRect(left = middle) { controls("dark") }
        } else controls(if (mode == "dark") "dark" else "day")
    }
}

/** What each menu looks like, on a small phone (114 by 168), to choose by. */
@Composable
internal fun MenuPicture(mini: Boolean, modifier: Modifier) {
    Canvas(modifier.aspectRatio(114f / 168f)) {
        val u = size.width / 114f
        fun round(color: Color, x: Float, y: Float, w: Float, h: Float, r: Float) =
            drawRoundRect(color, Offset(x * u, y * u), Size(w * u, h * u), CornerRadius(r * u))
        drawChart(u)
        round(LookCard, 35f, 10f, 44f, 14f, 7f)
        if (mini) round(MenuColor, 25f, 140f, 64f, 20f, 10f) else drawRect(MenuColor, Offset(0f, 136 * u), Size(size.width, 32 * u))
        for ((i, x) in (if (mini) listOf(36f, 50f, 64f, 78f) else listOf(18f, 44f, 70f, 96f)).withIndex()) {
            val ink = if (i == 1) MenuPicked else MenuInk
            drawCircle(ink, 3.5f * u, Offset(x * u, (if (mini) 150 else 146) * u))
            if (!mini) round(ink, x - 8, 153f, 16f, 3f, 1.5f)
        }
    }
}
