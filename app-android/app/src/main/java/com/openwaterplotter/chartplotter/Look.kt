package com.openwaterplotter.chartplotter

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.indication
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.calculateEndPadding
import androidx.compose.foundation.layout.calculateStartPadding
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.sizeIn
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

// The Android app's shared parts for the edge-to-edge design (docs/09 §9.3).
//
// Text: five of Material's sizes, all in sp, so they follow the phone's text size: headlineMedium
// (28, the helm's figures), titleLarge (22, titles and alarms), titleMedium (16, a row's main
// line), bodyMedium and labelLarge (14, its second line; buttons), labelMedium (12, the names
// under the places).

internal val LookInk get() = tc(0xFF141A21)
internal val LookSoft get() = tc(0xFF4A5560)
internal val LookLine get() = tc(0xFFDFE4E8)
internal val LookCard get() = tc(0xFFFFFFFF)
/** Red as text or an outline (turned light by dusk and night). */
internal val LookRed get() = tc(0xFFB42318)
internal val LookWhite get() = tk(0xFFFFFFFF)

/**
 * The alarm: its red, and the words on it (FR-CHT-005, #12). The night palette halves every kept
 * color, white and red alike, which would leave white on the red at about 2:1; at night the
 * words are night's brightest text (black turned around) instead, about 3.7:1 on the dark red,
 * where a night card's text is about 3.9:1. The desktop's Theme.alarmFill and alarmInk.
 */
internal val LookRedFill get() = if (Theme.ui == "night") tk(0xFF460C08) else tk(0xFFB42318)
internal val LookAlarmInk get() = if (Theme.ui == "night") tc(0xFF000000) else tk(0xFFFFFFFF)

/** Some of the edges' room: a page in two parts gives each the edges it's at. */
@Composable
internal fun PaddingValues.part(start: Boolean = true, end: Boolean = true, bottom: Boolean = true): PaddingValues {
    val direction = LocalLayoutDirection.current
    return PaddingValues(
        start = if (start) calculateStartPadding(direction) else 0.dp, top = calculateTopPadding(),
        end = if (end) calculateEndPadding(direction) else 0.dp, bottom = if (bottom) calculateBottomPadding() else 0.dp,
    )
}

/** What a finger gets (FR-UI-004's 9 mm is about 57 dp), around what's drawn smaller. */
internal val TouchSize = 56.dp
internal val RoundSize = 48.dp

/** Text this much larger than usual, and a row's buttons go under its words. */
internal const val StackFontScale = 1.5f

@Composable
internal fun stacked(): Boolean = LocalDensity.current.fontScale >= StackFontScale

/**
 * A button drawn smaller than its touch area. `content` gets the modifier that shows the press on
 * what's drawn (put it after the shape's clip and background).
 */
@Composable
internal fun TouchArea(
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    label: String? = null,
    enabled: Boolean = true,
    content: @Composable (Modifier) -> Unit,
) {
    val presses = remember { MutableInteractionSource() }
    Box(
        modifier.defaultMinSize(TouchSize, TouchSize)
            .clickable(presses, indication = null, enabled = enabled, role = Role.Button, onClick = onClick)
            .then(if (label != null) Modifier.semantics { contentDescription = label } else Modifier),
        contentAlignment = Alignment.Center,
    ) { content(Modifier.indication(presses, ripple())) }
}

/**
 * A round button over the chart: 48 dp drawn, 56 dp to touch, so a column of them needs no gaps.
 * Selected inverted: dark with a white icon.
 */
@Composable
internal fun MapButton(icon: ImageVector, label: String, onClick: () -> Unit, modifier: Modifier = Modifier, selected: Boolean = false) {
    TouchArea(onClick, modifier.size(TouchSize), label) { press ->
        Box(
            Modifier.size(RoundSize).shadow(3.dp, CircleShape).clip(CircleShape)
                .background(if (selected) tc(0xFF1E2A33) else LookCard).then(press),
            contentAlignment = Alignment.Center,
        ) { Icon(icon, contentDescription = null, Modifier.size(24.dp), tint = if (selected) tc(0xFFFFFFFF) else LookInk) }
    }
}

/** An icon to tap in the drawer (Close, the messages); `count` in a small badge. */
@Composable
internal fun DrawerIcon(icon: ImageVector, label: String, onClick: () -> Unit, modifier: Modifier = Modifier, count: Int = 0) {
    TouchArea(onClick, modifier.size(TouchSize), label) { press ->
        Box(Modifier.size(RoundSize).clip(CircleShape).then(press), contentAlignment = Alignment.Center) {
            Icon(icon, contentDescription = null, Modifier.size(24.dp), tint = LookSoft)
            if (count > 0) {
                // A count in a fixed circle: drawn in dp, not the phone's text size.
                val size = with(LocalDensity.current) { 12.dp.toSp() }
                Box(
                    Modifier.align(Alignment.TopEnd).padding(top = 4.dp, end = 4.dp).size(18.dp).background(LookInk, CircleShape),
                    contentAlignment = Alignment.Center,
                ) { Text("$count", fontSize = size, lineHeight = size, fontWeight = FontWeight.Bold, color = LookCard, maxLines = 1) }
            }
        }
    }
}

/**
 * The drawer's buttons: Main (the one to tap), Tonal (an action on a message), Plain, Stop, and
 * on the alarm's red, OnRed (white) and OutlineOnRed.
 */
internal enum class ButtonLook { Main, Tonal, Plain, Stop, OnRed, OutlineOnRed }

@Composable
internal fun DrawerButton(
    text: String, look: ButtonLook, onClick: () -> Unit, modifier: Modifier = Modifier, fill: Boolean = false, enabled: Boolean = true,
    // A small mark before the words (the tap card's "+ Route point", "Marker").
    icon: ImageVector? = null,
    // How full it is, 0 to 1, for one that presses itself when it's full. (Read as it's drawn: it
    // changes with every frame.)
    filled: (() -> Float)? = null,
) {
    val shape = RoundedCornerShape(22.dp)
    val ground: Color
    val ink: Color
    val line: Color?
    when (look) {
        ButtonLook.Main -> { ground = tk(RouteBlue); ink = LookWhite; line = null }
        ButtonLook.Tonal -> { ground = tc(0xFFE6EDFD); ink = tc(0xFF1A43B8); line = null }
        ButtonLook.Plain -> { ground = Color.Transparent; ink = LookInk; line = tc(0xFF7B8791) }
        ButtonLook.Stop -> { ground = Color.Transparent; ink = LookRed; line = LookRed }
        ButtonLook.OnRed -> { ground = LookAlarmInk; ink = LookRedFill; line = null }
        ButtonLook.OutlineOnRed -> { ground = Color.Transparent; ink = LookAlarmInk; line = LookAlarmInk }
    }
    TouchArea(onClick, if (enabled) modifier else modifier.alpha(0.4f), enabled = enabled) { press ->
        Box(
            (if (fill) Modifier.fillMaxWidth() else Modifier).heightIn(min = 44.dp).clip(shape).background(ground)
                .then(if (filled != null) Modifier.drawBehind { drawRect(ink, size = Size(size.width * filled(), size.height), alpha = 0.25f) } else Modifier)
                .then(if (line != null) Modifier.border(1.dp, line, shape) else Modifier).then(press)
                .padding(horizontal = 18.dp, vertical = 6.dp),
            contentAlignment = Alignment.Center,
        ) {
            if (icon == null) Text(text, style = MaterialTheme.typography.labelLarge, color = ink)
            else Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Icon(icon, contentDescription = null, tint = ink, modifier = Modifier.size(20.dp))
                Text(text, style = MaterialTheme.typography.labelLarge, color = ink)
            }
        }
    }
}

/** The drawer's first row: no line above it. */
internal val LocalFirstRow = compositionLocalOf { false }

/**
 * A row of the drawer: what it's about (an icon), its main line and a smaller one, and what can be
 * done (`actions`), on the right, or under the words with large text.
 */
@Composable
internal fun DrawerRow(
    title: String,
    modifier: Modifier = Modifier,
    sub: String? = null,
    line: Boolean = true,
    onClick: (() -> Unit)? = null,
    icon: @Composable () -> Unit,
    // A close (×) for a message that can be put away, said as `closeLabel`: always at the right,
    // beside the words, even when the other buttons go under them.
    onClose: (() -> Unit)? = null,
    closeLabel: String = "Close",
    actions: (@Composable RowScope.() -> Unit)? = null,
) {
    val close: @Composable () -> Unit = { if (onClose != null) DrawerIcon(AppIcons.Close, closeLabel, onClose) }
    // Words that would wrap to more than two lines beside the buttons: the buttons go under them
    // instead ("More detailed charts for here" takes four lines on a phone with large
    // text). Kept for this title and screen width, so the row doesn't flip back and forth.
    var wraps by remember(title, LocalConfiguration.current.screenWidthDp) { mutableStateOf(false) }
    val words: @Composable (Modifier) -> Unit = { m ->
        Column(m) {
            Text(
                title, style = MaterialTheme.typography.titleMedium, color = LookInk,
                onTextLayout = { if (it.lineCount > 2) wraps = true },
            )
            if (!sub.isNullOrEmpty()) Text(sub, style = MaterialTheme.typography.bodyMedium, color = LookSoft)
        }
    }
    Column(modifier.fillMaxWidth()) {
        if (line && !LocalFirstRow.current) DrawerLine()
        val row = Modifier.fillMaxWidth().then(if (onClick != null) Modifier.clickable(onClick = onClick) else Modifier)
        if (actions != null && (stacked() || wraps)) {
            Column(row.padding(start = 16.dp, end = 8.dp, top = 8.dp)) {
                Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
                    Box(Modifier.sizeIn(24.dp, 24.dp), contentAlignment = Alignment.Center) { icon() }
                    words(Modifier.weight(1f))
                    close()
                }
                Row(Modifier.padding(start = 36.dp), verticalAlignment = Alignment.CenterVertically, content = actions)
            }
        } else {
            Row(
                row.heightIn(min = 60.dp).padding(start = 16.dp, end = if (actions != null) 8.dp else 16.dp, top = 2.dp, bottom = 2.dp),
                horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically,
            ) {
                Box(Modifier.sizeIn(24.dp, 24.dp), contentAlignment = Alignment.Center) { icon() }
                words(Modifier.weight(1f).padding(vertical = 6.dp))
                if (actions != null) Row(verticalAlignment = Alignment.CenterVertically, content = actions)
                close()
            }
        }
    }
}

@Composable
internal fun DrawerLine() = Box(Modifier.fillMaxWidth().height(1.dp).background(LookLine))

/**
 * The top of what opens in the drawer: its name, an info button when there's more to say, Close.
 */
@Composable
internal fun DrawerTitle(title: String, onInfo: (() -> Unit)? = null, onClose: () -> Unit) {
    Row(Modifier.fillMaxWidth().padding(start = 16.dp, end = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(title, Modifier.weight(1f), style = MaterialTheme.typography.titleLarge, color = LookInk)
        if (onInfo != null) DrawerIcon(AppIcons.Info, "About $title", onInfo)
        DrawerIcon(AppIcons.Close, "Close", onClose)
    }
}

@Composable
internal fun RowIcon(icon: ImageVector, tint: Color, size: Dp = 24.dp) =
    Icon(icon, contentDescription = null, Modifier.size(size), tint = tint)

/** A picture to choose by, with its name: outlined in orange and ticked when it's on. */
@Composable
internal fun PictureChoice(
    name: String,
    on: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    role: Role = Role.Checkbox,
    picture: @Composable (Modifier) -> Unit,
) {
    val shape = RoundedCornerShape(14.dp)
    Column(
        modifier.clip(shape).then(
            if (role == Role.Checkbox) Modifier.toggleable(on, role = role) { onClick() }
            else Modifier.selectable(on, role = role, onClick = onClick)
        ).padding(6.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Box(Modifier.fillMaxWidth()) {
            picture(
                Modifier.fillMaxWidth().clip(shape)
                    .border(if (on) 3.dp else 1.dp, if (on) tk(0xFFEA580C) else tc(0xFF8B96A0), shape)
            )
            if (on) Box(
                Modifier.align(Alignment.TopEnd).padding(5.dp).size(20.dp).background(tk(0xFFEA580C), CircleShape),
                contentAlignment = Alignment.Center,
            ) { Icon(AppIcons.Check, contentDescription = null, Modifier.size(14.dp), tint = LookWhite) }
        }
        Text(
            name, style = MaterialTheme.typography.bodyMedium, color = LookInk,
            fontWeight = if (on) FontWeight.Medium else FontWeight.Normal,
        )
    }
}
