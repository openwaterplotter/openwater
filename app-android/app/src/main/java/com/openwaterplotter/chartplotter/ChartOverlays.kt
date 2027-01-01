package com.openwaterplotter.chartplotter

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.calculateEndPadding
import androidx.compose.foundation.layout.calculateStartPadding
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.unit.Dp
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.size
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.sp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.toSize

// What's over the chart (edge to edge; docs/09 §9.3). The chart reaches every
// edge of the screen; over it:
// - at the top center, the helm strip, a small pill;
// - at the top left, crew overboard, apart from the others; nothing else goes there;
// - on the right edge, Layers and Time under the strip (beside it on a wide screen), zoom if
//   wanted, and at the bottom Course up and North up while following, else the sight;
// - at the bottom, the one drawer, for everything else: the alarms (red, until dealt with); what
//   was asked for (a tapped spot, Layers, the wind); the route and the messages; the timeline.
//   With nothing to say it isn't there.
// Across a screen under 600 dp wide the drawer stands on the places' bar, or floats above the mini
// menu; wider, it's a card at the bottom left, and the timeline a bar of its own along the bottom.
// Dragged taller, up to the whole screen if it has that much in it, it covers the strip and the
// buttons, but never the places nor crew overboard; the wide card keeps its width, so the chart
// is still there beside it (Drawer.kt).

/**
 * One message in the drawer. `key` names its kind; `id` tells one message from the next of the
 * same kind; `opens` names what in it asks the sailor for something, each of which opens the
 * drawer once (#62). A new one of those (or, with none, a new `id`) shows by itself a few seconds.
 */
internal class DrawerMessage(
    val key: String,
    val id: String = key,
    val opens: List<String> = emptyList(),
    val content: @Composable () -> Unit,
)

/**
 * What's over the map that the boat should be kept clear of, in the map's pixels: how much of its
 * bottom, and on a wide screen the drawer's card.
 */
internal data class Covered(val bottom: Int = 0, val card: Rect? = null)

private val CardWide = 380.dp
/** What the orientation buttons take, with the gap under them. */
private val ButtonsRoom = TouchSize * 2 + 8.dp
/** The zoom label's height under the map's tools, with its gap (12 sp text, also at larger text sizes). */
private val ZoomLabelRoom = 28.dp

private fun LayoutCoordinates.rootRect() = Rect(positionInRoot(), size.toSize())

/**
 * `room`: what the phone's bars, a cutout and the mini menu take of each edge (the chart is under
 * them, nothing else is). `asked`: what was asked for (a tapped spot, Layers, the wind's sheet),
 * `askedKey` which it is ("card" takes half of a small screen's height, whatever is in it, so the
 * map can move for the spot at once). Rectangles are reported in the map's pixels: `onCardRect`,
 * the whole drawer with a tapped spot's card in it (an alarm above it too); `onCovered`, what
 * following keeps the boat clear of. On a dashboard's chart tile (`inTile`) it's all inside the
 * tile: no shade for the phone's clock, no Course up and North up, and the
 * zoom buttons only where they have room. `toolCount`: how many buttons `tools` has.
 */
@Composable
internal fun ChartOverlays(
    small: Boolean,
    room: PaddingValues,
    lightTop: Boolean,
    haze: Boolean,
    helm: (@Composable (Modifier, Boolean) -> Unit)?,
    tools: @Composable () -> Unit,
    zoomButtons: Boolean,
    onZoom: (Int) -> Unit,
    onBoat: (() -> Unit)?,
    following: Boolean,
    courseUp: Boolean,
    onOrientation: (String) -> Unit,
    windChip: (@Composable (Modifier) -> Unit)?,
    alarms: (@Composable () -> Unit)?,
    asked: (@Composable () -> Unit)?,
    askedKey: String,
    onAskedClose: () -> Unit,
    route: (@Composable () -> Unit)?,
    routeMore: (@Composable () -> Unit)?,
    messages: List<DrawerMessage>,
    open: Boolean,
    full: Boolean,
    onStop: (DrawerStop) -> Unit,
    onHeld: () -> Unit,
    timeline: (@Composable () -> Unit)?,
    onCardRect: (Rect) -> Unit,
    onBarRect: (Rect) -> Unit,
    onCovered: (Covered) -> Unit,
    inTile: Boolean = false,
    toolCount: Int = 2,
    // The map's rotation in degrees, for the north marker (FR-CHT-016); null: none.
    mapBearing: Double? = null,
    // "Zoom 12.4" under the buttons (Settings → Display → Advanced, for bug reports); null: none.
    zoomText: String? = null,
    // "Chart enlarged 4×", bottom right (FR-CHT-011); null: none.
    enlarged: String? = null,
    // The crew overboard button (FR-NAV-010); null: none.
    mob: (@Composable () -> Unit)? = null,
) {
    val density = LocalDensity.current
    val direction = LocalLayoutDirection.current
    val roomTop = room.calculateTopPadding()
    val roomBottom = room.calculateBottomPadding()
    val roomStart = room.calculateStartPadding(direction)
    val roomEnd = room.calculateEndPadding(direction)
    var origin by remember { mutableStateOf(Offset.Zero) }
    val placed = Modifier.onGloballyPositioned { onCardRect(it.rootRect().translate(-origin)) }

    BoxWithConstraints(Modifier.fillMaxSize().onGloballyPositioned { origin = it.positionInRoot() }) {
        val fullHeight = maxHeight
        // So the phone's own clock and icons can be read over the chart.
        if (!inTile) {
        val shade = if (lightTop) Color.White.copy(alpha = 0.7f) else Color.Black.copy(alpha = 0.65f)
        Box(Modifier.fillMaxWidth().height(roomTop + 8.dp).background(Brush.verticalGradient(listOf(shade, shade.copy(alpha = 0f)))))
        }
        if (haze) TimeHaze()

        // A screen too short to put the buttons under the strip (a phone on its side): beside it.
        val beside = !small
        // (A phone on its side has no height to spare.)
        val stripTop = roomTop + if (small || fullHeight < 480.dp) 4.dp else 12.dp
        var stripH by remember { mutableStateOf(56.dp) }
        val stripRoom = if (helm == null) 0.dp else maxOf(stripH, 56.dp) + 4.dp
        val toolsTop = if (beside) stripTop else stripTop + stripRoom
        val toolsEnd = toolsTop + TouchSize * toolCount
        // The zoom buttons, in the middle on the right: always on the Chart page, in a tile only
        // where they clear the tools. The zoom label under the tools gives way to them.
        val zoomButtonsShown = zoomButtons && (!inTile || fullHeight / 2 - TouchSize >= toolsEnd)
        val zoomLabel = zoomText?.takeIf { !zoomButtonsShown || fullHeight / 2 - TouchSize >= toolsEnd + ZoomLabelRoom }
        val toolsBottom = toolsEnd + if (zoomLabel != null) ZoomLabelRoom else 0.dp
        val buttonsRoom = if (inTile) TouchSize + 8.dp else ButtonsRoom
        val margin = if (small) 8.dp else 12.dp
        // What's under the crew overboard button: the drawer goes no higher, so it's always there to
        // press. A short tile has no room to give up for it: there the drawer goes over it.
        val underMob = if (mob != null && (!inTile || fullHeight >= 400.dp)) toolsTop + TouchSize + 4.dp else roomTop

        // ---- The helm strip ----
        helm?.invoke(
            Modifier.align(Alignment.TopCenter)
                .padding(top = stripTop, start = roomStart + if (beside) 80.dp else 12.dp, end = roomEnd + if (beside) 80.dp else 12.dp)
                .onGloballyPositioned {
                    stripH = with(density) { it.size.height.toDp() }
                    onBarRect(it.rootRect().translate(-origin))
                },
            !small,
        )

        // ---- The map's buttons, top and middle ----
        if (mob != null) Box(Modifier.align(Alignment.TopStart).padding(top = toolsTop, start = roomStart + margin)) { mob() }
        Column(Modifier.align(Alignment.TopEnd).padding(top = toolsTop, end = roomEnd + margin), horizontalAlignment = Alignment.End) {
            tools()
            zoomLabel?.let {
                Text(
                    it, Modifier.padding(top = 4.dp).background(tc(0xCCFFFFFF), RoundedCornerShape(4.dp)).padding(horizontal = 4.dp),
                    fontSize = 12.sp, color = tc(0xFF333333),
                )
            }
        }
        if (zoomButtonsShown) Column(Modifier.align(Alignment.CenterEnd).padding(end = roomEnd + margin)) {
            MapButton(AppIcons.ZoomIn, "Zoom in", { onZoom(1) })
            MapButton(AppIcons.ZoomOut, "Zoom out", { onZoom(-1) })
        }

        // ---- The bottom: the buttons (and the wind's colors) standing on the drawer. ----
        var bottomH by remember { mutableStateOf(0.dp) }
        val orientation: @Composable () -> Unit = {
            // Following: Course up and North up, the one in use highlighted (two buttons, so it's
            // one tap to either). Not following: the sight, back to the boat.
            // No position: none of them.
            if (onBoat != null) Column {
                if (following && !inTile) {
                    MapButton(AppIcons.CourseUp, "Course up", { onOrientation("course_up") }, selected = courseUp)
                    MapButton(AppIcons.NorthUp, "North up", { onOrientation("north_up") }, selected = !courseUp)
                } else if (!following) MapButton(AppIcons.Boat, "Back to the boat", onBoat)
            }
        }
        val enlargedLabel: @Composable () -> Unit = {
            if (enlarged != null) Text(
                enlarged,
                Modifier.padding(end = 8.dp, bottom = 4.dp).background(tc(0xE6FFFFFF), RoundedCornerShape(8.dp))
                    .padding(horizontal = 8.dp, vertical = 4.dp),
                fontSize = 13.sp, color = tc(0xFF333333), maxLines = 1,
            )
        }
        // While it's held or fills the screen, what it covers isn't followed or moved for.
        val drag = remember { DrawerDrag() }
        val still = !drag.held && !full
        val held by rememberUpdatedState(onHeld)
        LaunchedEffect(drag.held) { if (drag.held) held() }
        val underStrip = fullHeight - maxOf(stripTop + stripRoom, underMob) - 4.dp

        // Where everything at the bottom starts (the buttons, the wind chip, the drawer, the
        // timeline), measured: the north marker stays above it, never hidden there.
        var bottomEdge by remember { mutableStateOf<Dp?>(null) }
        val edgeOf = Modifier.onGloballyPositioned { bottomEdge = with(density) { (it.positionInRoot().y - origin.y).toDp() } }
        val drawer: @Composable (Modifier, Shape, Dp, Dp, Dp) -> Unit = { m, shape, openMax, room, below ->
            Drawer(
                drag, small, shape, openMax, room, below, alarms, asked, askedKey, onAskedClose, route, routeMore, messages,
                open, full, onStop, timeline.takeIf { small }, m.then(if (still && asked != null && askedKey == "card") placed else Modifier),
            )
        }

        if (small) {
            // Above the mini menu (`roomBottom`), the drawer floats, a little in from the sides;
            // filling the screen it reaches every edge, the menu over its bottom.
            val floats = roomBottom > 0.dp
            val spread by animateFloatAsState(if (full && drag.fills && floats) 1f else 0f, label = "drawer")
            val apart = if (floats) 1f - spread else 0f
            // No room for the buttons above a tall drawer on a small phone: they wait.
            val fits = fullHeight - bottomH - roomBottom * (1f - spread) - buttonsRoom > toolsBottom
            val coveredHere = Covered(with(density) { (bottomH + roomBottom).roundToPx() })
            if (still) LaunchedEffect(coveredHere) { onCovered(coveredHere) }
            Column(Modifier.align(Alignment.BottomCenter).fillMaxWidth().padding(bottom = roomBottom * (1f - spread)).then(edgeOf)) {
                if (fits) Row(
                    Modifier.fillMaxWidth().padding(start = roomStart + 12.dp, end = roomEnd + margin, bottom = 4.dp),
                    verticalAlignment = Alignment.Bottom,
                ) {
                    // (The box takes what the buttons leave, so they stay at the edge.)
                    // Large text: the label goes under the wind's chip, which it would squeeze.
                    FlowRow(Modifier.weight(1f), horizontalArrangement = Arrangement.SpaceBetween, itemVerticalAlignment = Alignment.Bottom) {
                        Box { if (asked == null) windChip?.invoke(Modifier.padding(bottom = 4.dp)) }
                        enlargedLabel()
                    }
                    orientation()
                }
                Box(
                    Modifier.padding(horizontal = 12.dp * apart).heightIn(max = fullHeight - underMob - roomBottom * (1f - spread))
                        .onGloballyPositioned { bottomH = with(density) { it.size.height.toDp() } }
                ) {
                    val top = if (floats) 20.dp + 8.dp * spread else 28.dp
                    drawer(
                        Modifier.fillMaxWidth(),
                        RoundedCornerShape(topStart = top, topEnd = top, bottomStart = 20.dp * apart, bottomEnd = 20.dp * apart),
                        // (Half a tile is too short for the route's row with large text.)
                        maxOf((fullHeight - roomBottom) / 2, if (inTile && stacked()) 224.dp else 0.dp),
                        underStrip - roomBottom, roomBottom * spread,
                    )
                }
            }
        } else {
            // The timeline's height as last measured; none while it's closed.
            var timelineMeasured by remember { mutableStateOf(0.dp) }
            val timelineH = if (timeline == null) 0.dp else timelineMeasured
            var cardAt by remember { mutableStateOf<Rect?>(null) }
            val coveredHere = Covered(with(density) { timelineH.roundToPx() }, cardAt)
            if (still) LaunchedEffect(coveredHere) { onCovered(coveredHere) }
            val cardMax = underStrip - 4.dp - timelineH - roomBottom - 12.dp
            Column(
                Modifier.align(Alignment.BottomCenter).fillMaxWidth().padding(start = roomStart + 12.dp, end = roomEnd + margin, bottom = roomBottom + 12.dp).then(edgeOf),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.Bottom) {
                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        // Over the opened route and messages too, where there's room for it under the
                        // strip, so it doesn't go whenever they're open. Where there is,
                        // it takes none of the drawer's, so this can't go back and forth.
                        val drawerH = with(density) { (cardAt?.height ?: 0f).toDp() }
                        val chipTop = fullHeight - roomBottom - 12.dp - timelineH - drawerH - 8.dp - TouchSize
                        val chipFits = chipTop >= stripTop + stripRoom
                        // Up in the corner (a phone on its side): beside the crew overboard button.
                        val aside = if (mob != null && chipTop < toolsTop + TouchSize) TouchSize + 4.dp else 0.dp
                        if (asked == null && (!open || chipFits)) windChip?.invoke(Modifier.padding(start = aside))
                        // (A box of no height when there's no drawer.)
                        Box(Modifier.onGloballyPositioned { at -> cardAt = at.rootRect().translate(-origin).takeIf { it.height > 0f } }) {
                            drawer(
                                Modifier.widthIn(max = CardWide).heightIn(max = fullHeight - underMob - 4.dp - timelineH - roomBottom - 12.dp),
                                RoundedCornerShape(20.dp), maxOf(fullHeight / 2, 280.dp), cardMax, 0.dp,
                            )
                        }
                    }
                    enlargedLabel()
                    orientation()
                }
                if (timeline != null) Surface(
                    shape = RoundedCornerShape(20.dp), color = LookCard, shadowElevation = 4.dp,
                    modifier = Modifier.fillMaxWidth().padding(end = 12.dp - margin)
                        .onGloballyPositioned { timelineMeasured = with(density) { it.size.height.toDp() } + 8.dp },
                ) { timeline() }
            }
        }

        // ---- North (FR-CHT-016), as the desktop's: where true north is, just inside the edge of
        // the map that's left clear (under the strip, beside the buttons, above the bottom). ----
        if (mapBearing != null) NorthMarker(
            mapBearing,
            left = roomStart + if (mob != null) margin + TouchSize + 8.dp else 8.dp,
            top = if (helm != null) stripTop + stripRoom + 4.dp else roomTop + 8.dp,
            right = maxWidth - roomEnd - margin - TouchSize - 8.dp,
            bottom = (bottomEdge ?: (fullHeight - roomBottom)) - 8.dp,
        )
    }
}

/**
 * A dark triangle pointing to north with a light, upright N, on the line from
 * the middle of the clear area towards north on the screen, at its edge.
 */
@Composable
private fun NorthMarker(bearing: Double, left: Dp, top: Dp, right: Dp, bottom: Dp) {
    if (right - left < 40.dp || bottom - top < 40.dp) return
    val size = 36.dp
    val b = Math.toRadians(bearing)
    // North on the screen (y down): up, turned by minus the map's bearing.
    val dx = -kotlin.math.sin(b).toFloat()
    val dy = -kotlin.math.cos(b).toFloat()
    val l = left + size / 2
    val t = top + size / 2
    val r = right - size / 2
    val bo = bottom - size / 2
    val cx = (l + r) / 2
    val cy = (t + bo) / 2
    fun reachTo(span: Dp, d: Float) = if (d > 1e-6f) span.value / d else if (d < -1e-6f) -span.value / d else Float.MAX_VALUE
    val reach = maxOf(0f, minOf(reachTo((r - l) / 2, dx), reachTo((bo - t) / 2, dy)))
    val x = cx + (dx * reach).dp - size / 2
    val y = cy + (dy * reach).dp - size / 2
    Box(Modifier.offset(x, y).size(size).semantics { contentDescription = "North" }, contentAlignment = Alignment.Center) {
        val fill = tk(0xFF1E2A33)
        val edge = Color.White
        Canvas(Modifier.fillMaxSize()) {
            val u = this.size.width / 38f
            rotate(-bearing.toFloat()) {
                val p = Path().apply {
                    moveTo(19 * u, 0f); lineTo(30 * u, 38 * u); lineTo(8 * u, 38 * u); close()
                }
                drawPath(p, fill)
                drawPath(p, edge, style = Stroke(1.5f * u, join = StrokeJoin.Round))
            }
        }
        // In the triangle's wide part, which moves as it turns.
        Text(
            "N", Modifier.offset((-dx * 8).dp, (-dy * 8).dp),
            fontSize = 12.sp, fontWeight = FontWeight.Bold, color = Color.White,
        )
    }
}

/** A message that's only words, with a mark. */
@Composable
internal fun WordsMessage(words: String, onClick: (() -> Unit)? = null, sub: String? = null, icon: @Composable () -> Unit) =
    DrawerRow(words, sub = sub, onClick = onClick, icon = icon)

/** Small print in a sheet. */
@Composable
internal fun SheetWords(words: String, modifier: Modifier = Modifier, color: Color = LookSoft) =
    Text(words, modifier.padding(horizontal = 16.dp, vertical = 8.dp), style = MaterialTheme.typography.bodyMedium, color = color)
