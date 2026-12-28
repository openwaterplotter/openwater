package com.openwaterplotter.chartplotter

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.addPathNodes
import androidx.compose.ui.unit.dp

// The app's icons as line drawings on a 24-unit grid, as the desktop's (the rail, the map
// buttons), drawn in the colour they're given (Icon's tint). No icon library: a few paths.
object AppIcons {
    private fun icon(name: String, vararg paths: String): ImageVector =
        ImageVector.Builder(name, 24.dp, 24.dp, 24f, 24f).apply {
            for (d in paths) {
                addPath(
                    pathData = addPathNodes(d),
                    fill = null,
                    stroke = SolidColor(Color.Black),
                    strokeLineWidth = 2f,
                    strokeLineCap = StrokeCap.Round,
                    strokeLineJoin = StrokeJoin.Round,
                )
            }
        }.build()

    // A circle as a path: two half arcs.
    private fun circle(cx: Float, cy: Float, r: Float) =
        "M${cx - r},${cy}a$r,$r 0 1,0 ${2 * r},0a$r,$r 0 1,0 ${-2 * r},0"

    val Dashboard = icon("Dashboard", "M4 17a8 8 0 1 1 16 0", "M12 17l4-5")
    val Chart = icon("Chart", "M3 6l6-2 6 2 6-2v14l-6 2-6-2-6 2z", "M9 4v14M15 6v14")
    val Storage = icon("Storage", "M4 4h16a1 1 0 0 1 1 1v3a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1z", "M5 9v11h14V9M10 13h4")
    val Settings = icon("Settings", "M4 7h10M18 7h2M4 17h4M12 17h8", circle(16f, 7f, 2f), circle(10f, 17f, 2f))
    val Next = icon("Next", "M9 5l7 7-7 7")
    val AlignLeft = icon("AlignLeft", "M4 6h16M4 12h9M4 18h13")
    val AlignCenter = icon("AlignCenter", "M4 6h16M8 12h8M6 18h12")
    val AlignRight = icon("AlignRight", "M4 6h16M11 12h9M7 18h13")
    val Pin = icon("Pin", "M12 21c5-6 7-9 7-12a7 7 0 1 0-14 0c0 3 2 6 7 12z", circle(12f, 9f, 2.5f))
    val Wifi = icon("Wifi", "M3 9.5a13 13 0 0 1 18 0M6 13a8.5 8.5 0 0 1 12 0M9 16.5a4.5 4.5 0 0 1 6 0M12 20v0.01")
    val Close = icon("Close", "M6 6l12 12M18 6L6 18")
    val Back = icon("Back", "M15 5l-7 7 7 7")
    val ZoomIn = icon("ZoomIn", "M12 5v14M5 12h14")
    val ZoomOut = icon("ZoomOut", "M5 12h14")
    val Boat = icon("Boat", circle(12f, 12f, 6f), "M12 2v5M12 17v5M2 12h5M17 12h5")
    // Who gave a value (SourceMark.kt): an instrument's dial, a server's two units, a calculator,
    // this device's screen.
    val Instrument = icon("Instrument", circle(12f, 12f, 9f), "M12 12l4-4")
    val Server = icon("Server", "M4 4h16a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1z", "M4 13h16a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1v-5a1 1 0 0 1 1-1z", "M7 7.5h.01M7 16.5h.01")
    val Calculator = icon("Calculator", "M6 2h12a1 1 0 0 1 1 1v18a1 1 0 0 1-1 1H6a1 1 0 0 1-1-1V3a1 1 0 0 1 1-1z", "M9 7h6M9 12.5h.01M12 12.5h.01M15 12.5h.01M9 17h.01M12 17h.01M15 17h.01")
    val Screen = icon("Screen", "M4 4h16a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1z", "M9 20h6")
    // Two sheets, one on the other (the desktop's Layers button).
    val Layers = icon("Layers", "M12 9l9 5-9 5-9-5z", "M12 4l9 5-9 5-9-5z")
    // A clock (the timeline), its hands at ten past.
    val Time = icon("Time", circle(12f, 12f, 9f), "M12 7v5h5")
    // Course up (the desktop's): the boat's arrow pointing up, its course dashed ahead of the bow.
    val CourseUp = icon("CourseUp", "M12 9l5 12-5-3-5 3z", "M12 2v2M12 6v1")
    // North up: an N under an arrow pointing up.
    val NorthUp = icon("NorthUp", "M8 21V12l8 9v-9", "M12 2l3 5H9z")
    // A route's end (the drawer's route), messages, and what the messages are about.
    val Flag = icon("Flag", "M6 21V4", "M6 5h12l-3 4 3 4H6")
    val Bell = icon("Bell", "M6 16V11a6 6 0 0 1 12 0v5l2 2H4z", "M10 21h4")
    val Tide = icon("Tide", "M3 15c2 0 2-1.5 4.5-1.5S10 15 12 15s2-1.5 4.5-1.5S19 15 21 15", "M3 20c2 0 2-1.5 4.5-1.5S10 20 12 20s2-1.5 4.5-1.5S19 20 21 20", "M12 10V3M9 6l3-3 3 3")
    val Wind = icon("Wind", "M3 9h11a3 3 0 1 0-3-3", "M3 14h15a3 3 0 1 1-3 3")
    val Info = icon("Info", circle(12f, 12f, 9f), "M12 11v5M12 8v0.01")
    val Warn = icon("Warn", "M12 3l10 18H2z", "M12 10v5M12 18v0.01")
    val Up = icon("Up", "M5 15l7-7 7 7")
    val Down = icon("Down", "M5 9l7 7 7-7")
    val Check = icon("Check", "M5 12l5 5 9-10")
    // A dashboard's edit tools.
    val Edit = icon("Edit", "M4 20l1-5L16 4l4 4L9 19z", "M13 7l4 4")
    val Trash = icon("Trash", "M4 7h16M9 7V4h6v3", "M6 7l1 13h10l1-13M10 11v5M14 11v5")
    val Style = icon("Style", "M12 3a9 9 0 1 0 0 18c1.5 0 2-1 1.5-2c-0.7-1.5 0.2-3 2-3H18a3 3 0 0 0 3-3c0-5.5-4-10-9-10z", "M7.5 12v0.01M10 7.5v0.01M15 7.5v0.01")
    val More = icon("More", "M12 5v0.01M12 12v0.01M12 19v0.01")
    val Hide = icon("Hide", "M3 3l18 18", "M10 6a9 9 0 0 1 11 6a12 12 0 0 1-2.5 3.5M6.5 7.5A12 12 0 0 0 3 12a9.5 9.5 0 0 0 13 5")
}
