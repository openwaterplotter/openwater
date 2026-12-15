package com.openwaterplotter.chartplotter

import androidx.compose.material3.ColorScheme
import androidx.compose.material3.SwitchColors
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import uniffi.chartcore_uniffi.paletteRgb

// The app's colors in the boat's palette: day, dusk or night (FR-CHT-005), as the desktop's
// Theme.qml. Every color is written as its day color and goes through one of two functions:
//   tc(0xFFF4F6F8)   most colors: by dusk and night, light turns dark and dark light
//                    (backgrounds, text, the chart's own colors);
//   tk(0xFFEA580C)   dark surfaces and accents: same lightness, only dimmed.
// Accents are kept by tc too (KeptColors), so a day color can be written the one way. The rules
// are the core's (core/enc/src/palette.rs), shared with the desktop and the chart styles.
//
// Dark mode: while the boat's palette is day, this device can show the app's
// own screens dark (`ui` is then "dark": dusk's dark backgrounds, brighter text). The chart stays
// in its day colors, and so does what's drawn to match it or over it:
//   tm(0xFF1D4ED8)   in the chart's colors (`palette`), as Theme.hex, ti and windColor are;
//   tt(0xFF1D4ED8)   an accent as text, an icon or a thin line on a card: turned light where the
//                    card is dark (kept, the dark blues were 2:1 there).
//
// Colors kept in a top-level `val` must be a getter (`val Ink get() = tc(...)`), so they're
// read again when the palette changes.
object Theme {
    /**
     * "day", "dusk" or "night": the setting display.palette (AppScreen sets it), the boat's. The
     * chart's colors.
     */
    var palette by mutableStateOf("day")

    /**
     * This device's choice, "phone" (as the phone's own dark mode), "light" or "dark"
     * (ChartPrefs keeps it), and whether the phone is in its dark mode (MainActivity).
     */
    var darkMode by mutableStateOf("phone")
    var phoneDark by mutableStateOf(false)

    /** The colors of the app's own screens: the palette, or "dark" for day in dark mode. */
    val ui: String
        get() = if (palette == "day" && (darkMode == "dark" || (darkMode == "phone" && phoneDark))) "dark" else palette

    private val cache = HashMap<Long, Int>()

    /** A day color (0xAARRGGBB) in `p`; `keep` for dark surfaces and accents. */
    fun argb(day: Int, keep: Boolean, p: String = palette): Int {
        if (p == "day") return day
        val key = (day.toLong() and 0xFFFFFFFFL) or (if (keep) 1L shl 32 else 0) or (p.hashCode().toLong() shl 33)
        return cache.getOrPut(key) {
            val rgb = paletteRgb((day and 0xFFFFFF).toUInt(), p, keep).toInt()
            (day and 0xFF000000.toInt()) or (rgb and 0xFFFFFF)
        }
    }

    /** "#rrggbb" in the palette (MapLibre's paint values). */
    fun hex(day: String, keep: Boolean = false, p: String = palette): String {
        if (p == "day" || !day.startsWith("#") || day.length != 7) return day
        val v = day.substring(1).toIntOrNull(16) ?: return day
        val out = argb(0xFF000000.toInt() or v, keep || (v in KeptColors), p) and 0xFFFFFF
        return "#%06x".format(out)
    }

    /** Every "#rrggbb" in a JSON text (a style's looks, an expression) in the palette. */
    fun hexes(json: String, p: String = palette, keep: Boolean = false): String =
        if (p == "day") json else HexColor.replace(json) { hex(it.value, keep, p) }

    private val HexColor = Regex("#[0-9a-fA-F]{6}(?![0-9a-fA-F])")
}

/**
 * Accents and dark surfaces: only dimmed by dusk and night, never turned light (the desktop's
 * Theme.keep): orange, route and accent blues, the status green, the rail, the current's blue,
 * the boat's red, the timeline's haze. Colors the desktop uses both ways aren't here: the alarm
 * reds (#b42318, #d92d20), the amber (#e0a100), the browns (#b45309, #b7791f) and the tide's
 * purples (#8a6bc4, #4a1d96) turn light by tc, readable as text on a dark card, and are written
 * tk() where they fill under white text or mark a status dot.
 */
private val KeptColors = setOf(
    0xEA580C, 0xF08A24, 0xF5A04A, 0xE0201B, 0xB3261E, 0x1D4ED8, 0x2563EB,
    0x2F9E44, 0x138A3D, 0x1D4F91, 0x1D2830, 0x34444F, 0xC9D3DB,
    0xC9A227, 0xF5C518, 0x7A5C00, 0x7A4A00, 0x3B82F6, 0xB03C95,
)

/** A day color in the palette; accents are kept (see KeptColors). */
fun tc(day: Long): Color {
    val d = day.toInt()
    return Color(Theme.argb(d, (d and 0xFFFFFF) in KeptColors, Theme.ui))
}

/** A day color as the chart's colors are: for what's drawn over the chart or to match it. */
fun tm(day: Long): Color = tcIn(day, Theme.palette)

/** An accent as text, an icon or a thin line on a card: turned light where the card is dark. */
fun tt(day: Long): Color = ttIn(day, Theme.ui)

/** The same in palette `p` (a dashboard's). */
fun ttIn(day: Long, p: String): Color = Color(Theme.argb(day.toInt(), false, p))

/**
 * A day color in palette `p` rather than the app's: a dashboard set to dark colors shows its
 * tiles in dusk's in the day (the desktop's Theme.at(day, palette, keep)).
 */
fun tcIn(day: Long, p: String, keep: Boolean = false): Color {
    val d = day.toInt()
    return Color(Theme.argb(d, keep || (d and 0xFFFFFF) in KeptColors, p))
}

/** A day color kept: a dark surface or an accent, only dimmed. */
fun tk(day: Long): Color = Color(Theme.argb(day.toInt(), true, Theme.ui))

/** For drawing on bitmaps (map icons): an Android color int in the chart's colors. */
internal fun ti(day: Int, keep: Boolean = (day and 0xFFFFFF) in KeptColors): Int = Theme.argb(day, keep)

/**
 * A switch in the palette: orange when on (as the desktop's), Material's grays when off, all
 * converted (Material's own colors don't follow the palette, so an off switch stayed light at night).
 */
@Composable
fun switchColors(): SwitchColors = SwitchDefaults.colors(
    checkedThumbColor = tk(0xFFFFFFFF), checkedTrackColor = tk(0xFFEA580C), checkedBorderColor = tk(0xFFEA580C),
    uncheckedThumbColor = tc(0xFF79747E), uncheckedTrackColor = tc(0xFFE6E0E9), uncheckedBorderColor = tc(0xFF79747E),
)

/**
 * Material's own colors in the app's, for what isn't given others (text boxes, sliders): their
 * text stayed black on a dark card. By day they're Material's.
 */
@Composable
fun appColors(): ColorScheme {
    val p = Theme.ui
    return remember(p) {
        val day = lightColorScheme()
        fun c(color: Color) = Color(Theme.argb(color.toArgb(), false, p))
        if (p == "day") day else day.copy(
            primary = c(day.primary), onPrimary = c(day.onPrimary),
            primaryContainer = c(day.primaryContainer), onPrimaryContainer = c(day.onPrimaryContainer),
            secondary = c(day.secondary), onSecondary = c(day.onSecondary),
            secondaryContainer = c(day.secondaryContainer), onSecondaryContainer = c(day.onSecondaryContainer),
            background = c(day.background), onBackground = c(day.onBackground),
            surface = c(day.surface), onSurface = c(day.onSurface),
            surfaceVariant = c(day.surfaceVariant), onSurfaceVariant = c(day.onSurfaceVariant),
            surfaceContainerLowest = c(day.surfaceContainerLowest), surfaceContainerLow = c(day.surfaceContainerLow),
            surfaceContainer = c(day.surfaceContainer), surfaceContainerHigh = c(day.surfaceContainerHigh),
            surfaceContainerHighest = c(day.surfaceContainerHighest),
            outline = c(day.outline), outlineVariant = c(day.outlineVariant),
            error = c(day.error), onError = c(day.onError),
        )
    }
}

/**
 * A wind band's color (WindBands, 0xRRGGBB) as the map shows it: kept, only dimmed at dusk and
 * night, for the legend, the tap card's swatch and the timeline, so they're never bright beside
 * the map's muted colors.
 */
fun windColor(rgb: Int): Color = Color(Theme.argb(0xFF000000.toInt() or rgb, true))
