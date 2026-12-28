package com.openwaterplotter.chartplotter

import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/**
 * The alarm card's words and the notification's kind (Alerts.kt; FR-DAT-010, FR-NAV-011,
 * FR-NAV-012): the anchor first, then the closest ship, then the test and the timer.
 */
class AlertsTest {
    init { TestSettings.load() }

    private val metres = Units(JSONObject()) { true }
    private val feet = Units(JSONObject().put("units.depth", "feet")) { true }

    private fun sounding() = JSONObject().put("sounding", true)
    private fun anchor(alarm: String) =
        sounding().put("anchor", JSONObject().put("alarm", alarm).put("distance_m", 42.4).put("radius_m", 30.0))
    private fun ferry(mmsi: Long, cpa: Double) = JSONObject().put("mmsi", mmsi).put("name", "TEST FERRY")
        .put("distance_m", 1852.0).put("bearing_deg", 90.0).put("cpa_m", cpa).put("tcpa_s", 240.0)

    @Test fun nothing_sounding_says_nothing() {
        assertNull(alarmNotice(null, null, null, metres, live = true))
        assertNull(alarmNotice(JSONObject().put("sounding", false).put("test", true), null, null, metres, live = true))
    }

    @Test fun a_dragging_anchor_says_how_far_live_and_the_limit_otherwise() {
        assertEquals("anchor:dragging" to "Anchor dragging: 42 m from the anchor",
            alarmNotice(anchor("dragging"), null, null, metres, live = true))
        assertEquals("anchor:dragging" to "Anchor dragging: beyond the 30 m limit",
            alarmNotice(anchor("dragging"), null, null, metres, live = false))
        assertEquals("anchor:dragging" to "Anchor dragging: beyond the 100 ft limit",
            alarmNotice(anchor("dragging"), null, null, feet, live = false))
        assertEquals("anchor:no_position" to "Anchor alarm: no position, the anchor isn't being watched",
            alarmNotice(anchor("no_position"), null, null, metres, live = true))
    }

    @Test fun a_less_detailed_chart_is_said_with_and_without_a_warning() {
        fun ahead(detail: String?) = JSONObject().put("active", true)
            .put("charts", detail?.let { JSONObject().put("detail", it) } ?: JSONObject.NULL)
        assertNull(aheadChartsWords(ahead(null)))
        assertEquals("Dangers ahead: less detailed chart here", aheadChartsWords(ahead("less")))
        assertEquals("Dangers ahead: no chart here", aheadChartsWords(ahead("none")))
        // With a warning it's on the red card, not in the drawer too.
        val rock = ahead("less").put("alert", true).put("warning", "Rock ahead")
        assertNull(aheadChartsWords(rock))
        assertEquals("Less detailed chart here: there may be more", aheadLess(rock))
        assertNull(aheadLess(ahead(null)))
        // Not looking: nothing to say.
        assertNull(aheadChartsWords(ahead("less").put("active", false)))
    }

    @Test fun a_silenced_anchor_gives_way_to_what_else_sounds() {
        val alarm = anchor("dragging").put("test", true)
        alarm.getJSONObject("anchor").put("silenced", true)
        assertEquals("test" to "Test alarm: this is how an alarm sounds", alarmNotice(alarm, null, null, metres, live = true))
    }

    @Test fun the_closest_ship_is_named_with_its_kind_from_its_number() {
        val alarm = sounding().put("ships", JSONArray().put(123L))
        val ships = JSONArray().put(ferry(123L, 555.6))
        assertEquals("ship:123" to "TEST FERRY will pass 0.30 nm away in 4 min",
            alarmNotice(alarm, ships, null, metres, live = true))
        assertEquals("TEST FERRY will pass 0.30 nm away in 4 min", alarmWords(alarm, ships, null, metres))
    }

    @Test fun a_ship_close_enough_is_a_collision_course_and_others_are_counted() {
        val alarm = sounding().put("ships", JSONArray().put(456L).put(123L))
        val cargo = JSONObject().put("mmsi", 456L).put("kind", "Cargo").put("cpa_m", 50.0).put("tcpa_s", 240.0)
        val ships = JSONArray().put(ferry(123L, 555.6)).put(cargo)
        assertEquals("ship:456" to "A cargo is on a collision course, 4 min away (and 1 more)",
            alarmNotice(alarm, ships, null, metres, live = true))
    }

    @Test fun a_finished_timer_sounds_until_silenced() {
        val done = JSONObject().put("done", true)
        assertEquals("timer" to "Timer: time's up", alarmNotice(sounding(), null, done, metres, live = true))
        assertNull(alarmNotice(sounding(), null, done.put("silenced", true), metres, live = true))
    }
}
