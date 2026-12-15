package com.openwaterplotter.chartplotter

import org.json.JSONArray
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * The dashboard's grid and tile places (Dash.kt, docs/10 §10.12), as the desktop's
 * app-desktop/tests/tst_dashlayout.qml checks its DashLayout.js.
 */
class DashLayoutTest {
    @Test fun the_grid_is_whole_cells_that_fill_the_page() {
        // The Pi's 7in screen: about 5.2 px a millimetre.
        val g = DashLayout.grid(712f, 480f, 5.2f)
        assertEquals(13, g.cols)
        assertEquals(9, g.rows)
        assertEquals(712f, g.cellW * g.cols, 0.01f)
        assertEquals(480f, g.cellH * g.rows, 0.01f)
        val tiny = DashLayout.grid(5f, 5f, 5f)
        assertEquals(1, tiny.cols)
        assertEquals(1, tiny.rows)
    }

    // The rules are the core's (chartcore dash.rs, tested there): these check the calls to it.
    @Test fun a_tile_fits_only_on_free_cells_inside_the_grid() {
        val tiles = listOf(Cells("a", 0, 0, 2, 2))
        assertFalse(DashLayout.free(tiles, 4, 2, 1, 0, 2, 2))
        assertTrue(DashLayout.free(tiles, 4, 2, 1, 0, 2, 2, ignore = "a"))
        assertFalse(DashLayout.free(tiles, 4, 2, 3, 0, 2, 2))
        assertEquals(Cells("", 2, 0, 2, 2), DashLayout.biggestFree(tiles, 4, 2))
        assertNull(DashLayout.biggestFree(listOf(Cells("a", 0, 0, 4, 2)), 4, 2))
        assertEquals("t2", DashLayout.newTileId(tiles + Cells("t1", 0, 0, 1, 1)))
    }

    @Test fun a_new_tile_goes_where_it_fits() {
        val grid = DashGrid(8, 6, 50f, 50f)
        // A number tile (3 x 2) tapped at the right edge: its corner there.
        assertEquals(Cells("", 5, 0, 3, 2), DashLayout.newTile(emptyList(), grid, grid, "number", "", 7, 0))
        // From Add: the first place.
        assertEquals(Cells("", 2, 0, 3, 2), DashLayout.newTile(listOf(Cells("a", 0, 0, 2, 6)), grid, grid, "number", "", -1, -1))
        // Android's timeline may be 4 wide.
        assertEquals(4 to 2, DashLayout.minOf("timeline"))
        assertEquals("Anchor alarm", DashLayout.titleOf("anchor"))
        assertEquals(8 to 3, DashLayout.sizeOf("wind", "strip"))
    }

    @Test fun the_default_dashboard_shows_one_depth_and_one_wind_at_most() {
        val sent = listOf(
            "environment.depth.belowKeel", "environment.depth.belowTransducer",
            "environment.wind.speedTrue", "environment.wind.speedApparent",
        )
        val tiles = DashLayout.makeDefault(20, 12, sent, emptyMap(), emptyMap()).optJSONArray("layouts")!!.optJSONObject(0).optJSONArray("tiles")!!
        val paths = (0 until tiles.length()).map { tiles.optJSONObject(it) }.filter { it.optString("type") == "number" }.map { it.optString("path") }
        assertEquals(listOf("environment.depth.belowTransducer", "environment.wind.speedApparent"), paths)
        assertEquals("Anchoring", DashLayout.anchoringDashboard().optString("name"))
    }

    @Test fun the_offset_keeps_the_screen_on_the_grid() {
        val full = DashGrid(10, 4, 50f, 50f)
        val screen = DashGrid(8, 4, 50f, 50f)
        assertEquals(2 to 0, DashLayout.clampOffset(JSONArray().put(5).put(-1), full, screen))
        assertEquals(0 to 0, DashLayout.clampOffset(null, full, screen))
        assertEquals(0 to 0, DashLayout.clampOffset(JSONArray().put("x"), full, screen))
    }
}
