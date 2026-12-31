package com.openwaterplotter.chartplotter

import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Positions typed and written on the dashboard (Dash.kt), a needle's bands, and the speed strip's
 * figures (StripCard.kt), on the cases the desktop's tst_dashlayout.qml checks.
 */
class DashPartsTest {
    init { TestSettings.load() }

    @Test fun positions_in_degrees_and_minutes() {
        assertEquals("47°40.912′ N", coordText(47.681867, true))
        assertEquals("122°24.601′ W", coordText(-122.410017, false))
        assertEquals("005°30.000′ W", coordText(-5.5, false))
        assertEquals("33°54.000′ S", coordText(-33.9, true))
        // Minutes that round up to 60 carry into the degree.
        assertEquals("60°00.000′ N", coordText(59.99999999, true))
        assertEquals("--", coordText(Double.NaN, true))
    }

    @Test fun positions_typed_the_usual_ways() {
        val near = { a: Double, b: Double -> kotlin.math.abs(a - b) < 1e-9 }
        assertTrue(near(parseCoord("47 41.107 N", true), 47 + 41.107 / 60))
        assertTrue(near(parseCoord("47°41.107′ N", true), 47 + 41.107 / 60))
        assertTrue(near(parseCoord("N 47 41.107", true), 47 + 41.107 / 60))
        assertTrue(near(parseCoord("47 41 06.4 n", true), 47 + 41.0 / 60 + 6.4 / 3600))
        assertTrue(near(parseCoord("122°30.049'W", false), -(122 + 30.049 / 60)))
        assertTrue(near(parseCoord("-122.5", false), -122.5))
        assertTrue(near(parseCoord("47.6851", true), 47.6851))
        assertTrue(near(parseCoord("47 41,107 N", true), 47 + 41.107 / 60))
        // What the position tile writes reads back, to its 1/1000 of a minute.
        assertEquals(-122.410017, parseCoord(coordText(-122.410017, false), false), 1e-5)
        for (bad in listOf("", "abc", "47 N 3", "47 41 E", "S 47 N", "-47 S", "47 60 N", "95", "47.5 30")) {
            assertTrue(bad, parseCoord(bad, true).isNaN())
        }
        assertTrue(parseCoord("181 W", false).isNaN())
        assertTrue(parseCoord("47 N", false).isNaN())
    }

    @Test fun time_zones_found_by_city_or_region() {
        assertTrue("Europe/Paris" in Zones.matching("paris"))
        assertTrue("America/New_York" in Zones.matching(" New York "))
        assertTrue(Zones.matching("pacific").contains("Pacific/Auckland"))
        assertEquals(Zones.all, Zones.matching(""))
        assertTrue(Zones.matching("nowhere at all").isEmpty())
        // Places only: a fixed offset's sign reads the wrong way round ("Etc/GMT+5" is UTC−5).
        assertTrue(Zones.all.none { it.startsWith("Etc/") || '/' !in it })
        assertEquals("Port of Spain", zoneCity("America/Port_of_Spain"))
    }

    /** As the core sends it (averages.rs), for the seconds the tiles ask for. */
    @Test fun a_value_averaged_for_its_tile() {
        val v = JSONObject("""{"kind":"speed","value":7.2,"stale":true,"low":1,"high":9,"averages":{"5":6.1,"30":0}}""")
        assertEquals(6.1, averaged(v, 5)!!.getDouble("value"), 0.0)
        assertEquals(0.0, averaged(v, 30)!!.getDouble("value"), 0.0)
        // The rest is the value's own.
        assertTrue(averaged(v, 5)!!.getBoolean("stale"))
        assertEquals(9.0, averaged(v, 5)!!.getDouble("high"), 0.0)
        assertEquals(7.2, v.getDouble("value"), 0.0)
        // Not averaged, or no average yet: the value itself.
        assertEquals(v, averaged(v, 0))
        assertEquals(v, averaged(v, 10))
        assertNull(averaged(null, 5))
    }

    /** As the core sends them (wind.rs): the pair marked is the one to show. */
    private fun wind(ground: Boolean, origin: String): Map<String, JSONObject> {
        fun v(path: String, kind: String, chosen: Boolean, by: String) = "environment.wind.$path" to
            JSONObject().put("path", "environment.wind.$path").put("kind", kind).put("value", 1).put("true_wind", chosen).put("origin", by)
        return mapOf(
            v("angleApparent", "angle", false, "instruments"), v("speedApparent", "speed", false, "instruments"),
            v("angleTrueWater", "angle", !ground, origin), v("speedTrue", "speed", !ground, origin),
            v("angleTrueGround", "angle", ground, origin), v("speedOverGround", "speed", ground, origin),
        )
    }

    @Test fun the_true_wind_is_the_cores_choice() {
        val water = trueWind(wind(false, "instruments"))
        assertEquals("environment.wind.angleTrueWater", water.angle?.optString("path"))
        assertEquals(false, water.ground)
        val ground = trueWind(wind(true, "instruments"))
        assertEquals("environment.wind.speedOverGround", ground.speed?.optString("path"))
        assertTrue(ground.ground)
        assertNull(trueWind(emptyMap()).speed)
        assertEquals(false, trueWind(emptyMap()).ground)
    }

    @Test fun a_tile_is_marked_only_for_what_was_worked_out() {
        fun mark(values: Map<String, JSONObject>, tile: String) = markOf(markedValues(JSONObject(tile), values))
        for (by in listOf("openwater", "signalk")) {
            val v = wind(false, by)
            assertEquals(by, mark(v, """{"type":"wind","source":"true"}"""))
            assertEquals(by, mark(v, """{"type":"wind","source":"both"}"""))
            assertEquals(by, mark(v, """{"type":"wind","shape":"compass"}"""))
            // The other wind, small beside the tile's own, isn't what the mark is about.
            assertEquals("", mark(v, """{"type":"wind","source":"apparent"}"""))
            assertEquals(by, mark(v, """{"type":"number","path":"environment.wind.speedTrue"}"""))
            assertEquals("", mark(v, """{"type":"number","path":"environment.wind.speedApparent"}"""))
        }
        assertEquals("", mark(wind(false, "instruments"), """{"type":"wind","source":"true"}"""))
        // Nothing to show, nothing to mark: not sent, or empty.
        assertEquals("", mark(emptyMap(), """{"type":"number","path":"environment.wind.speedTrue"}"""))
        assertEquals("", markOf(listOf(JSONObject().put("value", JSONObject.NULL).put("origin", "openwater"))))
    }

    @Test fun a_drawing_keeps_clear_of_the_mark_in_its_corner() {
        val room = 24f
        // The boat look's, with its speeds in that corner.
        val size = 260f to 270f
        val ends = listOf(244f to 256f, 190f to 267f)
        for (w in 80..600 step 20) for (h in 60..400 step 20) {
            val at = artPlace(size, ends, w.toFloat(), h.toFloat(), room)
            for ((right, bottom) in ends) {
                assertTrue("$w x $h", at.x + right * at.k <= w - room + 0.01f || at.y + bottom * at.k <= h - room + 0.01f)
            }
            assertTrue(at.x + size.first * at.k <= w + 0.01f && at.y + size.second * at.k <= h + 0.01f)
        }
        // Clear of it already, or no mark: as large as fits, in the middle.
        val square = 100f to 100f
        assertEquals(ArtPlace(1f, 100f, 0f), artPlace(square, listOf(90f to 90f), 300f, 100f, room))
        assertEquals(ArtPlace(1f, 0f, 0f), artPlace(square, listOf(90f to 90f), 100f, 100f, 0f))
    }

    @Test fun a_tile_averages_over_seconds_the_core_knows() {
        assertEquals(0, JSONObject("{}").averageSeconds())
        assertEquals(10, JSONObject("""{"average":10}""").averageSeconds())
        assertEquals(0, JSONObject("""{"average":7}""").averageSeconds())
    }

    @Test fun a_needles_bands_there_and_back() {
        val bands = listOf(Band("red", 0.0, 11.8), Band("yellow", 11.8, 12.2), Band("green", 12.2, 14.8))
        assertEquals(bands, bandsOf(bandsJson(bands)))
        // A band without a color is green; none at all is no bands.
        assertEquals(listOf(Band("green", 1.0, 2.0)), bandsOf(JSONArray("""[{"lo":1,"hi":2}]""")))
        assertEquals(emptyList<Band>(), bandsOf(null))
    }

    private val units = Units(JSONObject()) { true }
    private val figures = StripFigures(speed = "5.2 kn", course = "Course" to "270°", depth = Shown("12.3", "m"), wind = null)
    private fun route(json: String) = RouteInfo(JSONObject(json))

    @Test fun the_strips_boat_figures_keep_their_place_without_a_value() {
        assertEquals("5.2 kn", stripText("speed", null, units, figures))
        assertEquals("270°", stripText("course", null, units, figures))
        assertEquals("12.3 m", stripText("depth", null, units, figures))
        assertEquals("—", stripText("wind", null, units, figures))
        assertEquals("—", stripText("speed", null, units, StripFigures(null, null, null, null)))
        assertNull(stripText("no such figure", null, units, figures))
    }

    @Test fun the_routes_figures_only_while_following() {
        val idle = route("""{"following":false,"next":1,"remaining_m":1852}""")
        for (id in listOf("next_distance", "next_time", "next_vmg", "end_distance", "end_arrival")) {
            assertNull(id, stripText(id, idle, units, figures))
            assertNull(id, stripText(id, null, units, figures))
        }
        val going = route("""{"following":true,"next":1,"remaining_m":3704,"to_next":{"distance_m":1852},"vmg_knots":4.5}""")
        assertEquals("1.0 nm", stripText("next_distance", going, units, figures))
        assertEquals("4.5 kn", stripText("next_vmg", going, units, figures))
        assertEquals("2.0 nm", stripText("end_distance", going, units, figures))
        // Following, but no arrival known yet (stopped): a dash, still in its place.
        assertEquals("—", stripText("end_arrival", going, units, figures))
    }

    @Test fun the_strip_holds_three_or_five() {
        assertEquals(3, stripDefaults(false).size)
        assertEquals(stripMost(true), stripDefaults(true).size)
        assertTrue(stripDefaults(true).containsAll(stripDefaults(false)))
    }
}
