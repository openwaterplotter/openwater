package com.openwaterplotter.chartplotter

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.json.JSONObject
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

// Move view (as the desktop's): a dashboard bigger than
// the screen, drawn small, with a box the screen's size to drag over the part to show. It snaps
// to whole cells, and is kept for this screen (dashboards.offsets), as the desktop's.

private val Soft get() = tc(0xFF5B6670)
private val Dark get() = tc(0xFF1E2A33)

/**
 * `tiles`: the dashboard's; `full` its whole grid, `screen` what the screen shows; `at` the
 * offset now, in cells. `onMove` keeps a new one.
 */
@Composable
internal fun MoveViewDialog(
    tiles: List<JSONObject>, full: DashGrid, screen: DashGrid, at: Pair<Int, Int>,
    onMove: (Int, Int) -> Unit, onDone: () -> Unit,
) {
    DashDialog("Move view") {
        Text("This dashboard is bigger than this screen. Drag the box over the part to show.", fontSize = 15.sp, color = Soft)
        BoxWithConstraints(Modifier.fillMaxWidth()) {
            val fullW = full.cols * full.cellW
            val fullH = full.rows * full.cellH
            // As large as fits: the dialog's width, and not much taller than it is wide.
            val s = min(maxWidth.value / fullW, maxWidth.value * 1.3f / fullH)
            val cw = full.cellW * s
            val ch = full.cellH * s
            var cells by remember(at) { mutableStateOf(at) }
            Box(Modifier.align(Alignment.Center).size((fullW * s).dp, (fullH * s).dp).background(tc(0xFFE6EAEE), RoundedCornerShape(4.dp))) {
                for (t in tiles) {
                    val c = Cells.of(t) ?: continue
                    Box(
                        Modifier.offset((c.x * cw + 1).dp, (c.y * ch + 1).dp).size((c.w * cw - 2).dp, (c.h * ch - 2).dp)
                            .background(if (t.optString("type") == "chart") tc(0xFFCFE0EE) else tc(0xFFFFFFFF), RoundedCornerShape(3.dp))
                            .border(1.dp, tc(0xFFB8C1C9), RoundedCornerShape(3.dp)),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(
                            t.optString("label").ifEmpty { t.optString("name").ifEmpty { DashLayout.titleOf(t.optString("type")) ?: "" } },
                            Modifier.padding(2.dp), fontSize = 10.sp, color = tc(0xFF3D4650), textAlign = TextAlign.Center,
                            maxLines = 3, overflow = TextOverflow.Ellipsis, lineHeight = 11.sp,
                        )
                    }
                }
                // The screen: dragged, it snaps to whole cells, and is kept when let go.
                val maxX = max(0, full.cols - screen.cols)
                val maxY = max(0, full.rows - screen.rows)
                Box(
                    Modifier.offset((cells.first * cw).dp, (cells.second * ch).dp)
                        .size((min(screen.cols, full.cols) * cw).dp, (min(screen.rows, full.rows) * ch).dp)
                        .background(tk(0x22EA580C), RoundedCornerShape(4.dp))
                        .border(3.dp, tk(0xFFEA580C), RoundedCornerShape(4.dp))
                        .pointerInput(cw, ch, maxX, maxY) {
                            var from = cells
                            var by = androidx.compose.ui.geometry.Offset.Zero
                            detectDragGestures(
                                onDragStart = { from = cells; by = androidx.compose.ui.geometry.Offset.Zero },
                                onDragEnd = { onMove(cells.first, cells.second) },
                                onDragCancel = { cells = from },
                            ) { change, delta ->
                                change.consume()
                                by += delta / density
                                cells = (from.first + (by.x / cw).roundToInt()).coerceIn(0, maxX) to
                                    (from.second + (by.y / ch).roundToInt()).coerceIn(0, maxY)
                            }
                        },
                )
            }
        }
        BarButton("Done", Dark, tc(0xFFFFFFFF), onDone)
    }
}
