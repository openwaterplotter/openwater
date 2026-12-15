package com.openwaterplotter.chartplotter

import android.content.Context
import uniffi.chartcore_uniffi.Core

// The one core for the whole app (ADR-0002): started by whichever comes first, the screen or the
// service, and kept while the service runs, so boat data keeps coming in with the screen off.
// Never closed: once the service stops (nothing needs it in the background), the core stays in
// the process, so the app opens again at once with its connections and data. Android freezes a
// cached app's threads (the app freezer) and ends the process when it needs the memory; nothing
// that must keep running depends on that, as those reasons keep the service, and its wake lock, on.
object CoreHolder {
    @Volatile
    private var core: Core? = null

    fun get(context: Context): Core = core ?: synchronized(this) {
        // First: boat connections only go where this puts them.
        uniffi.chartcore_uniffi.setBoatNetwork(BoatLan)
        core ?: Core().also { c ->
            val app = context.applicationContext
            SettingDefaults.load(c.settingsSchemaJson())
            FirstRun.decide(app)
            sendToCore(
                c,
                org.json.JSONObject().put("cmd", "settings_open")
                    .put("path", java.io.File(app.filesDir, "settings.db").absolutePath),
            )
            // The chart manager's folder (as the desktop's <app data>/charts): the chart set the
            // map shows, and the compiled cells the tap card reads (explain_at).
            app.getExternalFilesDir(null)?.let { files ->
                sendToCore(
                    c,
                    org.json.JSONObject().put("cmd", "charts_open")
                        .put("dir", java.io.File(files, "charts").absolutePath),
                )
            }
            core = c
        }
    }
}

/**
 * Sends a command to the core: every command goes through here. A failure (bad JSON, or the core
 * stopped: chartcore-uniffi's CoreException) is logged, never thrown at the screen.
 */
internal fun sendToCore(core: Core, o: org.json.JSONObject) {
    runCatching { core.command(o.toString()) }
        .onFailure { android.util.Log.w("OpenWater", "${o.optString("cmd")} failed: $it") }
}
