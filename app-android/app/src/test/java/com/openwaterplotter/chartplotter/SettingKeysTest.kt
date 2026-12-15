package com.openwaterplotter.chartplotter

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/** The core's registry, as the app loads it (CoreHolder): once for all the tests. */
internal object TestSettings {
    val schema: String by lazy {
        uniffi.chartcore_uniffi.Core().settingsSchemaJson().also { SettingDefaults.load(it) }
    }

    fun load() { schema }
}

/** Settings read or written by key (SettingValues.kt): each key is one the core has, with its default. */
class SettingKeysTest {
    @Test fun every_setting_read_is_in_the_registry() {
        val schema = JSONObject(TestSettings.schema).getJSONArray("settings")
        val known = (0 until schema.length()).map { schema.getJSONObject(it).getString("key") }.toSet()
        val read = Regex("""\.setting(?:Text|Number|On|Array|Object)?\("([^"]+)"\)""")
        val src = File(System.getProperty("app.sources") ?: "src/main/java/com/openwaterplotter/chartplotter")
        // Written too: set("key", ...) and settings_set's put("key", "...").
        val write = Regex("""(?:\bset\(|\.put\("key", )"([a-z_]+\.[a-z_.]+)"""")
        val used = src.listFiles { f -> f.extension == "kt" }!!.flatMap { f ->
            val text = f.readText()
            (read.findAll(text) + write.findAll(text)).map { it.groupValues[1] to f.name }
        }
        assertTrue("no settings read: wrong folder?", used.size > 20)
        val unknown = used.filter { it.first !in known }
        assertTrue("not in core/settings/src/registry.rs: $unknown", unknown.isEmpty())
    }

    @Test fun defaults_answer_until_the_core_says() {
        TestSettings.load()
        val none = JSONObject()
        assertEquals("metres", none.settingText("units.depth"))
        assertEquals(926.0, none.settingNumber("alarms.ships_distance"), 0.0)
        assertTrue(none.settingOn("map.ais"))
        val set = JSONObject().put("units.depth", "feet").put("map.ais", false)
        assertEquals("feet", set.settingText("units.depth"))
        assertEquals(false, set.settingOn("map.ais"))
        assertEquals("", none.settingText("no.such_key"))
    }
}
