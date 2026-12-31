// Time zones for the clock, sun and moon tiles: the usual three, or any place's from a searchable
// list (the desktop's ZonePicker.qml). A tile keeps "" (this device's), "boat", "utc", or a zone's
// name ("Europe/Paris").
package com.openwaterplotter.chartplotter

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import java.time.ZoneId

/** "Europe/Paris" is "Paris", "America/Port_of_Spain" "Port of Spain". */
internal fun zoneCity(zone: String) = zone.substringAfterLast('/').replace('_', ' ')

internal object Zones {
    /**
     * Every place the system knows, by name: not the fixed offsets and abbreviations it also lists
     * ("Etc/GMT+5", "EST"), as UTC is a choice of its own.
     */
    val all: List<String> by lazy {
        ZoneId.getAvailableZoneIds().filter { '/' in it && !it.startsWith("Etc/") && !it.startsWith("SystemV/") }.sorted()
    }

    /** Those with `typed` anywhere in the name: a city ("new york") or a region ("pacific"). */
    fun matching(typed: String): List<String> {
        val q = typed.trim().replace(' ', '_')
        return if (q.isEmpty()) all else all.filter { it.contains(q, ignoreCase = true) }
    }
}

/** The usual zones, and one from the list (`onList` opens it); the one chosen there under them. */
@Composable
internal fun ZoneChoices(title: String, usual: List<Pair<String, String>>, chosen: String, onList: () -> Unit, onPick: (String) -> Unit) {
    val listed = usual.none { it.first == chosen }
    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        WordChoices(title, usual + (LIST to "Choose a zone"), if (listed) LIST else chosen) { if (it == LIST) onList() else onPick(it) }
        if (listed) SheetNote("${zoneCity(chosen)} (${chosen.replace('_', ' ')})")
    }
}

/** The choice that opens the list; never kept. */
private const val LIST = "pick"

/** The list of zones, with a search. */
@Composable
internal fun ZoneListDialog(chosen: String, onPick: (String) -> Unit, onBack: () -> Unit) {
    var search by remember { mutableStateOf("") }
    val shown = remember(search) { Zones.matching(search) }
    SheetPage("Time zone", onBack = onBack, top = {
        OutlinedTextField(
            search, { search = it }, singleLine = true, placeholder = { Text("Search for a city or region") }, shape = RoundedCornerShape(14.dp),
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search), modifier = Modifier.fillMaxWidth().padding(horizontal = 20.dp),
        )
    }, list = {
        if (shown.isEmpty()) item { SheetNote("None match. Try a big city in the same time zone.") }
        items(shown, key = { it }) { zone ->
            Column(
                Modifier.fillMaxWidth().heightIn(min = 56.dp).selectable(zone == chosen, role = Role.RadioButton) { onPick(zone) }
                    .padding(horizontal = 4.dp, vertical = 6.dp),
                verticalArrangement = Arrangement.Center,
            ) {
                Text(zoneCity(zone), style = MaterialTheme.typography.bodyLarge, color = LookInk)
                Text(zone.replace('_', ' '), style = MaterialTheme.typography.bodyMedium, color = LookSoft)
            }
        }
    })
}
