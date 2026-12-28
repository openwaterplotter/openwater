// UI tests (on a device or the emulator, `connectedAndroidTest`) of what the Chart page's drawer
// shows: the alarms at its top and the boat's card.

package com.openwaterplotter.chartplotter

import androidx.compose.foundation.layout.Column
import androidx.compose.material3.MaterialTheme
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class ChartCardsTest {
    @get:Rule val rule = createComposeRule()

    private val pressed = mutableListOf<String>()

    @Before fun defaults() = UiTestCore.load()

    @Test fun an_alarm_shows_its_words_and_silences() {
        rule.setContent {
            MaterialTheme {
                AlarmPanel("Ship close: TEST SHIP", ahead = null, onSilence = { pressed += "silence" },
                    onAheadAck = { pressed += "ack" }, onAheadShow = null, onAlarmShow = { pressed += "show" })
            }
        }
        rule.onNodeWithText("Ship close: TEST SHIP").assertExists()
        rule.onNodeWithText("Show").performClick()
        rule.onNodeWithText("Silence").performClick()
        assertEquals(listOf("show", "silence"), pressed)
    }

    @Test fun danger_ahead_once_quiet_is_acknowledged_with_ok() {
        val ahead = JSONObject("""{"active":true,"alert":true,"warning":"Shallow water ahead","sounding":false,"can_ack":true}""")
        rule.setContent {
            MaterialTheme {
                AlarmPanel(null, ahead, onSilence = { pressed += "silence" }, onAheadAck = { pressed += "ack" },
                    onAheadShow = null, onAlarmShow = null)
            }
        }
        rule.onNodeWithText("Shallow water ahead").assertExists()
        rule.onNodeWithText("Silence").assertDoesNotExist()
        rule.onNodeWithText("OK").performClick()
        assertEquals(listOf("ack"), pressed)
    }

    @Test fun a_less_detailed_chart_offers_the_better_one_where_there_is_one() {
        rule.setContent {
            MaterialTheme {
                Column {
                    AheadChartsRow("Dangers ahead: less detailed chart here") { pressed += "download" }
                    AheadChartsRow("Dangers ahead: no chart here", onDownload = null)
                }
            }
        }
        rule.onNodeWithText("Dangers ahead: no chart here").assertExists()
        // One button: the row with nothing to download has none.
        rule.onNodeWithText("Download").performClick()
        assertEquals(listOf("download"), pressed)
    }

    private val boat = BoatState(
        lat = 47.62, lon = -122.40, stale = false, sog = 6.0, orientationDeg = 90.0, orientationSource = "cog",
        source = "NMEA 0183", weakFix = false, moving = true, signal = "good", satellites = 8,
    )

    @Test fun the_boat_card_says_speed_and_course_in_the_users_units() {
        val units = Units(JSONObject().put("units.speed", "kmh"), { true })
        rule.setContent {
            MaterialTheme {
                BoatBox(boat, units, recording = false, onRecord = { pressed += "record" }, onDropMarker = { pressed += "marker" })
            }
        }
        rule.onNodeWithText("Speed " + units.speed(6.0) + ", course " + units.bearing(90.0)).assertExists()
        rule.onNodeWithText("Position from NMEA 0183").assertExists()
        rule.onNodeWithText("Marker").performClick()
        rule.onNodeWithText("Record track").performClick()
        assertEquals(listOf("marker", "record"), pressed)
    }

    @Test fun a_lost_position_says_so_and_offers_nothing() {
        rule.setContent {
            MaterialTheme {
                BoatBox(boat.copy(stale = true), Units(JSONObject(), { true }), recording = false, onRecord = {}, onDropMarker = {})
            }
        }
        rule.onNodeWithText("Position lost: this is the last one known.").assertExists()
        rule.onNodeWithText("Marker").assertDoesNotExist()
        rule.onNodeWithText("Record track").assertDoesNotExist()
    }
}
