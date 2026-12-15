package com.openwaterplotter.chartplotter

import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.json.JSONObject

// Style, New dashboard and Hide dashboard, what the
// desktop's do: a dashboard's style for all its tiles in four tabs (Colors, Labels, Tiles,
// Picture), in a sheet that leaves the dashboard in view (DashSheets.kt); a new dashboard (the chart and values, or empty), and hiding one (kept: Storage → Dashboards
// brings it back).

private val Ink get() = tc(0xFF1B1F24)
private val Soft get() = tc(0xFF5B6670)
private val Dark get() = tc(0xFF1E2A33)

/**
 * The dashboard's style (its "style" object): each change is saved at once (`onSet`, a key and
 * its value; several with `onSetAll`). `aspect`: the screen's width over its height, for the
 * background picture's small screen.
 */
@Composable
internal fun StyleSheet(
    style: JSONObject, aspect: Float, picturesDir: String?, added: JSONObject?, send: (JSONObject) -> Unit,
    onSetAll: (Map<String, Any?>) -> Unit, onClose: () -> Unit,
) {
    var tab by remember { mutableStateOf("colors") }
    fun onSet(key: String, value: Any?) = onSetAll(mapOf(key to value))
    val chooser = rememberPictureChooser(send, added) { name ->
        // A new background picture is the background at once (a fresh one framed anew).
        onSetAll(mapOf("picture" to name, "background" to "picture", "picture_frame" to null))
    }
    val dark = style.optString("colors") == "dark"
    val palette = if (dark && Theme.ui == "day") "dusk" else Theme.ui
    val file = pictureFile(picturesDir, style.optString("picture"))
    val hasPicture = style.optString("picture").isNotEmpty()
    val bg = style.optString("background").let { if (it == "picture" && !hasPicture) "apart" else it.ifEmpty { "apart" } }
    val frame = frameOf(style.optJSONArray("picture_frame"), 1.0)

    @Composable
    fun Pictures(title: String, key: String, choices: List<Pair<String, String>>, chosen: String) =
        PictureChoices(title, choices, chosen, across = choices.size, { onSet(key, it) }) { id, m ->
            StylePicture("$key/$id", palette, bg, file?.let { it to frame }, m)
        }

    SheetPage(
        "Style", onClose = onClose, part = tab,
        top = { SheetTabs(listOf("colors" to "Colors", "names" to "Labels", "tiles" to "Tiles", "picture" to "Picture"), tab) { tab = it } },
    ) {
        when (tab) {
            "colors" -> {
                Pictures("Tiles", "colors", listOf("light" to "Light", "dark" to "Dark"), if (dark) "dark" else "light")
                // Else choosing Light would seem not to work.
                if (Theme.ui == "dark") SheetNote("Dark mode makes every tile dark.")
                else if (Theme.ui != "day") SheetNote("Dusk and Night make every tile dark.")
                // Picture: once one is chosen on the Picture tab.
                Pictures(
                    "Background", "background",
                    listOf("tiles" to "Same as tiles", "apart" to "Different") + if (hasPicture) listOf("picture" to "Picture") else emptyList(), bg,
                )
            }
            "names" -> {
                Pictures("Names", "labels", listOf("full" to "Full", "short" to "Short"), if (style.optString("labels") == "short") "short" else "full")
                Pictures("Text", "layout", listOf("standard" to "Standard", "far" to "Large"), if (style.optString("layout") == "far") "far" else "standard")
                // The name and the value, each aligned its own way.
                fun align(k: String) = style.optString(k).let { if (it == "left" || it == "right") it else "center" }
                AlignChoice("Name", align("labelAlign")) { onSet("labelAlign", it) }
                AlignChoice("Value", align("valueAlign")) { onSet("valueAlign", it) }
            }
            "tiles" -> {
                for ((key, title, otherwise, high) in listOf(
                    Quad("gap", "Space between tiles", 6, 36), Quad("border", "Border", 1, 6), Quad("radius", "Rounded corners", 10, 30),
                )) {
                    val now = (style.opt(key) as? Number)?.toInt()?.coerceIn(0, high) ?: otherwise
                    androidx.compose.runtime.key(key) { SheetSlider(title, now, 0, high) { onSet(key, it) } }
                }
                // A dashboard smaller than the screen (made on a smaller one): as made, or
                // stretched to the edges.
                Pictures("Size", "size", listOf("made" to "As made", "fill" to "Fill the screen"), if (style.optString("size") == "fill") "fill" else "made")
                SheetNote("Fill the screen stretches tiles that stop short of its edges. Editing shows them as made.")
            }
            else -> {
                // The screen, small, with the picture as it sits behind the tiles: dragged or
                // pinched into place.
                if (file != null) {
                    val (z, x, y) = frame
                    PictureBox(aspect) { m ->
                        PictureFrame(file, z, x, y, m) { nz, nx, ny -> onSet("picture_frame", org.json.JSONArray().put(nz).put(nx).put(ny)) }
                    }
                    SheetNote("Drag to move it. Pinch to zoom.")
                }
                chooser.Status()
                Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    DrawerButton(if (hasPicture) "Change" else "Choose a picture", ButtonLook.Tonal, chooser.launch, Modifier.weight(1f), fill = true)
                    if (hasPicture) DrawerButton("Remove", ButtonLook.Stop, {
                        onSetAll(mapOf(
                            "picture" to "", "picture_frame" to null,
                            "background" to style.optString("background").let { if (it == "picture") "apart" else it },
                        ))
                    }, Modifier.weight(1f), fill = true)
                }
            }
        }
    }
}

/**
 * A frame for a picture being placed, `aspect` its width over its height; never so tall that
 * nothing else fits in the sheet.
 */
@Composable
internal fun PictureBox(aspect: Float, picture: @Composable (Modifier) -> Unit) {
    val shape = RoundedCornerShape(14.dp)
    Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
        BoxWithConstraints {
            val ratio = aspect.coerceIn(0.3f, 4f)
            val h = minOf(260.dp, maxWidth / ratio)
            Box(
                Modifier.size(h * ratio, h).clip(shape).background(tc(0xFFE6EAEE)).border(1.dp, tc(0xFF7B8791), shape),
            ) { picture(Modifier.fillMaxSize()) }
        }
    }
}

private data class Quad(val key: String, val title: String, val otherwise: Int, val high: Int)

/** A new dashboard: the chart and what the boat sends (as the Default), or empty. */
@Composable
internal fun NewDashDialog(onChart: () -> Unit, onEmpty: () -> Unit, onCancel: () -> Unit) {
    DashDialog("New dashboard") {
        for ((title, detail, pick) in listOf(
            Triple("Chart and values", "A chart, what your boat sends, and how to make it your own.", onChart),
            Triple("Empty", "Add the tiles yourself.", onEmpty),
        )) {
            Column(
                Modifier.fillMaxWidth().heightIn(min = 64.dp).border(1.5.dp, Dark, RoundedCornerShape(10.dp))
                    .clickable(onClick = pick).padding(horizontal = 16.dp, vertical = 10.dp),
            ) {
                Text(title, fontSize = 18.sp, fontWeight = FontWeight.Bold, color = Ink)
                Text(detail, fontSize = 15.sp, color = Soft)
            }
        }
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) { BarButton("Cancel", null, Ink, onCancel, bold = false) }
    }
}

/** Hide the dashboard shown: kept, left out of the swipe (Remove was unclear). */
@Composable
internal fun HideDashDialog(name: String, onHide: () -> Unit, onCancel: () -> Unit) {
    DashDialog("Hide dashboard") {
        Text("Hide \"$name\"? It's kept, and Unhide in Storage → Dashboards brings it back.", fontSize = 17.sp, color = Ink)
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            BarButton("Hide", Dark, tc(0xFFFFFFFF), onHide)
            BarButton("Cancel", null, Ink, onCancel, bold = false)
        }
    }
}
