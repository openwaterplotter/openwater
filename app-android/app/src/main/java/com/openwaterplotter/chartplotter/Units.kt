package com.openwaterplotter.chartplotter

import android.content.Context
import android.text.format.DateFormat
import org.json.JSONObject
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.temporal.ChronoUnit
import java.util.Locale
import uniffi.chartcore_uniffi.UnitChoice
import uniffi.chartcore_uniffi.settingStep
import uniffi.chartcore_uniffi.settingText
import uniffi.chartcore_uniffi.unitLine
import uniffi.chartcore_uniffi.unitText

/**
 * Numbers and times written as the user chose (the core's settings "units.*"): numbers by the
 * core, times of day here, as the desktop writes them (Main.qml clockText). Values stay in metres and unix
 * seconds; only what's shown changes. `deviceClock24`: whether the device shows a 24-hour clock
 * (asked only when the setting is "device"; a function so tests need no Android).
 */
class Units(private val values: JSONObject, private val deviceClock24: () -> Boolean) {
    constructor(values: JSONObject, context: Context) : this(values, { DateFormat.is24HourFormat(context) })

    private val speed = values.settingText("units.speed")
    private val time = values.settingText("units.time")

    /**
     * The unit settings as the core takes them: the core writes every number, one copy for both
     * apps (chartcore::text). Times of day stay here, with the device's clock.
     */
    internal val choice = choiceOf(values)
    private fun text(what: String, value: Double) = unitText(choice, what, value)

    /** Tide heights in tenths, as tide tables give them; in feet where depths are in fathoms. */
    fun height(metres: Double): String = text("tide_height", metres)

    /** A ship's length or width, whole, in the unit heights are shown in. */
    fun wholeHeight(metres: Double): String = text("whole_height", metres)

    /**
     * Depths in metres (else feet or fathoms; heights then in feet), and metres to the unit
     * heights are shown in.
     */
    internal val depthMetres = values.settingText("units.depth") == "metres"
    internal val heightFactor = unitLine(choice, "height").factor

    /** The boat's own measures (safety depth, mast): metres to a tenth, else whole feet. */
    fun boat(metres: Double): String = text("boat", metres)

    /** A limit set in round numbers, as the anchor's: whole metres, or feet by 5. */
    fun limitHeight(metres: Double): String = text("limit_height", metres)

    /** A distance on the water: nautical miles, or miles or km with mph or km/h. */
    fun distance(m: Double): String = text("distance", m)

    /** Speeds: knots, km/h or mph (the core keeps knots). */
    private val speedLine = unitLine(choice, "knots")
    internal val speedSymbol = speedLine.symbol
    internal val airPressureSymbol = unitLine(choice, "air_pressure").symbol
    /**
     * The wind's colors: a band for each 5 knots, or 5 mph, or 10 km/h (the desktop's
     * windBandStep), and that step in knots.
     */
    internal val windBandStep = if (speed == "kmh") 10 else 5
    internal val windBandKn get() = windBandStep / speedLine.factor
    fun speed(knots: Double): String = text("speed", knots)

    /** Fuel (the core keeps litres): gallons are US gallons. */
    fun fuel(litres: Double): String = text("fuel", litres)
    fun fuelRate(litresPerHour: Double): String = text("fuel_rate", litresPerHour)

    /**
     * A number setting's value with its schema unit ("m", "kn", "L/h", "%", "min"), as Settings
     * shows it.
     */
    fun setting(key: String, unit: String, value: Double): String = settingText(choice, key, unit, value)

    /**
     * One −/+ step of a number setting, in the shown unit, landing on a whole step there; others
     * by `plainStep`. Not kept within the setting's limits.
     */
    fun step(key: String, unit: String, value: Double, direction: Int, plainStep: Double = 1.0): Double =
        settingStep(choice, key, unit, value, direction.toDouble(), plainStep)

    /** One −/+ step of the planning speed or fuel burn. */
    fun stepSpeed(knots: Double, direction: Int): Double = step("", "kn", knots, direction).coerceIn(0.5, 60.0)
    fun stepFuel(litresPerHour: Double, direction: Int): Double = step("", "L/h", litresPerHour, direction).coerceIn(0.0, 500.0)

    fun bearing(deg: Double): String = text("bearing", deg)

    /** How long: minutes, or hours and minutes. */
    fun duration(s: Double?): String = text("duration", s ?: Double.NaN)

    /** An arrival `s` seconds from now, as `dayAndTime`. */
    fun clockIn(s: Double): String = dayAndTime(System.currentTimeMillis() / 1000.0 + s)

    private val clock12 = when (time) {
        "12h" -> true
        "24h" -> false
        else -> !deviceClock24()
    }

    /** A clock time: "14:30" or "2:30 PM". */
    fun clock(unix: Double): String = clockIn(unix, ZoneId.systemDefault())

    /** A clock time in a time zone (the sun's times in the boat's). */
    fun clockIn(unix: Double, zone: ZoneId): String = Instant.ofEpochSecond(unix.toLong()).atZone(zone)
        .format(DateTimeFormatter.ofPattern(if (clock12) "h:mm a" else "HH:mm", Locale.US))

    /** An hour mark on the timeline: "14:00" or "2 PM". */
    fun hourMark(unix: Double): String = Instant.ofEpochSecond(unix.toLong()).atZone(ZoneId.systemDefault())
        .format(DateTimeFormatter.ofPattern(if (clock12) "h a" else "HH:00", Locale.US))

    /** How far from now: "+2 h 15 min", "−40 min", "+1 d 3 h", "Now". */
    fun offset(seconds: Double): String {
        if (seconds == 0.0) return "Now"
        val m = Math.round(kotlin.math.abs(seconds) / 60)
        val h = m / 60
        val d = h / 24
        val parts = when {
            d > 0 -> "$d d ${h % 24} h"
            h > 0 -> "$h h ${m % 60} min"
            m > 0 -> "$m min"
            else -> "${Math.round(kotlin.math.abs(seconds))} s"
        }
        return (if (seconds > 0) "+" else "−") + parts
    }

    /** A time gone by, as the desktop's pastTime: just the clock today, else with the date. */
    fun pastTime(unix: Double): String {
        val zone = ZoneId.systemDefault()
        val at = Instant.ofEpochSecond(unix.toLong()).atZone(zone)
        val clock = at.format(DateTimeFormatter.ofPattern(if (clock12) "h:mm a" else "HH:mm", Locale.US))
        return if (at.toLocalDate() == LocalDate.now(zone)) clock
            else at.format(DateTimeFormatter.ofPattern("MMM d", Locale.US)) + " " + clock
    }

    /** A time ahead: the clock today, with the weekday this week, else with the date. */
    fun dayAndTime(unix: Double): String {
        val zone = ZoneId.systemDefault()
        val at = Instant.ofEpochSecond(unix.toLong()).atZone(zone)
        val days = ChronoUnit.DAYS.between(LocalDate.now(zone), at.toLocalDate())
        val clock = at.format(DateTimeFormatter.ofPattern(if (clock12) "h:mm a" else "HH:mm", Locale.US))
        return when {
            days == 0L -> clock
            days in -6..6 -> at.format(DateTimeFormatter.ofPattern("EEE", Locale.US)) + " " + clock
            else -> at.format(DateTimeFormatter.ofPattern("MMM d", Locale.US)) + " " + clock
        }
    }

    companion object {
        /** The unit settings from the settings' values (missing ones: the core's defaults). */
        fun choiceOf(values: JSONObject) = UnitChoice(
            values.settingText("units.depth"), values.settingText("units.speed"),
            values.settingText("units.fuel"), values.settingText("units.temperature"),
            values.settingText("units.pressure"))
    }
}
