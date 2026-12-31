package com.openwaterplotter.chartplotter

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Test
import java.time.ZoneId

/** Numbers and times as the user chose them (Units.kt), as the desktop writes them. */
class UnitsTest {
    init { TestSettings.load() }

    private fun units(vararg settings: Pair<String, String>, clock24: Boolean = true) =
        Units(JSONObject().apply { settings.forEach { (k, v) -> put(k, v) } }) { clock24 }

    @Test fun heights_in_tenths_of_metres_or_feet() {
        assertEquals("1.2 m", units().height(1.23))
        assertEquals("3.3 ft", units("units.depth" to "feet").height(1.0))
    }

    @Test fun limits_are_whole_metres_or_feet_by_five() {
        assertEquals("30 m", units().limitHeight(30.4))
        assertEquals("100 ft", units("units.depth" to "feet").limitHeight(30.0))
    }

    @Test fun distances_in_nautical_miles_or_with_the_speed_unit() {
        assertEquals("0.50 nm", units().distance(926.0))
        assertEquals("1.0 nm", units().distance(1852.0))
        assertEquals("10 nm", units().distance(18520.0))
        // Close by, in feet or metres, rounded.
        assertEquals("330 ft", units("units.speed" to "mph").distance(100.0))
        assertEquals("50 m", units("units.speed" to "kmh").distance(50.0))
        assertEquals("2.5 km", units("units.speed" to "kmh").distance(2500.0))
    }

    @Test fun speeds_and_their_steps() {
        assertEquals("10.0 kn", units().speed(10.0))
        assertEquals("18.5 km/h", units("units.speed" to "kmh").speed(10.0))
        // A step lands on a whole half knot.
        assertEquals(5.5, units().stepSpeed(5.2, 1), 1e-9)
        assertEquals(0.5, units().stepSpeed(0.5, -1), 1e-9)
    }

    @Test fun fuel_in_gallons_unless_liters() {
        assertEquals("2.6 gal", units().fuel(10.0))
        assertEquals("40 L", units("units.fuel" to "liters").fuel(40.0))
    }

    @Test fun air_pressure_has_its_own_unit() {
        fun shown(vararg s: Pair<String, String>) = DashUnits(JSONObject(s.toMap()))
            .shownAs("air_pressure", "environment.outside.pressure", 101_325.0).let { "${it.text} ${it.unit}" }
        assertEquals("29.92 inHg", shown())
        assertEquals("1013 hPa", shown("units.temperature" to "celsius"))
        assertEquals("1013 hPa", shown("units.pressure" to "hpa"))
        assertEquals("760 mmHg", shown("units.pressure" to "mmhg", "units.temperature" to "celsius"))
    }

    // Settings fills the button whose words are this symbol.
    @Test fun air_pressure_unit_in_use_is_named() {
        assertEquals("inHg", units().airPressureSymbol)
        assertEquals("hPa", units("units.temperature" to "celsius").airPressureSymbol)
        assertEquals("mmHg", units("units.pressure" to "mmhg").airPressureSymbol)
    }

    @Test fun bearings_wrap_at_360() {
        assertEquals("000° T", units().bearing(359.6))
        assertEquals("045° T", units().bearing(45.0))
    }

    @Test fun durations_and_offsets() {
        assertEquals("—", units().duration(null))
        assertEquals("2 min", units().duration(90.0))
        assertEquals("1 h 05", units().duration(3900.0))
        assertEquals("Now", units().offset(0.0))
        assertEquals("+2 h 15 min", units().offset(8100.0))
        assertEquals("−40 min", units().offset(-2400.0))
        assertEquals("+1 d 3 h", units().offset(97200.0))
        assertEquals("+20 s", units().offset(20.0))
    }

    @Test fun the_clock_follows_the_setting_then_the_device() {
        val utc = ZoneId.of("UTC")
        val afternoon = 13 * 3600.0 + 5 * 60
        assertEquals("13:05", units("units.time" to "24h", clock24 = false).clockIn(afternoon, utc))
        assertEquals("1:05 PM", units("units.time" to "12h", clock24 = true).clockIn(afternoon, utc))
        assertEquals("13:05", units(clock24 = true).clockIn(afternoon, utc))
        assertEquals("1:05 PM", units(clock24 = false).clockIn(afternoon, utc))
    }
}
