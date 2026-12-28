package com.openwaterplotter.chartplotter

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.unit.dp
import org.json.JSONObject

// Who gave a value (FR-DAT-015, the core's `origin`): the line saying so in the setups and the
// list of values, and the mark in the corner of a tile whose value was worked out, as the
// desktop's SourceLine.qml, SourceIcon.qml and DashLayout.js.

/** The true wind to show, the core's choice (wind.rs): over the water, else over the ground. */
internal class TrueWind(val angle: JSONObject?, val speed: JSONObject?) {
    val ground get() = listOfNotNull(angle, speed).any { it.optString("path").endsWith("Ground") }
}

internal fun trueWind(values: Map<String, JSONObject>): TrueWind {
    fun of(kind: String) = values.values.firstOrNull { it.optBoolean("true_wind") && it.optString("kind") == kind }
    return TrueWind(of("angle"), of("speed"))
}

/**
 * The values a tile shows whose maker its mark tells: a wind tile's own wind, not the other one
 * beside it.
 */
internal fun markedValues(t: JSONObject, values: Map<String, JSONObject>): List<JSONObject?> = when (t.optString("type")) {
    "number", "percent" -> listOf(values[t.optString("path")])
    "direction" -> listOf(values[t.optString("path")], values[t.optString("also")])
    "wind" -> {
        val real = trueWind(values).let { listOf(it.angle, it.speed) }
        val apparent = listOf(values["environment.wind.angleApparent"], values["environment.wind.speedApparent"])
        val source = t.optString("source")
        if (t.optString("shape") == "compass" || source == "both") apparent + real else if (source == "true") real else apparent
    }
    else -> emptyList()
}

/**
 * Who worked them out: "openwater", "signalk", or "" where they're from the instruments, or there
 * are none to show.
 */
internal fun markOf(values: List<JSONObject?>): String {
    val by = values.filter { it != null && !it.isNull("value") }.map { it!!.optString("origin") }
    return listOf("openwater", "signalk").firstOrNull { it in by } ?: ""
}

/** Room (dp) a tile keeps free at the right of its bottom line, for the mark in its corner. */
internal val LocalMarkRoom = compositionLocalOf { 0f }

/** Where a drawing goes in its tile: its scale, and its top left corner. */
internal data class ArtPlace(val k: Float, val x: Float, val y: Float)

/**
 * The place of a drawing of `size` in a w x h area: as large as fits, centered. The area's bottom
 * right corner may have the mark in it, `room` square: a drawing with one of its `ends` (the right
 * and bottom of its texts) there is fitted beside the mark or above it, whichever leaves it larger.
 */
internal fun artPlace(size: Pair<Float, Float>, ends: List<Pair<Float, Float>>, w: Float, h: Float, room: Float): ArtPlace {
    fun into(aw: Float, ah: Float): ArtPlace {
        val k = minOf(aw / size.first, ah / size.second)
        return ArtPlace(k, (aw - size.first * k) / 2, (ah - size.second * k) / 2)
    }
    val at = into(w, h)
    if (room <= 0f || ends.none { (right, bottom) -> at.x + right * at.k > w - room && at.y + bottom * at.k > h - room }) return at
    val above = into(w, h - room)
    val beside = into(w - room, h)
    return if (above.k >= beside.k) above else beside
}

internal fun sourceIcon(origin: String): ImageVector = when (origin) {
    "openwater" -> AppIcons.Calculator
    "signalk" -> AppIcons.Server
    "device" -> AppIcons.Screen
    else -> AppIcons.Instrument
}

/**
 * Who gives a value, in a line under its name: "Calculated by OpenWater from apparent wind and
 * GPS speed" (`full`; else without from what). `about`: before it, where several are listed.
 * `named`: with Signal K's own name for the source. Nothing for a value that isn't there.
 */
@Composable
internal fun SourceLine(value: JSONObject?, about: String = "", full: Boolean = true, named: Boolean = false, modifier: Modifier = Modifier) {
    val text = value?.optString("origin_text")?.takeIf { it.isNotEmpty() } ?: return
    val how = value.optString("origin_how").takeIf { full && it.isNotEmpty() }?.let { " $it" } ?: ""
    val name = value.optString("origin_name").takeIf { named && it.isNotEmpty() }?.let { " ($it)" } ?: ""
    Row(modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.Top) {
        androidx.compose.foundation.layout.Box(Modifier.padding(top = 1.dp)) { RowIcon(sourceIcon(value.optString("origin")), LookSoft, 18.dp) }
        Text((if (about.isEmpty()) "" else "$about: ") + text + how + name, style = MaterialTheme.typography.bodyMedium, color = LookSoft)
    }
}
