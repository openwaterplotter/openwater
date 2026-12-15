package com.openwaterplotter.chartplotter

import androidx.compose.foundation.border
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.material3.MaterialTheme
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.json.JSONObject
import kotlin.math.max
import kotlin.math.min

// A bars tile (docs/10 §10.12), as the desktop's BarsTile.qml: up to 10
// percentages side by side (tanks, battery charge, engine load), as vertical or horizontal bars.
// Each bar has its value's own highlight limit (the one its Percentage tile uses): a mark on the
// bar, and the bar red beyond it. A mark, never an alarm (docs/10 §10.5). A value not sent reads
// "--"; one that stopped updating is grayed.

internal const val MAX_BARS = 10

private val Ink get() = tc(0xFF1B1F24)
private val Soft get() = tc(0xFF5B6670)
private val Dark get() = tc(0xFF1E2A33)

/**
 * One bar: its label, level (0 to 1; -1: not sent), the level as written ("72%"), its limit
 * ("below", "above" or ""; percent) and whether it stopped updating.
 */
internal data class Bar(val label: String, val fraction: Float, val text: String, val side: String, val level: Int, val stale: Boolean) {
    val beyond get() = fraction >= 0 && side.isNotEmpty() && (if (side == "below") fraction * 100 < level else fraction * 100 > level)
}

/**
 * A bar's name, short enough to sit under a narrow bar: what it's the level of ("Fresh water
 * level" is "Fresh water", "House state of charge" is "House").
 */
internal fun barLabel(name: String): String =
    name.replace(Regex(" (current )?level$", RegexOption.IGNORE_CASE), "")
        .replace(Regex(" state of charge$", RegexOption.IGNORE_CASE), "").ifEmpty { name }

internal fun limitText(side: String, level: Int) =
    if (side.isEmpty()) "No warning" else (if (side == "below") "Warns below " else "Warns above ") + "$level%"

@Composable
internal fun BarsTile(name: String, bars: List<Bar>, across: Boolean, palette: String, far: Boolean, labelAlign: String, border: Float, h: Float) {
    val density = LocalDensity.current
    fun c(day: Long) = tcIn(day, palette)
    fun fill(b: Bar) = if (b.stale) c(0xFF9AA3AB) else if (b.beyond) c(0xFFD92D20) else c(0xFF0B6FA4)
    fun ink(b: Bar) = if (b.stale) c(0xFF9AA3AB) else if (b.beyond) c(0xFFD92D20) else c(0xFF1B1F24)
    fun nameInk(b: Bar) = if (b.beyond) c(0xFFD92D20) else if (far) c(0xFF1B1F24) else c(0xFF5B6670)
    val track = c(0xFFD5DBE0)
    val mark = c(0xFF1B1F24)
    fun sp(dp: Float) = with(density) { dp.dp.toSp() }
    val count = max(1, bars.size)
    Column(Modifier.fillMaxSize().padding((8 + border).dp)) {
        Text(
            name, Modifier.fillMaxWidth(), maxLines = 1, overflow = TextOverflow.Ellipsis,
            fontSize = sp(if (far) (h * 0.12f).coerceIn(16f, 40f) else (h * 0.08f).coerceIn(13f, 20f)),
            fontWeight = if (far) FontWeight.Bold else FontWeight.Normal,
            color = if (far) c(0xFF1B1F24) else c(0xFF5B6670),
            textAlign = when (labelAlign) { "left" -> TextAlign.Left; "right" -> TextAlign.Right; else -> TextAlign.Center },
        )
        BoxWithConstraints(Modifier.fillMaxSize().padding(top = 6.dp)) {
            val areaW = maxWidth.value
            val areaH = maxHeight.value
            if (!across) {
                // Upright bars, side by side: the number on top, the name under.
                Row(Modifier.fillMaxSize()) {
                    for (b in bars) {
                        val colW = areaW / count
                        val textSize = minOf(if (far) 34f else 26f, colW * 0.24f, areaH * 0.12f).coerceAtLeast(11f)
                        Column(Modifier.width(colW.dp).fillMaxHeight(), horizontalAlignment = Alignment.CenterHorizontally) {
                            Text(b.text, maxLines = 1, fontSize = sp(textSize), fontWeight = FontWeight.Bold, color = ink(b))
                            BoxWithConstraints(Modifier.weight(1f).padding(vertical = 4.dp).width(max(6f, min(32f, colW * 0.42f)).dp)) {
                                val tw = maxWidth
                                val th = maxHeight
                                val r = RoundedCornerShape(min(6f, tw.value / 2).dp)
                                Box(Modifier.fillMaxSize().background(track, r))
                                Box(
                                    Modifier.align(Alignment.BottomCenter).fillMaxWidth()
                                        .size(tw, th * b.fraction.coerceIn(0f, 1f)).background(fill(b), r)
                                )
                                // The limit: a line across, a little wider than the bar.
                                if (b.side.isNotEmpty()) {
                                    val y = (th.value * (1 - b.level / 100f) - 1.5f).coerceIn(0f, max(0f, th.value - 3))
                                    // (requiredSize: wider than the bar, centered on it; `size` is held to the bar's width.)
                                    Box(Modifier.offset(y = y.dp).requiredSize(tw + 8.dp, 3.dp).background(mark))
                                }
                            }
                            Text(
                                b.label, maxLines = 1, overflow = TextOverflow.MiddleEllipsis, textAlign = TextAlign.Center,
                                modifier = Modifier.fillMaxWidth(),
                                fontSize = sp(max(10f, textSize * 0.7f)), fontWeight = if (far) FontWeight.Bold else FontWeight.Normal, color = nameInk(b),
                            )
                        }
                    }
                }
            } else {
                // Bars lying down, one under another: the name on the left, the number on the right.
                Column(Modifier.fillMaxSize()) {
                    for (b in bars) {
                        val rowH = areaH / count
                        val textSize = minOf(if (far) 34f else 24f, rowH * 0.5f, areaW * 0.07f).coerceAtLeast(11f)
                        Row(Modifier.fillMaxWidth().weight(1f), verticalAlignment = Alignment.CenterVertically) {
                            Text(
                                b.label, Modifier.width((areaW * 0.32f).dp), maxLines = 1, overflow = TextOverflow.MiddleEllipsis,
                                fontSize = sp(max(10f, textSize * 0.75f)), fontWeight = if (far) FontWeight.Bold else FontWeight.Normal, color = nameInk(b),
                            )
                            val barH = max(6f, min(24f, rowH * 0.42f))
                            BoxWithConstraints(Modifier.weight(1f).padding(start = 6.dp, end = 8.dp).heightIn(min = barH.dp, max = barH.dp)) {
                                val tw = maxWidth
                                val r = RoundedCornerShape(min(6f, barH / 2).dp)
                                Box(Modifier.fillMaxSize().background(track, r))
                                Box(Modifier.size(tw * b.fraction.coerceIn(0f, 1f), barH.dp).background(fill(b), r))
                                if (b.side.isNotEmpty()) {
                                    val x = (tw.value * b.level / 100f - 1.5f).coerceIn(0f, max(0f, tw.value - 3))
                                    Box(Modifier.offset(x = x.dp).requiredSize(3.dp, (barH + 8).dp).background(mark))
                                }
                            }
                            Text(
                                b.text, Modifier.width((areaW * 0.2f).dp), maxLines = 1, textAlign = TextAlign.Right,
                                fontSize = sp(textSize), fontWeight = FontWeight.Bold, color = ink(b),
                            )
                        }
                    }
                }
            }
        }
    }
}

/**
 * The bars of a tile: each value's level, and the limit remembered for it (shared with its
 * Percentage tile); `limitOf(path)`: (side, level).
 */
internal fun barsOf(
    paths: List<String>, labels: Map<String, String>, values: Map<String, JSONObject>, units: DashUnits, shortLabels: Boolean,
    limitOf: (String) -> Pair<String, Int>,
): List<Bar> = paths.map { p ->
    val v = values[p]
    val (side, level) = limitOf(p)
    val s = units.shown(v)
    Bar(
        label = labels[p]?.takeIf { it.isNotEmpty() }
            ?: if (shortLabels && v != null && v.shortName().isNotEmpty()) v.shortName()
            else barLabel(v?.optString("name")?.takeIf { it.isNotEmpty() } ?: DashLayout.nameFromPath(p)),
        fraction = (v?.opt("value") as? Number)?.toFloat()?.coerceIn(0f, 1f) ?: -1f,
        text = if (s.text == "--") "--" else s.text + s.unit,
        side = side, level = level, stale = v?.optBoolean("stale") == true,
    )
}

/** Setting up a bars tile: its values (up to 10), each one's limit, the look and the label. */
@Composable
internal fun BarsSetupDialog(
    draft: TileDraft, nameOf: (String) -> String, onChange: (TileDraft) -> Unit, onAdd: () -> Unit, onEditBar: (String) -> Unit,
    onSave: () -> Unit, onCancel: () -> Unit,
) {
    SetupPage("Percentages", onSave, onCancel, canSave = draft.paths.isNotEmpty()) {
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            SheetLabel("Shows")
            for (p in draft.paths) {
                val (side, level) = draft.limits[p] ?: ("" to 25)
                val name = draft.labels[p]?.takeIf { it.isNotEmpty() } ?: nameOf(p)
                val shape = RoundedCornerShape(14.dp)
                Row(
                    Modifier.fillMaxWidth().heightIn(min = 64.dp).clip(shape).border(1.dp, tc(0xFF7B8791), shape)
                        .clickable(role = Role.Button, onClickLabel = "Change") { onEditBar(p) }.padding(start = 16.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Column(Modifier.weight(1f).padding(vertical = 8.dp)) {
                        Text(name, style = MaterialTheme.typography.titleMedium, color = LookInk)
                        SheetNote(limitText(side, level))
                    }
                    DrawerIcon(AppIcons.Close, "Remove $name", { onChange(draft.copy(paths = draft.paths - p)) })
                }
            }
            if (draft.paths.size < MAX_BARS) DrawerButton("Add a value", ButtonLook.Tonal, onAdd, Modifier.fillMaxWidth(), fill = true)
            SheetNote("Tap a value for its label and warning.")
        }
        PictureChoices("Look", listOf("vertical" to "Vertical", "horizontal" to "Horizontal"), draft.shape.ifEmpty { "vertical" }, 2, {
            onChange(draft.copy(shape = it))
        }) { id, m -> LookPicture("bars/$id", m) }
        SheetField("Label", draft.label, "Levels", 40, { if (draft.paths.isNotEmpty()) onSave() }) { onChange(draft.copy(label = it)) }
    }
}

/** One of the bars' values being set up: its label, and when its bar turns red. */
internal data class BarEdit(val path: String, val label: String, val side: String, val level: Int)

/**
 * One of the bars' values: its label and limit, in a dialog of its own.
 * Save puts them in the Bars dialog, which saves the tile.
 */
@Composable
internal fun BarEditDialog(edit: BarEdit, fullName: String, onChange: (BarEdit) -> Unit, onSave: () -> Unit, onCancel: () -> Unit) {
    SetupPage(fullName, onSave, onCancel) {
        LimitChoice(edit.side, edit.level) { side, level -> onChange(edit.copy(side = side, level = level)) }
        // (What the bar says when it's left empty.)
        SheetField("Label", edit.label, barLabel(fullName), 30, onSave) { onChange(edit.copy(label = it)) }
        SheetNote(edit.path)
    }
}
