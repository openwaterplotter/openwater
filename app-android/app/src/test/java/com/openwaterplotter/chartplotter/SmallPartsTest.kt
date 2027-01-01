package com.openwaterplotter.chartplotter

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** Small pure functions of the Chart page, the speed strip and the GPS service. */
class SmallPartsTest {
    @Test fun a_strip_place_takes_a_figure_by_swapping_appending_or_clearing() {
        assertEquals(listOf("c", "b", "a"), stripPut(listOf("a", "b", "c"), 0, "c"))
        assertEquals(listOf("a", "x"), stripPut(listOf("a", "b"), 1, "x"))
        assertEquals(listOf("a", "b", "c"), stripPut(listOf("a", "b"), 5, "c"))
        assertEquals(listOf("b", "c", "a"), stripPut(listOf("a", "b", "c"), 3, "a"))
        assertEquals(listOf("a", "c"), stripPut(listOf("a", "b", "c"), 1, null))
        assertEquals(listOf("a"), stripPut(listOf("a"), 3, null))
    }

    @Test fun a_zoom_just_under_a_whole_one_is_taken_just_over_it() {
        assertEquals(13.0001, notJustUnder(12.9975), 1e-9)
        assertEquals(13.0001, notJustUnder(12.99), 1e-9)
        assertEquals(13.0, notJustUnder(13.0), 1e-9)
        assertEquals(12.5, notJustUnder(12.5), 1e-9)
    }

    @Test fun following_goes_to_the_boat_at_zoom_13_the_first_time_then_keeps_the_maps_zoom() {
        assertEquals(FirstBoatZoom, followZoom(6.0, centred = false), 1e-9)
        assertEquals(FirstBoatZoom, followZoom(12.0, centred = false), 1e-9)
        assertEquals(6.0, followZoom(6.0, centred = true), 1e-9)
        assertEquals(13.0001, followZoom(12.9975, centred = true), 1e-9)
    }

    @Test fun all_the_winds_plain_chart_changes_is_put_back() {
        val plain = JSONObject(PlainLooks)
        val chart = JSONObject(ChartLooks)
        // These the depths' looks put back (enc::style, for the units and the safety depth).
        for (layer in plain.keys().asSequence().filter { it !in setOf("depare", "under", "streams") }) {
            for (part in plain.getJSONObject(layer).keys()) {
                val changed = plain.getJSONObject(layer).getJSONObject(part).keys().asSequence().toSet()
                assertEquals(layer, changed, chart.getJSONObject(layer).getJSONObject(part).keys().asSequence().toSet())
            }
        }
    }

    @Test fun a_small_move_of_the_map_asks_again_which_depths_it_shows() {
        // A GPS fix's step while following the boat: not yet.
        assertFalse(viewMoved(0.005f, -0.005f, 0.0, 0.0))
        assertFalse(viewMoved(0f, 0f, 0.01, 0.5))
        // A twentieth of the screen, any way: depths have come over the edge.
        assertTrue(viewMoved(0.05f, 0f, 0.0, 0.0))
        assertTrue(viewMoved(-0.05f, 0f, 0.0, 0.0))
        assertTrue(viewMoved(0f, 0.05f, 0.0, 0.0))
        assertTrue(viewMoved(0f, 0f, -0.05, 0.0))
        assertTrue(viewMoved(0f, 0f, 0.0, 2.0))
        // Across north, the short way round.
        assertFalse(viewMoved(0f, 0f, 0.0, 359.5))
        assertTrue(viewMoved(0f, 0f, 0.0, -358.0))
    }

    @Test fun a_chart_is_called_enlarged_when_the_core_says_how_much() {
        assertEquals("Chart enlarged 4×", enlargedWords(JSONObject("""{"times": 4, "opacity": 0}""")))
        assertEquals(null, enlargedWords(JSONObject("""{"times": null, "opacity": 0}""")))
        assertEquals(null, enlargedWords(null))
    }

    @Test fun nmea_checksums() {
        val rmc = "\$GPRMC,123519,A,4807.038,N,01131.000,E,022.4,084.4,230394,003.1,W*6A"
        assertTrue(nmeaChecksumOk(rmc))
        assertTrue(nmeaChecksumOk(rmc.replace("*6A", "*6a")))
        assertFalse(nmeaChecksumOk(rmc.replace("4807", "4808")))
        assertFalse(nmeaChecksumOk(rmc.substringBefore('*')))
        assertFalse(nmeaChecksumOk("\$*"))
        assertFalse(nmeaChecksumOk(rmc.drop(1)))
    }

    @Test fun the_phones_fix_as_rmc_and_gga() {
        // 2026-12-11 03:07:09 UTC, Shilshole, 5 knots on 270.
        val time = java.time.Instant.parse("2026-12-11T03:07:09Z").toEpochMilli()
        val (rmc, gga) = gpsSentences(time, 47.6806, -122.4072, 5 * 0.514444, 270.0, 12.0)
        assertEquals("\$GPRMC,030709.00,A,4740.8360,N,12224.4320,W,5.0,270.0,111226,,,A", rmc.substringBefore('*'))
        assertEquals("\$GPGGA,030709.00,4740.8360,N,12224.4320,W,1,,,12.0,M,,M,,", gga.substringBefore('*'))
        assertTrue(nmeaChecksumOk(rmc))
        assertTrue(nmeaChecksumOk(gga))
    }

    @Test fun no_speed_or_course_and_the_far_hemispheres() {
        val (rmc, _) = gpsSentences(0, -33.8568, 151.2153, null, null, 0.0)
        assertEquals("\$GPRMC,000000.00,A,3351.4080,S,15112.9180,E,,,010170,,,A", rmc.substringBefore('*'))
    }

    @Test fun minutes_that_round_up_carry_into_the_degree() {
        val (rmc, _) = gpsSentences(0, 47.99999999, -122.99999999, null, null, 0.0)
        assertEquals("\$GPRMC,000000.00,A,4800.0000,N,12300.0000,W,,,010170,,,A", rmc.substringBefore('*'))
    }
}
