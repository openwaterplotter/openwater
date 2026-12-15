package com.openwaterplotter.chartplotter

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp

// Editing a dashboard (docs/10 §10.12): its tools take the menu's place, so they
// always fit, and the tiles stay where they are when it starts. Google's floating toolbar is for a
// page's own actions, with what doesn't fit behind More, and the menu isn't shown with one.
// Nothing chosen: Add, Style, More. A tile chosen: Edit (its setup), Remove. And Done, always in its place.

/**
 * A dashboard being edited, shared by its page and the tools in the menu's place.
 * (`act` is a plain field the page sets each time it's drawn, so the tools always reach the page as
 * it is now without either making the other draw again.)
 */
internal class DashEditor {
    /** Unlocked. */
    var editing by mutableStateOf(false)

    /** The tile chosen (its id, "" for none); whether it's there, and has anything to set up. */
    var picked by mutableStateOf("")
    var hasTile by mutableStateOf(false)
    var canSetUp by mutableStateOf(false)

    /**
     * The Dashboard button tapped while on the dashboard: its controls (◀ ▶ and the padlock) shown.
     * Counts the taps, so each one shows them.
     */
    var controlsAsked by mutableStateOf(0)

    /** What a tool does: "add", "style", "more", "setup", "remove" or "done". */
    var act: (String) -> Unit = {}
}

@Composable
internal fun EditTools(editor: DashEditor, column: Boolean, modifier: Modifier = Modifier) {
    val shape = RoundedCornerShape(32.dp)
    val look = modifier.shadow(4.dp, shape).clip(shape).background(LookCard).border(1.dp, LookLine, shape)
    // As much room for one, two or three of them, so Done is always in the same place (a tap for it
    // mustn't land on Remove).
    val some: @Composable () -> Unit = {
        if (editor.hasTile) {
            if (editor.canSetUp) Tool(AppIcons.Edit, "Edit", column) { editor.act("setup") }
            Tool(AppIcons.Trash, "Remove", column, LookRed) { editor.act("remove") }
        } else {
            Tool(AppIcons.ZoomIn, "Add", column) { editor.act("add") }
            Tool(AppIcons.Style, "Style", column) { editor.act("style") }
            Tool(AppIcons.More, "More", column) { editor.act("more") }
        }
    }
    val tools: @Composable () -> Unit = {
        if (column) Column(Modifier.heightIn(min = TouchSize * 3), Arrangement.SpaceEvenly) { some() }
        else Row(Modifier.widthIn(min = ToolWidth * 3), Arrangement.SpaceEvenly) { some() }
        TouchArea({ editor.act("done") }, Modifier.padding(horizontal = 4.dp), "Done") { press ->
            // Only its mark where there's no room for the word.
            val word = !column && LocalDensity.current.fontScale < 1.3f
            Row(
                Modifier.heightIn(min = RoundSize).widthIn(min = RoundSize).clip(CircleShape).background(tk(RouteBlue)).then(press)
                    .padding(horizontal = if (word) 16.dp else 12.dp),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp, Alignment.CenterHorizontally),
            ) {
                RowIcon(AppIcons.Check, LookWhite, if (word) 20.dp else 24.dp)
                if (word) Text("Done", style = MaterialTheme.typography.labelLarge, color = LookWhite, maxLines = 1, softWrap = false)
            }
        }
    }
    if (column) Column(look.width(MiniWidth).padding(vertical = 4.dp), horizontalAlignment = Alignment.CenterHorizontally) { tools() }
    else Row(look.padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) { tools() }
}

private val ToolWidth = 68.dp

@Composable
private fun Tool(icon: ImageVector, name: String, column: Boolean, ink: Color = LookInk, onClick: () -> Unit) {
    // Down the side there's less room for the names to grow.
    val size = if (column) minOf(nameSize(), 14.dp) else nameSize()
    val sp = with(LocalDensity.current) { size.toSp() }
    val line = with(LocalDensity.current) { (size * 4 / 3).toSp() }
    Column(
        Modifier.heightIn(min = TouchSize).widthIn(min = if (column) MiniWidth else ToolWidth).clip(RoundedCornerShape(16.dp))
            .clickable(role = Role.Button, onClick = onClick).padding(horizontal = if (column) 0.dp else 6.dp, vertical = 3.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(2.dp, Alignment.CenterVertically),
    ) {
        RowIcon(icon, ink)
        Text(name, fontSize = sp, lineHeight = line, fontWeight = FontWeight.Medium, letterSpacing = androidx.compose.ui.unit.TextUnit(0f, androidx.compose.ui.unit.TextUnitType.Sp), color = ink, maxLines = 1, softWrap = false)
    }
}

/** More: the dashboard itself, in a card above the tools. */
@Composable
internal fun DashMoreCard(
    name: String, canHide: Boolean, onRename: () -> Unit, onNew: () -> Unit, onHide: () -> Unit, onClose: () -> Unit, modifier: Modifier = Modifier,
) {
    Surface(shape = RoundedCornerShape(20.dp), color = LookCard, shadowElevation = 8.dp, modifier = modifier.widthIn(max = 380.dp)) {
        Column(Modifier.fillMaxWidth()) {
            DrawerTitle(name, onClose = onClose)
            DrawerRow("Rename", onClick = onRename, icon = { RowIcon(AppIcons.Edit, LookSoft) })
            DrawerRow("New dashboard", onClick = onNew, icon = { RowIcon(AppIcons.ZoomIn, LookSoft) })
            // Not the last one shown.
            if (canHide) DrawerRow("Hide", sub = "Bring it back in Storage", onClick = onHide, icon = { RowIcon(AppIcons.Hide, LookSoft) })
        }
    }
}

/** A tile just removed, and Undo (Google's snackbar). */
@Composable
internal fun RemovedNote(name: String, onUndo: () -> Unit, modifier: Modifier = Modifier) {
    Surface(shape = RoundedCornerShape(12.dp), color = tk(0xFF1E2A33), shadowElevation = 6.dp, modifier = modifier.widthIn(max = 560.dp)) {
        Row(Modifier.fillMaxWidth().heightIn(min = TouchSize).padding(start = 16.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(
                "$name removed", Modifier.weight(1f).semantics { liveRegion = LiveRegionMode.Polite },
                style = MaterialTheme.typography.titleMedium, color = LookWhite, maxLines = 2, overflow = TextOverflow.Ellipsis,
            )
            Box(
                Modifier.heightIn(min = TouchSize).clickable(role = Role.Button, onClick = onUndo).padding(horizontal = 20.dp),
                contentAlignment = Alignment.Center,
            ) { Text("Undo", style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold, color = tk(0xFFF5A04A)) }
        }
    }
}

/** A sheet from the bottom (Google's), for choosing from pictures. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun DashDrawer(onClose: () -> Unit, content: @Composable ColumnScope.() -> Unit) {
    ModalBottomSheet(
        onDismissRequest = onClose,
        containerColor = LookCard,
        contentColor = LookInk,
        scrimColor = Color.Black.copy(alpha = 0.45f),
        dragHandle = {
            Box(Modifier.padding(top = 10.dp, bottom = 10.dp).size(width = 32.dp, height = 4.dp).background(tc(0xFF8B96A0), RoundedCornerShape(2.dp))
                .semantics { contentDescription = "Sheet size" })
        },
        content = content,
    )
}
