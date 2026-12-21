package com.openwaterplotter.chartplotter

import androidx.compose.animation.animateContentSize
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.spring
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.wrapContentSize
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.input.nestedscroll.NestedScrollConnection
import androidx.compose.ui.input.nestedscroll.NestedScrollSource
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.layout.layout
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.Velocity
import androidx.compose.ui.unit.dp
import androidx.compose.ui.zIndex
import kotlinx.coroutines.delay
import kotlin.math.abs

// The Chart page's drawer (docs/09 §9.3). It works as Google's bottom sheets do
// (Compose's BottomSheetScaffold and its AnchoredDraggable; the Views' BottomSheetDragHandleView),
// which don't have our three heights, the mini menu or the alarms:
// - It stops at set heights: folded (the route's row, or how many messages there are), open (as
//   tall as what's in it, up to about half the screen), and full (as tall as what's in it, up to
//   the whole screen: never taller than its contents).
// - It's dragged by any part of it, and follows the finger. Where its contents scroll, a drag up
//   makes it taller first and then scrolls them; a drag down scrolls them back first.
// - Let go while moving at 125 dp/s or more, it goes to the next stop that way. Slower, it goes on
//   once it's 56 dp past the stop it came from, else back. Let go still: to the nearest.
// - A tap on its handle goes up a stop at a time, then down; a tap never closes anything.
// What was asked for (a tapped spot, Layers, the wind) has no folded stop: dragged down, it closes.

internal enum class DrawerStop { Folded, Open, Full }

/**
 * What's in the drawer besides alarms and the timeline: the route and messages ("home"), or what
 * was asked for.
 */
internal const val DrawerHome = "home"

/** Google's thresholds for letting a sheet go (SheetDefaults.kt). */
internal val PastStop = 56.dp
internal val MovingSpeed = 125.dp
/** Less than this between open and full, and they're one stop. */
internal val OneStop = 24.dp

/**
 * The drawer under a finger: its height (px) while it's held, else null. The measures are plain
 * fields, kept by the layout and read by the gestures, so they don't recompose anything.
 */
internal class DrawerDrag {
    var height by mutableStateOf<Float?>(null)
    val held get() = height != null

    /** Filling the screen: full, with enough in it. */
    var fills by mutableStateOf(false)

    var kind = ""
    var now = 0f
    var openAt = 0f
    /** As tall as it can be made: its contents' height where that's known, else all there is. */
    var fullAt = 0f
    /** The lowest it's drawn while held, and what folded (or closing) counts as when let go. */
    var least = 0f
    var foldedAt = 0f
    /** Which way the handle's next tap goes from open. */
    var climbing = true

    /** Moved by `delta` px, down positive; how much of it was used. */
    fun by(delta: Float): Float {
        val from = minOf(height ?: now, fullAt)
        val to = (from - delta).coerceIn(minOf(least, fullAt), fullAt)
        if (to != from || height != null) height = to
        return from - to
    }

    /** Let go at `velocity` px/s, down positive: where it goes (null: it wasn't held). */
    fun settle(velocity: Float, moving: Float, past: Float, oneStop: Float): DrawerStop? {
        val at = height ?: return null
        height = null
        val stops = buildList {
            add(DrawerStop.Folded to foldedAt)
            add(DrawerStop.Open to openAt)
            if (fullAt - openAt > oneStop) add(DrawerStop.Full to fullAt)
        }
        // The stops either side of it (the same one, past the last).
        val above = stops.firstOrNull { it.second >= at } ?: stops.last()
        val below = stops.lastOrNull { it.second <= at } ?: stops.first()
        val up = velocity < 0
        return when {
            velocity == 0f -> stops.minBy { abs(it.second - at) }
            abs(velocity) >= moving -> if (up) above else below
            up -> if (at - below.second >= past) above else below
            else -> if (above.second - at >= past) below else above
        }.first
    }
}

/**
 * `openMax`: how tall the part that opens is at most when open; `underStrip`: how tall the whole
 * drawer may be then (not over the helm strip; only the whole-screen stop covers it, up to the
 * height `modifier` allows). `askedKey` "card" on a small screen (`small`) is always `openMax`
 * tall, so the map can move for the spot at once. `below`: room kept clear inside its bottom.
 */
@Composable
internal fun Drawer(
    drag: DrawerDrag,
    small: Boolean,
    shape: Shape,
    openMax: Dp,
    underStrip: Dp,
    below: Dp,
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
    timeline: (@Composable () -> Unit)?,
    modifier: Modifier,
) {
    // A message not seen before shows by itself a few seconds, then folds away into the count.
    val seen = remember { mutableSetOf<String>() }
    var peek by remember { mutableStateOf<String?>(null) }
    // What's new in each: what it opens the drawer for, else the message itself (a watched ship
    // leaving isn't new).
    val news = messages.map { m -> m.id to m.opens.ifEmpty { listOf(m.id) } }
    val ids = news.flatMap { it.second }
    // Its own 5 s, not cut short by other messages changing.
    var peekTurn by remember { mutableIntStateOf(0) }
    LaunchedEffect(ids) {
        val fresh = news.filter { (_, of) -> of.any { it !in seen } }
        seen.addAll(ids)
        if (fresh.isNotEmpty()) {
            peek = fresh.last().first
            peekTurn++
        }
    }
    LaunchedEffect(peekTurn) {
        if (peekTurn == 0) return@LaunchedEffect
        delay(5000)
        peek = null
    }
    // The route and messages make way for an alarm and the timeline, unless opened.
    val home = asked == null && (route != null || messages.isNotEmpty()) && (open || (alarms == null && timeline == null))
    val kind = if (asked != null) askedKey else if (home) DrawerHome else ""
    // Something else in it: a finger still on it was for what was there.
    LaunchedEffect(kind) { drag.height = null }
    if (drag.kind != kind) {
        drag.kind = kind
        drag.openAt = 0f
        drag.climbing = true
    }
    if (alarms == null && kind.isEmpty() && timeline == null) return

    val density = LocalDensity.current
    val more = asked != null || routeMore != null || messages.size > 1 || (route != null && messages.isNotEmpty())
    val stopped by rememberUpdatedState { stop: DrawerStop ->
        if (asked != null && stop == DrawerStop.Folded) onAskedClose() else onStop(stop)
    }
    fun letGo(velocity: Float) {
        with(density) { drag.settle(velocity, MovingSpeed.toPx(), PastStop.toPx(), OneStop.toPx()) }?.let { stopped(it) }
    }
    // What its contents' scrolling leaves to it, or it takes first.
    val scrolling = remember(drag) {
        object : NestedScrollConnection {
            override fun onPreScroll(available: Offset, source: NestedScrollSource): Offset =
                if (source == NestedScrollSource.UserInput && available.y < 0) Offset(0f, drag.by(available.y)) else Offset.Zero

            override fun onPostScroll(consumed: Offset, available: Offset, source: NestedScrollSource): Offset =
                if (source == NestedScrollSource.UserInput && available.y > 0) Offset(0f, drag.by(available.y)) else Offset.Zero

            override suspend fun onPreFling(available: Velocity): Velocity {
                if (!drag.held) return Velocity.Zero
                letGo(available.y)
                return available
            }
        }
    }
    // What's above and below the part that opens, so that stays under the helm strip with them.
    var alarmsH by remember { mutableIntStateOf(0) }
    var timelineH by remember { mutableIntStateOf(0) }
    val others = with(density) { ((if (alarms != null) alarmsH else 0) + (if (timeline != null) timelineH else 0)).toDp() }
    val limit = minOf(openMax, underStrip - others).coerceAtLeast(96.dp)
    val held = drag.height
    val forSpot = small && kind == "card"
    // The handle's tap: up a stop at a time, then down (the Views' handle: collapsed, half
    // expanded, expanded and back).
    val oneStop = with(density) { OneStop.toPx() }
    val tap = {
        val taller = drag.fullAt - drag.openAt > oneStop
        when {
            kind == DrawerHome && !open -> { drag.climbing = true; onStop(DrawerStop.Open) }
            full -> { drag.climbing = false; onStop(DrawerStop.Open) }
            taller && (drag.climbing || kind != DrawerHome) -> onStop(DrawerStop.Full)
            kind == DrawerHome -> onStop(DrawerStop.Folded)
        }
    }
    // Filling the screen is kept until it's less than full: the wider it gets then, the shorter its
    // contents, which mustn't send it back and forth. Full, but with no more in it than when open
    // (a spot's card has a fixed height, so it's only known now): open.
    LaunchedEffect(full, kind) {
        if (!full) drag.fills = false
        else {
            delay(400)
            if (!drag.held && drag.fullAt - drag.openAt <= oneStop) onStop(DrawerStop.Open)
        }
    }

    Surface(shape = shape, color = LookCard, shadowElevation = 8.dp, modifier = modifier) {
        // The parts without a weight (alarms, timeline) are measured first, and the
        // part that opens gets what's left: on a small phone it's what scrolls, never the alarm.
        Column(Modifier.fillMaxWidth()) {
            if (alarms != null) Box(Modifier.onSizeChanged { alarmsH = it.height }) { alarms() }
            if (kind.isNotEmpty()) key(kind) {
                val folded = kind == DrawerHome && !open
                drag.foldedAt = if (kind == DrawerHome) drag.least else 0f
                if (kind != DrawerHome) drag.least = 48 * density.density
                Column(
                    Modifier.weight(1f, fill = false).fillMaxWidth()
                        .onSizeChanged { drag.now = it.height.toFloat() }
                        // Slides between its stops; under a finger, it's where the finger is.
                        .animateContentSize(if (held != null) snap<IntSize>() else spring(stiffness = Spring.StiffnessMediumLow))
                        .layout { measurable, limits ->
                            val it = measurable.measure(limits)
                            val most = when {
                                held != null -> held
                                full -> limits.maxHeight.toFloat()
                                else -> limit.toPx()
                            }
                            // Shorter than it could be: that's all there is in it.
                            val all = it.height < most - 1 && !(folded && held == null)
                            drag.fullAt = if (all) it.height.toFloat() else limits.maxHeight.toFloat()
                            when {
                                held == null && !full && !folded -> drag.openAt = it.height.toFloat()
                                // Not open yet since this came: as tall as it would be.
                                folded || drag.openAt == 0f -> drag.openAt = minOf(limit.toPx(), drag.fullAt)
                            }
                            if (full && it.height >= limits.maxHeight - 1) drag.fills = true
                            layout(it.width, it.height) { it.place(0, 0) }
                        }
                        .then(
                            when {
                                // No taller than its contents; a spot's card no shorter than usual,
                                // until it's dragged below that.
                                held != null -> with(density) { held.toDp() }.let { h ->
                                    if (forSpot && h >= limit) Modifier.heightIn(min = limit, max = h) else Modifier.heightIn(max = h)
                                }
                                full -> if (forSpot) Modifier.heightIn(min = limit) else Modifier
                                forSpot -> Modifier.height(limit)
                                else -> Modifier.heightIn(max = limit)
                            }
                        )
                        .nestedScroll(scrolling)
                        .draggable(
                            rememberDraggableState { drag.by(it) }, Orientation.Vertical, enabled = more,
                            onDragStopped = { letGo(it) },
                        ),
                ) {
                    if (asked != null) Grip(tap) { asked() }
                    else {
                        // (Over the messages, for the handle's touches; and held, never lower than those.)
                        Box(Modifier.zIndex(1f).fillMaxWidth().onSizeChanged {
                            drag.least = maxOf(it.height.toFloat(), 48 * density.density)
                            drag.foldedAt = drag.least
                        }) {
                            val row: @Composable () -> Unit = {
                                if (route != null) Box(if (more) Modifier.clickable(onClick = tap) else Modifier) { route() }
                                else if (messages.size > 1 && folded && held == null) DrawerRow(
                                    "${messages.size} messages", line = false, onClick = tap,
                                    icon = { RowIcon(AppIcons.Bell, LookSoft) },
                                )
                            }
                            if (more) Grip(tap, row)
                            else Column { Spacer(Modifier.height(4.dp)); row() }
                        }
                        // All of it when open, or being opened by a finger.
                        val all = open || held != null
                        val shown = if (all || (route == null && messages.size == 1)) messages else messages.filter { it.id == peek }
                        if (all || shown.isNotEmpty()) Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState())) {
                            if (all) routeMore?.invoke()
                            shown.forEachIndexed { i, m ->
                                // Nothing above the first one to set it apart from.
                                CompositionLocalProvider(LocalFirstRow provides (i == 0 && route == null)) { m.content() }
                            }
                        }
                    }
                }
            }
            if (timeline != null) Column(Modifier.onSizeChanged { timelineH = it.height }) {
                if (kind.isEmpty() && alarms == null) Spacer(Modifier.height(8.dp))
                timeline()
            }
            Spacer(Modifier.height(below))
        }
    }
}

/**
 * The bar at the drawer's top that says it moves, over the top of `content`. It takes a tap too:
 * 48 dp high, as Google's, though only 24 dp is kept for it, so its lower half lies over the
 * middle of what's under it. It adds no height of its own: with no `content` (messages and no
 * route) its lower half is over the first message, so there's no gap.
 */
@Composable
internal fun Grip(onTap: () -> Unit, content: @Composable () -> Unit) {
    Box(Modifier.fillMaxWidth()) {
        Column(Modifier.fillMaxWidth().padding(top = 24.dp)) { content() }
        Box(
            Modifier.matchParentSize().wrapContentSize(Alignment.TopCenter, unbounded = true).size(width = 96.dp, height = 48.dp)
                .clickable(remember { MutableInteractionSource() }, indication = null, role = Role.Button, onClick = onTap)
                .semantics { contentDescription = "Drawer size" },
        ) {
            Box(
                Modifier.align(Alignment.TopCenter).padding(top = 10.dp).size(width = 32.dp, height = 4.dp)
                    .background(tc(0xFF8B96A0), RoundedCornerShape(2.dp))
            )
        }
    }
}
