// UI tests (on a device or the emulator, `connectedAndroidTest`) of a boat connection's card in
// Settings → Connections: a typed edit is kept only with Save or Enter, Cancel keeps what's saved,
// and Remove is apart from both.

package com.openwaterplotter.chartplotter

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.width
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performImeAction
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.test.performTextReplacement
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class ConnectionCardTest {
    @get:Rule val rule = createComposeRule()

    private val sent = mutableListOf<JSONObject>()
    private var closed = 0
    private var cardWidth by mutableStateOf(360.dp)
    private var textScale by mutableFloatStateOf(1f)

    @Before fun showOpenCard() {
        UiTestCore.load()
        val entry = JSONObject("""{"type":"nmea0183_tcp","id":"c1","host":"192.168.1.10","port":10110,"name":"","on":true}""")
        rule.setContent {
            MaterialTheme {
                CompositionLocalProvider(LocalDensity provides Density(LocalDensity.current.density, textScale)) {
                    Box(Modifier.width(cardWidth).testTag("card")) {
                        ConnectionCard(
                            entry, st = null, editable = true, open = true, onOpen = {}, send = { sent += it },
                            onClosed = { closed++ }, grip = false, onGrip = {},
                        )
                    }
                }
            }
        }
    }

    private fun port() = rule.onNode(hasSetTextAction() and hasText("Port"))

    @Test fun save_sends_what_was_typed() {
        port().performTextReplacement("2000")
        rule.onNodeWithText("Save").performClick()
        assertEquals(1, sent.size)
        val set = sent[0]
        assertEquals("connection_set", set.getString("cmd"))
        assertEquals("c1", set.getString("id"))
        assertEquals(2000, set.getInt("port"))
        assertEquals("192.168.1.10", set.getString("host"))
        assertEquals(1, closed)
    }

    @Test fun enter_saves() {
        port().performTextReplacement("2000")
        port().performImeAction()
        assertEquals(listOf("connection_set"), sent.map { it.getString("cmd") })
        assertEquals(2000, sent[0].getInt("port"))
    }

    @Test fun cancel_keeps_what_is_saved() {
        port().performTextReplacement("2000")
        rule.onNodeWithText("Cancel").performClick()
        assertTrue(sent.isEmpty())
        assertEquals(1, closed)
    }

    @Test fun no_port_no_save() {
        port().performTextReplacement("")
        rule.onNodeWithText("Save").performClick()
        assertTrue(sent.isEmpty())
        assertEquals(0, closed)
    }

    @Test fun remove_removes() {
        rule.onNodeWithText("Remove").performClick()
        assertEquals(listOf("connection_remove"), sent.map { it.getString("cmd") })
        assertEquals(1, closed)
    }

    @Test fun each_buttons_word_stays_on_one_line() {
        for (scale in listOf(1f, 1.3f, 2f)) for (width in 240..420 step 10) {
            cardWidth = width.dp
            textScale = scale
            rule.waitForIdle()
            val case = "$width dp wide, text at $scale"
            for (word in listOf("Save", "Cancel", "Remove")) assertEquals("lines of $word, $case", 1, lines(word))
            val (save, cancel, remove) = listOf("Save", "Cancel", "Remove").map { rule.onNodeWithText(it).fetchSemanticsNode().boundsInRoot }
            assertFalse("Remove over Save or Cancel, $case", remove.overlaps(save) || remove.overlaps(cancel))
            // The card's height comes from its children's intrinsic heights, not what they measure.
            val under = rule.onNodeWithTag("card").fetchSemanticsNode().boundsInRoot.bottom - maxOf(cancel.bottom, remove.bottom)
            assertTrue("$under px under the buttons, $case", under <= with(rule.density) { 16.dp.toPx() })
        }
    }

    /** How many lines a button's word takes; 0 if the button isn't laid out. */
    private fun lines(word: String): Int {
        val laidOut = mutableListOf<TextLayoutResult>()
        rule.onNodeWithText(word, useUnmergedTree = true).performSemanticsAction(SemanticsActions.GetTextLayoutResult) { it(laidOut) }
        return laidOut.singleOrNull()?.lineCount ?: 0
    }
}
