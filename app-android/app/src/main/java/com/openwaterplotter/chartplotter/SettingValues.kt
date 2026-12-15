package com.openwaterplotter.chartplotter

import org.json.JSONObject

// Reading a setting. The core's state (settings.values) has every key with its default filled in;
// the defaults here, from the core's registry (core/settings/src/registry.rs), only answer before
// the first state arrives. No read site repeats a default, so a default changed in the core is
// changed here too. Every key read is checked against the registry by SettingKeysTest.

/** Each setting's default, by key, as the core's registry gives it (settingsSchemaJson). */
internal object SettingDefaults {
    @Volatile
    private var all = JSONObject()
    @Volatile
    private var ranges = emptyMap<String, ClosedFloatingPointRange<Double>>()

    /** From the core's `settings_schema_json`: `{"settings": [{"key": ..., "default": ...}, ...]}`. */
    fun load(schemaJson: String) {
        val loaded = JSONObject()
        val limits = mutableMapOf<String, ClosedFloatingPointRange<Double>>()
        runCatching {
            val list = JSONObject(schemaJson).getJSONArray("settings")
            for (i in 0 until list.length()) {
                val d = list.optJSONObject(i) ?: continue
                if (d.has("key") && d.has("default")) loaded.put(d.getString("key"), d.get("default"))
                val kind = d.optJSONObject("kind")
                if (kind?.optString("type") == "number") limits[d.getString("key")] = kind.getDouble("min")..kind.getDouble("max")
            }
        }.onFailure { android.util.Log.w("OpenWater", "settings registry unreadable: $it") }
        all = loaded
        ranges = limits
    }

    fun of(key: String): Any? = all.opt(key)

    /** A number setting's limits, in the registry's unit; any number before the registry is read. */
    fun range(key: String): ClosedFloatingPointRange<Double> = ranges[key] ?: -Double.MAX_VALUE..Double.MAX_VALUE
}

/** `key` from these settings (the core's values), else its default. */
internal fun JSONObject.setting(key: String): Any? = if (has(key) && !isNull(key)) opt(key) else SettingDefaults.of(key)

/** A text or choice setting; "" if it isn't one. */
internal fun JSONObject.settingText(key: String): String = setting(key) as? String ?: ""

/** A list setting (dashboards.list); null if it isn't one. */
internal fun JSONObject.settingArray(key: String): org.json.JSONArray? = setting(key) as? org.json.JSONArray

/** An object setting (dashboards.offsets); null if it isn't one. */
internal fun JSONObject.settingObject(key: String): JSONObject? = setting(key) as? JSONObject

/** A number setting, in the registry's unit (metres, knots, ...); NaN if it isn't one. */
internal fun JSONObject.settingNumber(key: String): Double = (setting(key) as? Number)?.toDouble() ?: Double.NaN

/** An on/off setting; off if it isn't one. */
internal fun JSONObject.settingOn(key: String): Boolean = setting(key) as? Boolean ?: false
