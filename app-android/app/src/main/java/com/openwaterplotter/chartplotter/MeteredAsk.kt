package com.openwaterplotter.chartplotter

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import org.json.JSONObject

// Charts and weather on mobile data, or another connection with a data limit (Android's
// "metered"): one setting, off at first (Settings, Connections). Off, what
// downloads by itself waits for Wi-Fi, and what's asked for is asked about here. The core
// refuses it otherwise (metered.rs).

/** The commands that download. */
internal val Downloads = setOf("charts_get", "charts_update_all", "charts_refresh", "weather_download")

/**
 * The wind turned on, or its sheet opened: when (SystemClock.elapsedRealtime), and the download
 * its chart would ask for.
 */
internal class WindUse(val at: Long, val download: () -> JSONObject?)

/**
 * How long "Not now" holds for the wind's question; a download asked for is always asked about.
 */
internal const val WindAskAgainMs = 3_600_000L

/** What's to be downloaded, and how much. `chartBytes`: the charts' size, where it's known. */
internal fun meteredWords(cmd: String, weather: JSONObject, chartBytes: Long, units: Units): String = when (cmd) {
    "weather_download" -> (weather.opt("shown_made_unix") as? Number).let { made ->
        if (made == null) "There's no wind forecast here yet. Getting it uses a few MB."
        else "The wind forecast here is from ${units.pastTime(made.toDouble())}. A newer one uses a few MB."
    }
    "charts_refresh" -> "The list of charts is about 10 MB."
    "charts_get" -> if (chartBytes > 0) "These charts are ${maxOf(1L, Math.round(chartBytes / 1e6))} MB." else "Charts can be large."
    else -> "Chart updates can be large."
}

/**
 * The question: this time, always (the setting), or not now. (Three buttons, one under the other:
 * they fit with large text.)
 */
@Composable
internal fun MeteredDialog(words: String, onOnce: () -> Unit, onAlways: () -> Unit, onNo: () -> Unit) {
    Dialog(onDismissRequest = onNo) {
        Surface(shape = RoundedCornerShape(28.dp), color = LookCard, modifier = Modifier.widthIn(max = 420.dp)) {
            Column(
                Modifier.verticalScroll(rememberScrollState()).padding(24.dp), verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Text("Use mobile data?", style = MaterialTheme.typography.headlineSmall, color = LookInk)
                Text(words, style = MaterialTheme.typography.bodyLarge, color = LookInk)
                Text(
                    "Always is for charts and weather. Change it in Settings, Connections.",
                    style = MaterialTheme.typography.bodyMedium, color = LookSoft,
                )
                DrawerButton("Just this time", ButtonLook.Main, onOnce, Modifier.fillMaxWidth(), fill = true)
                DrawerButton("Always", ButtonLook.Tonal, onAlways, Modifier.fillMaxWidth(), fill = true)
                DrawerButton("Not now", ButtonLook.Plain, onNo, Modifier.fillMaxWidth(), fill = true)
            }
        }
    }
}
