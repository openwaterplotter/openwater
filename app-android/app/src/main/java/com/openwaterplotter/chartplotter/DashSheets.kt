package com.openwaterplotter.chartplotter

import android.os.Build
import android.view.WindowManager
import androidx.compose.animation.animateContentSize
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.calculateEndPadding
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.systemBars
import androidx.compose.foundation.layout.union
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.input.nestedscroll.NestedScrollConnection
import androidx.compose.ui.input.nestedscroll.NestedScrollSource
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.layout
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.Velocity
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.compose.ui.window.DialogWindowProvider
import androidx.core.graphics.drawable.toDrawable
import androidx.core.view.WindowCompat
import kotlinx.coroutines.delay
import kotlin.math.roundToInt
import org.json.JSONObject

// A dashboard's Style and a tile's setup (docs/10 §10.12): a sheet at the
// bottom, or at the side of a wide screen, with the dashboard in plain view beside it, changing as
// it's styled. It's one window for the whole of a step's flow (the values to choose from, then the
// tile's setup), so a tap that moves on to the next step can't also land in a new window.

/** How wide a sheet at the side is; 0 where it's at the bottom (upright, or a narrow window). */
@Composable
internal fun sideSheetWidth(): Dp {
    val window = LocalWindowInfo.current.containerSize
    return with(LocalDensity.current) {
        val w = window.width.toDp()
        if (w >= 600.dp && window.width > window.height) minOf(400.dp, w / 2) else 0.dp
    }
}

/**
 * Where the sheet is, for what's in it: at the side, or with little height (a phone on its side
 * with its keyboard).
 */
private class SheetPlace(val side: Boolean, val short: Boolean)
private val LocalSheetPlace = compositionLocalOf { SheetPlace(side = false, short = false) }

/** How much of the screen's height the sheet takes at most, until it's dragged up. */
private const val OpenPart = 0.63f

/**
 * In a Dialog: its window as big as the screen, with nothing dimmed behind it. `lightTop`,
 * `lightBottom`: it's light behind the clock and icons, and behind Android's bar at the bottom.
 */
@Composable
internal fun EdgeToEdgeWindow(lightTop: Boolean, lightBottom: Boolean) {
    val view = LocalView.current
    SideEffect {
        (view.parent as? DialogWindowProvider)?.window?.let { w ->
            w.clearFlags(WindowManager.LayoutParams.FLAG_DIM_BEHIND)
            w.setWindowAnimations(0)
            w.setLayout(WindowManager.LayoutParams.MATCH_PARENT, WindowManager.LayoutParams.MATCH_PARENT)
            if (Build.VERSION.SDK_INT >= 30) w.attributes = w.attributes.apply {
                layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS
            }
            // Nothing painted behind the phone's bars: what's shown reaches the edges.
            // (Without this flag, a window as big as the screen gets solid black ones.)
            w.addFlags(WindowManager.LayoutParams.FLAG_DRAWS_SYSTEM_BAR_BACKGROUNDS)
            @Suppress("DEPRECATION")
            if (Build.VERSION.SDK_INT < 30) w.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE)
            @Suppress("DEPRECATION")
            w.statusBarColor = android.graphics.Color.TRANSPARENT
            @Suppress("DEPRECATION")
            w.navigationBarColor = android.graphics.Color.TRANSPARENT
            w.isStatusBarContrastEnforced = false
            w.isNavigationBarContrastEnforced = false
            w.setBackgroundDrawable(android.graphics.Color.TRANSPARENT.toDrawable())
            val bars = WindowCompat.getInsetsController(w, view)
            bars.isAppearanceLightStatusBars = lightTop
            bars.isAppearanceLightNavigationBars = lightBottom
        }
    }
}

/**
 * The sheet's window. `side`: how wide it is at the side, or 0 for the bottom. `keeps`: it holds
 * changes not saved yet, so neither a tap beside it nor a drag closes it (the dashboard looks
 * like it can be touched). `lightTop`: the dashboard is light behind the clock and icons, also
 * as its colors are changed. `alarm`: the boat's alarm, shown clear of it. For each step's first
 * moment it takes no touch, so the tap that opened it doesn't also choose in it.
 */
@Composable
internal fun EditSheet(
    step: String, side: Dp, keeps: Boolean, lightTop: Boolean, onDismiss: () -> Unit, alarm: (@Composable () -> Unit)?, content: @Composable () -> Unit,
) {
    var ready by remember(step) { mutableStateOf(false) }
    LaunchedEffect(step) { delay(350); ready = true }
    Dialog(
        onDismissRequest = { if (ready) onDismiss() },
        properties = DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false, dismissOnClickOutside = false),
    ) {
        EdgeToEdgeWindow(lightTop, LookCard.luminance() > 0.5f)
        val enter = remember { Animatable(1f) }
        LaunchedEffect(Unit) { enter.animateTo(0f, tween(250)) }
        val insets = WindowInsets.systemBars.union(WindowInsets.displayCutout)
        val room = insets.asPaddingValues()
        val density = LocalDensity.current
        val whole = with(density) { LocalWindowInfo.current.containerSize.height.toDp() }
        Box(Modifier.fillMaxSize()) {
            // Beside the sheet.
            Box(
                Modifier.fillMaxSize().then(
                    if (keeps) Modifier
                    else Modifier.pointerInput(ready, onDismiss) { detectTapGestures { if (ready) onDismiss() } }
                        .semantics { contentDescription = "Close"; onClick { onDismiss(); true } }
                )
            )
            BoxWithConstraints(Modifier.fillMaxSize().imePadding()) {
                val most = maxHeight - room.calculateTopPadding()
                val place = SheetPlace(side > 0.dp, short = most < 300.dp)
                val alarmBox: @Composable (Modifier) -> Unit = { m ->
                    if (alarm != null) Surface(
                        shape = RoundedCornerShape(20.dp), color = LookRedFill, shadowElevation = 8.dp, modifier = m.padding(12.dp).widthIn(max = 560.dp),
                    ) { alarm() }
                }
                CompositionLocalProvider(LocalSheetPlace provides place) {
                    if (place.side) {
                        val end = room.calculateEndPadding(LocalLayoutDirection.current)
                        alarmBox(
                            Modifier.align(Alignment.BottomStart)
                                .windowInsetsPadding(insets.only(WindowInsetsSides.Start + WindowInsetsSides.Bottom)).padding(end = side + end)
                        )
                        // (Below the clock and icons, which are in the dashboard's colors.)
                        Surface(
                            shape = RoundedCornerShape(topStart = 28.dp, bottomStart = 28.dp), color = LookCard, contentColor = LookInk, shadowElevation = 8.dp,
                            border = BorderStroke(1.dp, LookLine),
                            modifier = Modifier.align(Alignment.TopEnd).padding(top = room.calculateTopPadding()).width(side + end).fillMaxHeight()
                                .graphicsLayer { translationX = enter.value * size.width },
                        ) {
                            Box(Modifier.windowInsetsPadding(insets.only(WindowInsetsSides.End + WindowInsetsSides.Bottom)).padding(top = 8.dp)) { content() }
                        }
                    } else {
                        Column(
                            Modifier.align(Alignment.BottomCenter).padding(top = room.calculateTopPadding() + 8.dp).widthIn(max = 640.dp),
                            horizontalAlignment = Alignment.CenterHorizontally,
                        ) {
                            // What has no weight is measured first, so the alarm is
                            // always all there, and the sheet gets what's left.
                            alarmBox(Modifier)
                            Surface(
                                shape = RoundedCornerShape(topStart = 28.dp, topEnd = 28.dp), color = LookCard, contentColor = LookInk, shadowElevation = 8.dp,
                                border = BorderStroke(1.dp, LookLine),
                                modifier = Modifier.weight(1f, fill = false).graphicsLayer { translationY = enter.value * size.height },
                            ) {
                                BottomSheet(step, whole * OpenPart, keeps, { if (ready) onDismiss() }) {
                                    Box(Modifier.windowInsetsPadding(insets.only(WindowInsetsSides.Horizontal + WindowInsetsSides.Bottom))) { content() }
                                }
                            }
                        }
                    }
                }
            }
            if (!ready) Box(Modifier.fillMaxSize().pointerInput(step) {
                awaitPointerEventScope { while (true) awaitPointerEvent(PointerEventPass.Initial).changes.forEach { it.consume() } }
            })
        }
    }
}

/**
 * The sheet at the bottom: as tall as what's in it, up to `openMax`; dragged up by any part of it,
 * or by a tap on its handle, up to all the height there is. Down closes it, unless it `keeps`
 * changes. (The gestures and where it stops are the chart's drawer's: Drawer.kt.)
 */
@Composable
private fun BottomSheet(step: String, openMax: Dp, keeps: Boolean, onClose: () -> Unit, content: @Composable () -> Unit) {
    val drag = remember { DrawerDrag() }
    // (Kept from step to step, as the gestures below are: they'd go on changing an old one.)
    var full by remember { mutableStateOf(false) }
    LaunchedEffect(step) { drag.height = null; full = false }
    val density = LocalDensity.current
    drag.least = 48 * density.density
    drag.foldedAt = 0f
    val close by rememberUpdatedState { if (!keeps) onClose() }
    fun letGo(velocity: Float) {
        when (with(density) { drag.settle(velocity, MovingSpeed.toPx(), PastStop.toPx(), OneStop.toPx()) }) {
            DrawerStop.Folded -> { full = false; close() }
            DrawerStop.Open -> full = false
            DrawerStop.Full -> full = true
            null -> {}
        }
    }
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
    val held = drag.height
    Column(
        Modifier.fillMaxWidth()
            .onSizeChanged { drag.now = it.height.toFloat() }
            .animateContentSize(if (held != null) snap<IntSize>() else spring(stiffness = Spring.StiffnessMediumLow))
            .layout { measurable, limits ->
                val it = measurable.measure(limits)
                val open = minOf(openMax.toPx(), limits.maxHeight.toFloat())
                val most = held ?: if (full) limits.maxHeight.toFloat() else open
                // Shorter than it could be: that's all there is in it.
                drag.fullAt = if (it.height < most - 1) it.height.toFloat() else limits.maxHeight.toFloat()
                drag.openAt = minOf(open, drag.fullAt)
                layout(it.width, it.height) { it.place(0, 0) }
            }
            .then(
                if (held != null) Modifier.heightIn(max = with(density) { held.toDp() })
                else if (full) Modifier else Modifier.heightIn(max = openMax)
            )
            .nestedScroll(scrolling)
            .draggable(rememberDraggableState { drag.by(it) }, Orientation.Vertical, onDragStopped = { letGo(it) }),
    ) {
        Grip({ full = !full && drag.fullAt - drag.openAt > with(density) { OneStop.toPx() } }, content)
    }
}

/**
 * What's in the sheet: its title, with Back (`onBack`) or Close (`onClose`), what stays at the top
 * (`top`: tabs, a search), what scrolls (`content`, or a long `list`, made row by row as it comes
 * into view), and what stays at the bottom (`foot`).
 */
@Composable
internal fun SheetPage(
    title: String, onClose: (() -> Unit)? = null, onBack: (() -> Unit)? = null, top: (@Composable () -> Unit)? = null,
    foot: (@Composable () -> Unit)? = null, part: String = "", list: (LazyListScope.() -> Unit)? = null, content: @Composable ColumnScope.() -> Unit = {},
) {
    val place = LocalSheetPlace.current
    Column(Modifier.fillMaxWidth().semantics { paneTitle = title }) {
        // (With hardly any height, and Cancel below, what's typed needs the room more.)
        if (!place.short || foot == null) Row(
            Modifier.fillMaxWidth().padding(start = if (onBack != null) 4.dp else 20.dp, end = 4.dp), verticalAlignment = Alignment.CenterVertically,
        ) {
            if (onBack != null) DrawerIcon(AppIcons.Back, "Back", onBack)
            Text(
                title, Modifier.weight(1f), style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.Medium, color = LookInk,
                maxLines = 2, overflow = TextOverflow.Ellipsis,
            )
            if (onClose != null) DrawerIcon(AppIcons.Close, "Close", onClose)
        }
        top?.invoke()
        // Each tab starts at its top.
        key(part) {
            if (list != null) LazyColumn(
                Modifier.weight(1f, fill = place.side).fillMaxWidth(), contentPadding = PaddingValues(horizontal = 20.dp, vertical = 16.dp), content = list,
            ) else Column(
                Modifier.weight(1f, fill = place.side).fillMaxWidth().verticalScroll(rememberScrollState()).padding(horizontal = 20.dp, vertical = 16.dp),
                verticalArrangement = Arrangement.spacedBy(18.dp), content = content,
            )
        }
        if (foot != null) {
            DrawerLine()
            foot()
        }
    }
}

/** A tile's setup: its settings, and Cancel and Save always in view. Close is Cancel. */
@Composable
internal fun SetupPage(title: String, onSave: () -> Unit, onCancel: () -> Unit, canSave: Boolean = true, content: @Composable ColumnScope.() -> Unit) {
    SheetPage(title, onClose = onCancel, foot = { SheetFoot(onSave, onCancel, canSave) }, content = content)
}

@Composable
internal fun SheetFoot(onSave: () -> Unit, onCancel: () -> Unit, canSave: Boolean = true) {
    Row(Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 4.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        DrawerButton("Cancel", ButtonLook.Plain, onCancel, Modifier.weight(1f), fill = true)
        DrawerButton("Save", ButtonLook.Main, onSave, Modifier.weight(1f), fill = true, enabled = canSave)
    }
}

/**
 * Google's tabs: the one chosen underlined. They share the width; where they don't fit, they
 * scroll sideways. A name is never broken.
 */
@Composable
internal fun SheetTabs(tabs: List<Pair<String, String>>, chosen: String, onPick: (String) -> Unit) {
    val ink = tc(0xFF1A43B8)
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        val room = constraints.maxWidth
        Layout(
            modifier = Modifier.horizontalScroll(rememberScrollState()).selectableGroup(),
            content = {
                for ((id, name) in tabs) {
                    val on = id == chosen
                    val view = remember { BringIntoViewRequester() }
                    LaunchedEffect(on) { if (on) view.bringIntoView() }
                    Box(
                        Modifier.heightIn(min = 52.dp).bringIntoViewRequester(view).selectable(on, role = Role.Tab) { onPick(id) }
                            .drawBehind {
                                if (on) drawRoundRect(
                                    ink, Offset(14.dp.toPx(), size.height - 3.dp.toPx()), Size(size.width - 28.dp.toPx(), 3.dp.toPx()), CornerRadius(1.5.dp.toPx()),
                                )
                            }.padding(horizontal = 14.dp),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(
                            name, style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.Medium,
                            color = if (on) ink else LookSoft, maxLines = 1, softWrap = false,
                        )
                    }
                }
            },
        ) { items, limits ->
            val widths = items.map { it.maxIntrinsicWidth(limits.maxHeight) }
            val spare = maxOf(0, room - widths.sum()) / maxOf(1, items.size)
            val placed = items.mapIndexed { i, m -> m.measure(limits.copy(minWidth = widths[i] + spare, maxWidth = widths[i] + spare, minHeight = 0)) }
            layout(placed.sumOf { it.width }, placed.maxOf { it.height }) {
                var x = 0
                placed.forEach { it.place(x, 0); x += it.width }
            }
        }
    }
    DrawerLine()
}

/** The name of a setting, above its choices. */
@Composable
internal fun SheetLabel(text: String) =
    Text(text, style = MaterialTheme.typography.bodyMedium, fontWeight = FontWeight.Medium, color = LookSoft)

@Composable
internal fun SheetNote(text: String) = Text(text, style = MaterialTheme.typography.bodyMedium, color = LookSoft)

/** One of several, by pictures: `across` in a row (two with very large text). */
@Composable
internal fun PictureChoices(
    title: String, choices: List<Pair<String, String>>, chosen: String, across: Int, onPick: (String) -> Unit,
    picture: @Composable (String, Modifier) -> Unit,
) {
    val columns = if (stacked()) minOf(across, 2) else across
    Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
        SheetLabel(title)
        // (PictureChoice has 6 dp around it.)
        Column(Modifier.layoutWider(6.dp).selectableGroup()) {
            for (row in choices.chunked(columns)) Row {
                for ((id, name) in row) PictureChoice(name, id == chosen, { onPick(id) }, Modifier.weight(1f), Role.RadioButton) { picture(id, it) }
                repeat(columns - row.size) { Spacer(Modifier.weight(1f)) }
            }
        }
    }
}

/** `by` wider on both sides than its room, so what has its own margin lines up with the rest. */
private fun Modifier.layoutWider(by: Dp) = layout { measurable, limits ->
    val more = by.roundToPx()
    val it = measurable.measure(limits.copy(minWidth = 0, maxWidth = limits.maxWidth + 2 * more))
    layout(it.width - 2 * more, it.height) { it.place(-more, 0) }
}

/** One of several, in words: for what a picture can't show. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun WordChoices(title: String, choices: List<Pair<String, String>>, chosen: String, onPick: (String) -> Unit) {
    Column {
        SheetLabel(title)
        FlowRow(Modifier.selectableGroup(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            for ((id, name) in choices) GroupChip(name, id == chosen) { onPick(id) }
        }
    }
}

/** Left, center or right: Google's joined buttons, with the usual icons. */
@Composable
internal fun AlignChoice(title: String, chosen: String, onPick: (String) -> Unit) {
    val name: @Composable (Modifier) -> Unit = { Text(title, it, style = MaterialTheme.typography.bodyLarge, color = LookInk) }
    val buttons: @Composable (Modifier) -> Unit = { m ->
        Row(m.selectableGroup()) {
            for ((i, c) in listOf(
                Triple("left", "Left", AppIcons.AlignLeft), Triple("center", "Center", AppIcons.AlignCenter), Triple("right", "Right", AppIcons.AlignRight),
            ).withIndex()) {
                val (id, words, icon) = c
                val on = id == chosen
                val shape = when (i) {
                    0 -> RoundedCornerShape(topStart = 24.dp, bottomStart = 24.dp)
                    2 -> RoundedCornerShape(topEnd = 24.dp, bottomEnd = 24.dp)
                    else -> RoundedCornerShape(0.dp)
                }
                Box(
                    Modifier.weight(1f).heightIn(min = TouchSize).clip(shape).background(if (on) tc(0xFFE6EDFD) else LookCard)
                        .border(1.dp, tc(0xFF7B8791), shape).selectable(on, role = Role.RadioButton) { onPick(id) }
                        .semantics { contentDescription = "$title: $words" },
                    contentAlignment = Alignment.Center,
                ) { RowIcon(icon, if (on) tc(0xFF1A43B8) else LookInk) }
            }
        }
    }
    if (stacked()) Column(verticalArrangement = Arrangement.spacedBy(4.dp)) { name(Modifier); buttons(Modifier.fillMaxWidth()) }
    else Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        name(Modifier.widthIn(min = 84.dp))
        buttons(Modifier.weight(1f))
    }
}

/**
 * A slider and its value (`text`), from `low` to `high` by `step`: `onSet` with each one it
 * reaches, as it's dragged.
 */
@Composable
internal fun SheetSlider(title: String, value: Int, low: Int, high: Int, step: Int = 1, text: (Int) -> String = { "$it" }, onSet: (Int) -> Unit) {
    // Where the finger is, until it's let go: it moves smoothly, between the steps too.
    var at by remember { mutableFloatStateOf(Float.NaN) }
    fun near(v: Float) = (low + ((v - low) / step).roundToInt() * step).coerceIn(low, high)
    val shown = if (at.isNaN()) value else near(at)
    Column {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            Text(title, Modifier.weight(1f), style = MaterialTheme.typography.bodyLarge, color = LookInk)
            Text(text(shown), style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.Bold, color = LookInk)
        }
        Slider(
            if (at.isNaN()) value.toFloat() else at,
            onValueChange = { v ->
                val from = shown
                at = v
                if (near(v) != from) onSet(near(v))
            },
            onValueChangeFinished = { at = Float.NaN },
            modifier = Modifier.semantics { contentDescription = title },
            valueRange = low.toFloat()..high.toFloat(),
            colors = SliderDefaults.colors(thumbColor = tk(0xFFEA580C), activeTrackColor = tk(0xFFEA580C), inactiveTrackColor = LookLine),
        )
    }
}

/** A number changed a step at a time, for those a slider is too coarse for. */
@Composable
internal fun SheetStepper(title: String, text: String, onLess: () -> Unit, onMore: () -> Unit) {
    Column {
        SheetLabel(title)
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            for (more in listOf(false, true)) {
                if (more) Text(
                    text, Modifier.widthIn(min = 96.dp), style = MaterialTheme.typography.titleLarge, color = LookInk,
                    textAlign = androidx.compose.ui.text.style.TextAlign.Center,
                )
                TouchArea(if (more) onMore else onLess, label = "$title: " + if (more) "more" else "less") { press ->
                    Box(
                        Modifier.widthIn(min = RoundSize).heightIn(min = RoundSize).clip(androidx.compose.foundation.shape.CircleShape)
                            .background(tc(0xFFE6EDFD)).then(press),
                        contentAlignment = Alignment.Center,
                    ) { RowIcon(if (more) AppIcons.ZoomIn else AppIcons.ZoomOut, tc(0xFF1A43B8)) }
                }
            }
        }
    }
}

/** What a tile shows, and a tap to choose another. */
@Composable
internal fun ShowsRow(name: String, value: JSONObject?, named: Boolean, onChange: () -> Unit) {
    val shape = RoundedCornerShape(14.dp)
    Row(
        Modifier.fillMaxWidth().heightIn(min = 64.dp).clip(shape).border(1.dp, tc(0xFF7B8791), shape)
            .clickable(role = Role.Button, onClickLabel = "Change", onClick = onChange).padding(PaddingValues(start = 16.dp, end = 12.dp, top = 8.dp, bottom = 8.dp)),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text("Shows", style = MaterialTheme.typography.labelMedium, color = LookSoft)
            Text(name, style = MaterialTheme.typography.titleMedium, color = LookInk)
            SourceLine(value, named = named)
        }
        RowIcon(AppIcons.Next, LookSoft)
    }
}

/** One line typed; `empty` is what's shown for it when it's left empty. Enter saves. */
@Composable
internal fun SheetField(title: String, text: String, empty: String, max: Int, onSave: () -> Unit, onChange: (String) -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        SheetLabel(title)
        OutlinedTextField(
            text, { onChange(it.take(max)) }, Modifier.fillMaxWidth().semantics { contentDescription = title }, singleLine = true,
            placeholder = if (empty.isEmpty()) null else ({ Text(empty, maxLines = 1, overflow = TextOverflow.Ellipsis) }),
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done), keyboardActions = KeyboardActions(onDone = { onSave() }),
            shape = RoundedCornerShape(14.dp),
        )
    }
}

@Composable
internal fun SheetSwitch(title: String, note: String, on: Boolean, onChange: (Boolean) -> Unit) {
    Row(
        Modifier.fillMaxWidth().heightIn(min = TouchSize).toggleable(on, role = Role.Switch, onValueChange = onChange),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Column(Modifier.weight(1f)) {
            Text(title, style = MaterialTheme.typography.bodyLarge, color = LookInk)
            if (note.isNotEmpty()) SheetNote(note)
        }
        Switch(checked = on, onCheckedChange = null, colors = switchColors())
    }
}
