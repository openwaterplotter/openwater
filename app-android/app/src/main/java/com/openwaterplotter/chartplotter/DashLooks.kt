package com.openwaterplotter.chartplotter

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.rememberTextMeasurer
import java.io.File
import kotlin.math.cos
import kotlin.math.sin

// The pictures to choose by in a dashboard's Style and a tile's setup (pictures over words),
// on the same 112 by 72 grid as the others (Pen, DashPictures.kt).

/** How a tile shows its value: `look` is the kind of tile and the look's name, as "wind/half". */
@Composable
internal fun LookPicture(look: String, modifier: Modifier) {
    val measurer = rememberTextMeasurer()
    Canvas(modifier.aspectRatio(112f / 72f)) {
        val ink = LookInk
        val soft = LookSoft
        val pale = tc(0xFFDFE4E8)
        val rim = tc(0xFF7B8791)
        val blue = tt(RouteBlue)
        val orange = tk(0xFFEA580C)
        val red = tk(0xFFC81E1E)
        val green = tk(0xFF2F9E44)
        drawRect(LookCard)
        with(Pen(this, measurer)) {
            fun spot(x: Float, y: Float, r: Float, deg: Double) =
                x + r * sin(Math.toRadians(deg)).toFloat() to y - r * cos(Math.toRadians(deg)).toFloat()
            /** Marks around a dial, from straight up, clockwise. */
            fun marks(x: Float, y: Float, r: Float, every: Int, from: Int = 0, to: Int = 359, c: Color = soft) {
                for (a in from..to step every) {
                    val (ax, ay) = spot(x, y, r - 4, a.toDouble())
                    val (bx, by) = spot(x, y, r - 1, a.toDouble())
                    line(c, 1.5f, ax, ay, bx, by)
                }
            }
            fun hull(x: Float, y: Float, k: Float, c: Color) =
                shape(c, x, y - 12 * k, x + 6 * k, y - 2 * k, x + 5 * k, y + 11 * k, x - 5 * k, y + 11 * k, x - 6 * k, y - 2 * k, line = 2f)
            /** Port and starboard, either side of the bow. */
            fun sides(x: Float, y: Float, r: Float) {
                arc(red, x, y, r, -140f, 35f, 4f)
                arc(green, x, y, r, -75f, 35f, 4f)
            }
            when (look) {
                "number/", "percent/none" -> words(if (look == "number/") "6.2" else "55%", 56f, 36f, 30f, ink)
                "number/half" -> {
                    arc(pale, 56f, 50f, 34f, 180f, 180f, 7f)
                    arc(blue, 56f, 50f, 34f, 180f, 110f, 7f)
                    line(ink, 3f, 56f, 50f, 64f, 26f)
                    dot(ink, 56f, 50f, 4f)
                }
                "number/dial" -> {
                    arc(pale, 56f, 38f, 27f, 135f, 270f, 6f)
                    arc(blue, 56f, 38f, 27f, 135f, 165f, 6f)
                    line(ink, 3f, 56f, 38f, 65f, 21f)
                    dot(ink, 56f, 38f, 4f)
                }
                "number/graph" -> {
                    line(rim, 1.5f, 14f, 10f, 14f, 60f, 100f, 60f)
                    line(blue, 3f, 18f, 48f, 32f, 38f, 44f, 44f, 58f, 24f, 72f, 32f, 84f, 18f, 98f, 24f)
                }
                "percent/bar" -> {
                    box(pale, 14f, 29f, 84f, 14f, 7f)
                    box(blue, 14f, 29f, 48f, 14f, 7f)
                }
                "percent/ring", "battery/ring" -> {
                    arc(pale, 56f, 36f, 25f, 0f, 360f, 8f)
                    arc(if (look == "battery/ring") green else blue, 56f, 36f, 25f, -90f, 200f, 8f)
                    if (look == "battery/ring") words("12.7", 56f, 36f, 16f, ink)
                }
                "battery/rows" -> for ((i, t) in listOf("12.7 V", "55%", "4.2 A").withIndex()) {
                    box(soft, 14f, 14f + i * 20, 28f, 5f, 2.5f)
                    words(t, 76f, 16f + i * 20, 15f, ink)
                }
                "bars/vertical" -> for ((i, h) in listOf(40f, 24f, 32f).withIndex()) {
                    box(pale, 24f + i * 25, 12f, 15f, 48f, 3f)
                    box(blue, 24f + i * 25, 60f - h, 15f, h, 3f)
                }
                "bars/horizontal" -> for ((i, w) in listOf(70f, 40f, 56f).withIndex()) {
                    box(pale, 14f, 11f + i * 19, 84f, 12f, 3f)
                    box(blue, 14f, 11f + i * 19, w, 12f, 3f)
                }
                "tide/number" -> {
                    shape(blue, 18f, 29f, 25f, 17f, 32f, 29f)
                    words("8.4", 70f, 23f, 20f, ink)
                    shape(soft, 18f, 43f, 25f, 55f, 32f, 43f)
                    words("1.2", 70f, 49f, 20f, ink)
                }
                "tide/curve" -> {
                    d.drawPath(wave(), tc(0xFF1F5F99), style = androidx.compose.ui.graphics.drawscope.Stroke(3f * u))
                    dot(red, 56f, 31f, 5f)
                }
                // A direction's: the card turns under a mark; the rose stays, and its needle turns.
                "direction/card" -> {
                    dot(rim, 56f, 40f, 28f, 2f)
                    marks(56f, 40f, 28f, 30)
                    val (nx, ny) = spot(56f, 40f, 17f, -40.0)
                    words("N", nx, ny, 14f, red)
                    val (ex, ey) = spot(56f, 40f, 17f, 50.0)
                    words("E", ex, ey, 14f, ink)
                    shape(orange, 51f, 3f, 61f, 3f, 56f, 13f)
                }
                "direction/rose" -> {
                    dot(rim, 56f, 36f, 31f, 2f)
                    marks(56f, 36f, 31f, 30)
                    words("N", 56f, 15f, 13f, red)
                    val (tx, ty) = spot(56f, 36f, 21f, 50.0)
                    val (lx, ly) = spot(56f, 36f, 14f, 205.0)
                    val (rx, ry) = spot(56f, 36f, 14f, 255.0)
                    shape(orange, tx, ty, lx, ly, 56f, 36f, rx, ry)
                }
                "direction/big" -> words("055°", 56f, 36f, 34f, ink)
                "direction/tape" -> {
                    box(pale, 8f, 22f, 96f, 30f, 4f)
                    for (i in 0..8) line(soft, 1.5f, 16f + i * 10, 46f, 16f + i * 10, 51f)
                    words("N", 28f, 34f, 13f, red)
                    words("NE", 80f, 34f, 13f, ink)
                    line(orange, 3f, 56f, 18f, 56f, 56f)
                }
                "wind/dial" -> {
                    dot(rim, 56f, 36f, 31f, 2f)
                    marks(56f, 36f, 31f, 30)
                    sides(56f, 36f, 23f)
                    val (tx, ty) = spot(56f, 36f, 20f, 40.0)
                    line(orange, 4f, 56f, 36f, tx, ty)
                }
                "wind/boat" -> {
                    hull(56f, 40f, 1.9f, ink)
                    val (ax, ay) = spot(56f, 40f, 34f, 45.0)
                    val (bx, by) = spot(56f, 40f, 16f, 45.0)
                    line(orange, 4f, ax, ay, bx, by)
                    line(orange, 4f, bx + 10, by, bx, by, bx, by - 10)
                }
                "wind/half" -> {
                    arc(rim, 56f, 56f, 42f, 180f, 180f, 2f)
                    marks(56f, 56f, 42f, 30, -90, 90)
                    sides(56f, 56f, 33f)
                    val (tx, ty) = spot(56f, 56f, 30f, 40.0)
                    line(orange, 4f, 56f, 56f, tx, ty)
                }
                "wind/strip" -> {
                    box(red, 8f, 30f, 46f, 8f, 3f)
                    box(green, 58f, 30f, 46f, 8f, 3f)
                    for (i in 0..8) line(soft, 1.5f, 12f + i * 11, 44f, 12f + i * 11, 50f)
                    shape(orange, 74f, 12f, 86f, 12f, 80f, 27f)
                }
                "wind/big" -> {
                    words("9.1", 46f, 36f, 34f, ink)
                    line(orange, 4f, 98f, 20f, 86f, 48f)
                    line(orange, 4f, 86f, 36f, 86f, 48f, 97f, 43f)
                }
                "wind/compass" -> {
                    dot(rim, 56f, 36f, 31f, 2f)
                    words("N", 56f, 13f, 12f, red)
                    marks(56f, 36f, 31f, 30, 30, 330)
                    hull(56f, 38f, 1f, ink)
                    for ((c, a) in listOf(orange to 50.0, blue to 80.0)) {
                        val (ax, ay) = spot(56f, 36f, 27f, a)
                        val (bx, by) = spot(56f, 36f, 13f, a)
                        line(c, 4f, ax, ay, bx, by)
                    }
                }
            }
        }
    }
}

/**
 * A dashboard's style, as it would look: `choice` is the setting and its value, as
 * "background/apart". `palette`: the dashboard's tiles' own colors. ("colors/light" and
 * "colors/dark" are always those, dimmed by dusk and night.)
 */
@Composable
internal fun StylePicture(choice: String, palette: String, background: String, picture: Pair<File, Triple<Double, Double, Double>>?, modifier: Modifier) {
    val measurer = rememberTextMeasurer()
    Box(modifier.aspectRatio(112f / 72f)) {
        if (choice == "background/picture" && picture != null) {
            val (z, x, y) = picture.second
            PictureFrame(picture.first, z, x, y, Modifier.matchParentSize())
        }
        Canvas(Modifier.matchParentSize()) {
            val tile: Color
            val ink: Color
            val edge: Color
            val apart: Color
            when (choice) {
                // (Gray at dusk and night: white would dazzle.)
                "colors/light" -> {
                    val day = Theme.palette == "day"
                    tile = tk(if (day) 0xFFFFFFFF else 0xFF8B96A0); ink = tk(0xFF141A21)
                    edge = tk(if (day) 0xFFC5CDD4 else 0xFF5B6670); apart = tk(if (day) 0xFFE6EAEE else 0xFF6B7680)
                }
                "colors/dark" -> { tile = tk(0xFF171819); ink = tk(0xFFD5DDE4); edge = tk(0xFF4A555F); apart = tk(0xFF2B3237) }
                else -> { tile = tcIn(0xFFFFFFFF, palette); ink = tcIn(0xFF141A21, palette); edge = tcIn(0xFF8B96A0, palette); apart = tcIn(0xFFD3DAE0, palette) }
            }
            val small = tcIn(0xFF4A5560, palette)
            with(Pen(this, measurer)) {
                fun two(x: Float = 11f, y: Float = 12f, w: Float = 42f, h: Float = 48f, gap: Float = 6f) {
                    for (i in 0..1) {
                        val left = x + i * (w + gap)
                        box(tile, left, y, w, h, 6f)
                        box(edge, left, y, w, h, 6f, 1f)
                        box(ink, left + w / 2 - 10, y + h / 2 - 5, 20f, 10f, 3f)
                    }
                }
                when (choice) {
                    "colors/light", "colors/dark" -> {
                        drawRect(if (background == "tiles") tile else apart)
                        two()
                    }
                    "background/tiles" -> { drawRect(tile); two() }
                    "background/apart" -> { drawRect(apart); two() }
                    "background/picture" -> two()
                    "labels/full" -> {
                        drawRect(tile)
                        words("Speed over ground", 56f, 24f, 9.5f, small, bold = false)
                        words("6.2", 56f, 47f, 26f, ink)
                    }
                    "labels/short" -> {
                        drawRect(tile)
                        words("SOG", 56f, 22f, 13f, small, bold = false)
                        words("6.2", 56f, 47f, 26f, ink)
                    }
                    "layout/standard" -> {
                        drawRect(tile)
                        words("Depth", 56f, 22f, 12f, small, bold = false)
                        words("49", 56f, 47f, 24f, ink)
                    }
                    "layout/far" -> {
                        drawRect(tile)
                        words("Depth", 56f, 19f, 20f, small, bold = false)
                        words("49", 56f, 48f, 34f, ink)
                    }
                    // Tiles that stop short of the screen's edges, and stretched to them.
                    "size/made" -> { drawRect(apart); two(8f, 8f, 28f, 36f, 4f) }
                    "size/fill" -> { drawRect(apart); two(5f, 5f, 49f, 62f, 4f) }
                }
            }
        }
    }
}
