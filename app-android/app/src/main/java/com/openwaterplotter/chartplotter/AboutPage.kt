package com.openwaterplotter.chartplotter

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.delay
import org.json.JSONObject
import java.util.Locale

// Settings → About (the desktop's): the version and charts, the website and the privacy policy,
// the open-source notices, and what to send with a bug report: copied or saved to a file.

private val Ink get() = tc(0xFF141A21)
private val Soft get() = tc(0xFF5B6670)
private val Dark get() = tc(0xFF1E2A33)

@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun AboutSection(state: JSONObject, settings: JSONObject, mapLine: String?, send: (JSONObject) -> Unit) {
    val context = LocalContext.current
    var licenses by remember { mutableStateOf(false) }
    if (licenses) LicensesScreen { licenses = false }
    val version = runCatching { context.packageManager.getPackageInfo(context.packageName, 0).versionName }.getOrNull() ?: "?"
    val charts = state.optJSONObject("charts") ?: JSONObject()
    Column(
        Modifier.fillMaxWidth().background(tc(0xFFFFFFFF), RoundedCornerShape(10.dp)).padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Text("OpenWater Chartplotter", fontSize = 18.sp, fontWeight = FontWeight.Bold, color = Ink)
        Text("Version $version (Android)", fontSize = 15.sp, color = Ink)
        Text(
            "Charts: ${charts.optInt("installed_count")} on this device, " +
                "%.0f MB".format(Locale.US, charts.optDouble("installed_size", 0.0) / 1e6),
            fontSize = 15.sp, color = Ink,
        )
        Text(
            "Not a certified navigation system. Don't rely on it as your only means of navigation, and keep a lookout.",
            fontSize = 14.sp, color = Soft,
        )
        FlowRow(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            BarButton("Open-source software", null, Dark, { licenses = true })
            // (Opens the website.)
            BarButton("Privacy policy", null, Dark, { openPrivacyPolicy(context) })
        }
    }
    // How to reach us. The address is written out, as the desktop's: a boat's screen may have no
    // browser.
    Column(
        Modifier.fillMaxWidth().background(tc(0xFFFFFFFF), RoundedCornerShape(10.dp)).padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Text("Website and contact", fontSize = 18.sp, fontWeight = FontWeight.Bold, color = Ink)
        Text("News, help and ways to get in touch: openwaterplotter.com", fontSize = 14.sp, color = Soft)
        BarButton("Open openwaterplotter.com", null, Dark, {
            runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse("https://openwaterplotter.com"))) }
        })
    }
    val code = runCatching { context.packageManager.getPackageInfo(context.packageName, 0).longVersionCode }.getOrNull()
    BugReport(state, "$version (${code ?: "?"}, ${context.packageName})", mapLine, send)
}

/**
 * For bug reports: which build, what device, how hard it's working, what's installed and
 * connected. The core samples the device only while this is shown (`diagnostics`).
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun BugReport(state: JSONObject, version: String, mapLine: String?, send: (JSONObject) -> Unit) {
    val context = LocalContext.current
    DisposableEffect(Unit) {
        send(JSONObject().put("cmd", "diagnostics").put("on", true))
        onDispose { send(JSONObject().put("cmd", "diagnostics").put("on", false)) }
    }
    val config = LocalConfiguration.current
    val density = LocalDensity.current.density
    val rows = diagnosticRows(state, version, mapLine, "${config.screenWidthDp} × ${config.screenHeightDp} dp, scale " + "%.2f".format(Locale.US, density) +
        ", text " + "%.2f".format(Locale.US, config.fontScale))
    // The settings as the core reports them: pasted into a public issue, so no Wi-Fi
    // names, hosts, tokens or positions.
    fun report() = "OpenWater Chartplotter diagnostics\n" + rows.joinToString("\n") { "${it.first}: ${it.second}" } +
        "\nSettings: " + runCatching { CoreHolder.get(context).settingsReportJson() }.getOrDefault("{}") + "\n"
    var copied by remember { mutableStateOf(false) }
    LaunchedEffect(copied) { if (copied) { delay(2000); copied = false } }
    var saved by remember { mutableStateOf<String?>(null) }
    val saver = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("text/plain")) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        saved = runCatching {
            context.contentResolver.openOutputStream(uri)?.use { it.write(report().toByteArray()) }
            "Saved."
        }.getOrElse { "Couldn't save it." }
    }
    Column(
        Modifier.fillMaxWidth().background(tc(0xFFFFFFFF), RoundedCornerShape(10.dp)).padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Text("For bug reports", fontSize = 18.sp, fontWeight = FontWeight.Bold, color = Ink)
        for ((label, value) in rows) Row {
            Text(label, Modifier.width(120.dp), fontSize = 14.sp, color = Soft)
            Text(value, Modifier.weight(1f), fontSize = 14.sp, color = Ink)
        }
        FlowRow(Modifier.padding(top = 6.dp), horizontalArrangement = Arrangement.spacedBy(10.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            BarButton(if (copied) "Copied" else "Copy", null, Dark, {
                val clip = context.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
                clip?.setPrimaryClip(ClipData.newPlainText("OpenWater diagnostics", report()))
                copied = true
            })
            BarButton("Save to a file", null, Dark, { saved = null; saver.launch("openwater-diagnostics.txt") })
        }
        saved?.let { Text(it, fontSize = 14.sp, color = Soft) }
    }
}

/** [label, value] rows (the desktop's), a value not known (yet) left out. */
private fun diagnosticRows(state: JSONObject, version: String, mapLine: String?, screen: String): List<Pair<String, String>> {
    val rows = mutableListOf<Pair<String, String>>()
    fun add(label: String, value: String?) { if (!value.isNullOrEmpty()) rows += label to value }
    fun mb(v: Double?) = when {
        v == null || !v.isFinite() -> null
        v >= 1024 -> "%.1f GB".format(Locale.US, v / 1024)
        else -> "${Math.round(v)} MB"
    }
    fun num(o: JSONObject, k: String): Double? = if (o.isNull(k)) null else o.optDouble(k).takeIf { it.isFinite() }
    val sys = state.optJSONObject("system") ?: JSONObject()
    add("Version", version)
    add("Device", "${Build.MANUFACTURER} ${Build.MODEL}")
    add("System", "Android ${Build.VERSION.RELEASE} (API ${Build.VERSION.SDK_INT}), ${Build.SUPPORTED_ABIS.firstOrNull() ?: "?"}")
    add("Screen", screen)
    if (sys.has("cpus")) {
        add("CPU", "this app ${Math.round(num(sys, "cpu_app") ?: 0.0)} %, whole device ${Math.round(num(sys, "cpu_all") ?: 0.0)} % (${sys.optInt("cpus")} cores)")
        add("Temperature", num(sys, "temperature_c")?.let { "${Math.round(it)} °C" } ?: "Not available")
        add("Memory", "this app ${mb(num(sys, "memory_app_mb")) ?: "?"}, device ${mb(num(sys, "memory_used_mb"))} of ${mb(num(sys, "memory_total_mb"))} in use")
        add("Free space", mb(num(sys, "disk_free_mb")))
        val s = sys.optLong("running_s")
        add("Running for", if (s >= 3600) "${s / 3600} h ${s % 3600 / 60} min" else if (s >= 60) "${s / 60} min ${s % 60} s" else "$s s")
    } else add("CPU", "Measuring…")
    add("Map", mapLine)
    val c = state.optJSONObject("charts") ?: JSONObject()
    add(
        "Charts",
        (c.optString("chartset").takeIf { it.isNotEmpty() && !c.isNull("chartset") } ?: "none") +
            (if (sys.has("chart_format")) " (this app makes ${sys.optInt("chart_format")})" else "") +
            "; ${c.optInt("installed_count")} charts, ${mb(c.optDouble("installed_size", 0.0) / 1048576)}",
    )
    add("Tide data", sys.optString("tide_data").takeIf { it.isNotEmpty() && !sys.isNull("tide_data") }?.let { "NOAA, downloaded $it" })
    val pos = state.optJSONObject("vessel")?.optJSONObject("position")
    add(
        "Position",
        if (pos == null) "none"
        else "from " + (state.optString("position_source").takeIf { it.isNotEmpty() && !state.isNull("position_source") } ?: "?") +
            (if (pos.optBoolean("stale")) ", stale" else ""),
    )
    add("Connections", state.optJSONArray("connections").objects().joinToString("; ") { x ->
        x.optString("label") + ": " + x.optString("status") +
            (if (x.optString("status") == "receiving") " ${Math.round(x.optDouble("rate", 0.0))}/s" else "")
    }.ifEmpty { "none" })
    return rows
}
