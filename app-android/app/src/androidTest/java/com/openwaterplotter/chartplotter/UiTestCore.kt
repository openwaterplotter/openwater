// The core's setting defaults for the UI tests, read from a core of their own (as the unit tests'
// TestSettings): screens read settings through them (SettingValues.kt).

package com.openwaterplotter.chartplotter

internal object UiTestCore {
    private val loaded by lazy {
        SettingDefaults.load(uniffi.chartcore_uniffi.Core().settingsSchemaJson())
    }

    fun load() = loaded
}
