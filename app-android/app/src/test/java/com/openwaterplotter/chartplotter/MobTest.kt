package com.openwaterplotter.chartplotter

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.maplibre.android.geometry.LatLng

/** Crew overboard's words, and where the map shows the boat and the mark (Mob.kt; FR-NAV-010). */
class MobTest {
    init { TestSettings.load() }

    private val metres = Units(JSONObject()) { true }
    private val feet = Units(JSONObject().put("units.depth", "feet")) { true }
    private val since = 1_766_700_000.0

    private fun mob() = JSONObject().put("lat", 47.68).put("lon", -122.42).put("since", since).put("elapsed_s", 42)
        .put("position_age_s", JSONObject.NULL).put("distance_m", 59.2).put("bearing_deg", 200.0).put("sounding", false)

    @Test fun the_time_since() {
        assertEquals("0:00", mobElapsed(null as Double?))
        assertEquals("0:42", mobElapsed(42.9))
        assertEquals("59:59", mobElapsed(3599.0))
        assertEquals("1:02:05", mobElapsed(3725.0))
        assertEquals("0:42", mobElapsed(mob()))
    }

    @Test fun the_distance_is_in_meters_or_feet_close_by_and_miles_from_there() {
        assertEquals("59 m", mobDistance(59.2, metres))
        assertEquals("194 ft", mobDistance(59.2, feet))
        assertEquals("1.0 nm", mobDistance(1852.0, metres))
        assertEquals("—", mobDistance(null, metres))
    }

    @Test fun where_it_was_says_how_sure_that_is() {
        val at = metres.clock(since)
        assertEquals("Went overboard here, $at", mobPlaceWords(mob(), metres))
        assertEquals("Went overboard near here, $at (position 45 s old)", mobPlaceWords(mob().put("position_age_s", 45.2), metres))
        assertEquals("Went overboard near here, $at (position 5 min old)", mobPlaceWords(mob().put("position_age_s", 300.0), metres))
        val nowhere = mob().put("lat", JSONObject.NULL).put("lon", JSONObject.NULL)
        assertNull(mobAt(nowhere))
        assertEquals("Went overboard at $at. There was no position to mark.", mobPlaceWords(nowhere, metres))
    }

    @Test fun the_line_on_the_other_pages() {
        assertEquals("Crew overboard 0:42 · 59\u00a0m,\u00a0200°\u00a0T", mobAwayWords(mob(), metres))
        val lost = mob().put("distance_m", JSONObject.NULL).put("bearing_deg", JSONObject.NULL)
        assertEquals("Crew overboard 0:42", mobAwayWords(lost, metres))
    }

    @Test fun its_alarm_counts_down_only_while_it_sounds() {
        assertNull(mobQuietIn(null))
        assertNull(mobQuietIn(mob().put("quiet_in_s", JSONObject.NULL)))
        val quiet = mobQuietIn(mob().put("sounding", true).put("quiet_in_s", 7).put("sound_s", 10))!!
        assertEquals(7, quiet.seconds)
        assertEquals(0.3f, quiet.from, 1e-6f)
        assertEquals(0.4f, quiet.to, 1e-6f)
        assertEquals(1f, quiet.copy(seconds = 1).to, 1e-6f)
    }

    @Test fun the_notification_says_it_before_any_other_alarm_and_the_app_shows_its_own_panel() {
        val alarm = JSONObject().put("sounding", true).put("test", true).put("mob", mob().put("sounding", true))
        assertEquals("mob" to "Crew overboard", alarmNotice(alarm, null, null, metres, live = false))
        assertEquals("test", alarmNotice(alarm, null, null, metres, live = true)?.first)
        val ahead = JSONObject().put("sounding", true).put("warning", "Rock ahead, 0.2 nm")
        assertEquals("mob", alarmNotice(alarm, null, null, metres, live = false, ahead = ahead)?.first)
        alarm.getJSONObject("mob").put("sounding", false)
        assertEquals("ahead" to "Rock ahead, 0.2 nm", alarmNotice(alarm, null, null, metres, live = false, ahead = ahead))
        assertEquals("test", alarmNotice(alarm, null, null, metres, live = false, ahead = ahead.put("sounding", false))?.first)
        assertEquals("test", alarmNotice(alarm, null, null, metres, live = false)?.first)
    }

    @Test fun both_fit_with_a_quarter_to_spare() {
        // 0.02° of longitude apart, west to east: at zoom z that's 0.02 / 360 * 512 * 2^z dp.
        val view = mobView(LatLng(47.68, -122.42), LatLng(47.68, -122.40), 0.0, 300f, 400f)
        assertEquals(225.0, 0.02 / 360 * 512 * Math.pow(2.0, view.zoom), 0.01)
        assertEquals(47.68, view.middle.latitude, 1e-9)
        assertEquals(-122.41, view.middle.longitude, 1e-9)
        // Course up, turned a quarter: they're one above the other, with more room.
        val turned = mobView(LatLng(47.68, -122.42), LatLng(47.68, -122.40), 90.0, 300f, 400f)
        assertEquals(300.0, 0.02 / 360 * 512 * Math.pow(2.0, turned.zoom), 0.01)
    }

    @Test fun the_view_is_no_closer_than_a_position_is_good_for_and_goes_the_short_way_round() {
        val at = LatLng(47.68, -122.42)
        assertEquals(16.5, mobView(at, at, 30.0, 300f, 400f).zoom, 0.0)
        val across = mobView(LatLng(-17.0, -179.99), LatLng(-17.0, 179.99), 0.0, 300f, 400f)
        assertEquals(180.0, across.middle.longitude, 1e-9)
        assertTrue(across.zoom > 10)
    }
}
