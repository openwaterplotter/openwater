package com.openwaterplotter.chartplotter

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import org.json.JSONObject

// A chart tile's setup: a picture of each part it can show, on or off, as in
// Layers (before, the desktop's one picture of a chart with a hide badge on each part). Under them,
// the layers: the Chart page's, or this chart's own (only then is there a Layers button to show).
// The wind is the tile's own: whether it has the wind's button, and whether it opens with the wind.
// All of it is how the chart is each time its dashboard opens; what's changed on the chart itself
// (its wind, its layers) isn't kept.

/**
 * `tile`: the chart tile as saved; `mainLayers`: the Chart page's (for a tile taking its own);
 * `onChange` changes the tile at once (a key and its value; null removes it).
 */
@Composable
internal fun ChartSetupSheet(tile: JSONObject, mainLayers: JSONObject, phone: Boolean, onChange: (String, Any?) -> Unit, onClose: () -> Unit) {
    val own = tile.optJSONObject("layers")
    val parts = buildList {
        add("route" to "Route")
        add("route_bar" to "Route progress")
        add("info_card" to "Info card")
        add("wind_button" to "Wind button")
        add("wind" to "Show wind")
        if (own != null) add("layers_button" to "Layers")
        add("zoom_buttons" to "Zoom")
        add("follow_buttons" to "Back to boat")
        add("mob_button" to "MOB button")
    }
    DashDrawer(onClose) {
        DrawerTitle("Chart", onClose = onClose)
        Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(bottom = 24.dp)) {
            val across = if (stacked()) 2 else 3
            for (row in parts.chunked(across)) Row(Modifier.fillMaxWidth().padding(horizontal = 10.dp)) {
                for ((key, name) in row) {
                    val on = tileShows(tile, key, phone)
                    PictureChoice(name, on, { onChange(key, !on) }, Modifier.weight(1f)) { ChartPartPicture(key, it) }
                }
                repeat(across - row.size) { Spacer(Modifier.weight(1f)) }
            }
            DrawerLine()
            SwitchLine("Same layers as the Chart page", own == null) { onChange("layers", if (own == null) JSONObject(mainLayers.toString()) else null) }
            // This chart's own, as a group: indented beside a line.
            if (own != null) Row(Modifier.padding(start = 16.dp)) {
                Box(Modifier.width(3.dp).heightIn(min = 168.dp).background(tc(0xFFC3CBD2), RoundedCornerShape(2.dp)))
                Column {
                    for ((k, name) in listOf("ais" to "Ships", "tides" to "Tides", "currents" to "Currents")) {
                        val on = own.optBoolean(k, k == "ais")
                        SwitchLine(name, on) { onChange("layers", JSONObject(own.toString()).put(k, !on)) }
                    }
                }
            }
        }
    }
}

@Composable
private fun SwitchLine(text: String, on: Boolean, onToggle: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().toggleable(on, role = Role.Switch) { onToggle() }.heightIn(min = 56.dp).padding(horizontal = 16.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(text, Modifier.weight(1f), style = MaterialTheme.typography.titleMedium, color = LookInk)
        Switch(checked = on, onCheckedChange = null, colors = switchColors())
    }
}
