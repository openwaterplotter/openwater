package com.openwaterplotter.chartplotter

import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.systemBars
import androidx.compose.foundation.layout.union
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONObject

// About > Open-source software (NFR-MNT-006): every library in the app and its licence's text, from
// notices.json (made by tools/make-notices.py and carried in the app: no internet needed).

private class Notice(val name: String, val license: String, val url: String, val note: String, val texts: List<Int>)
private class NoticeGroup(val title: String, val items: List<Notice>)

/** `texts`: each in paragraphs, as some are long: only those in view are laid out. */
private class Notices(val groups: List<NoticeGroup>, val texts: List<List<String>>)

private fun readNotices(context: Context): Notices {
    val o = JSONObject(context.assets.open("notices.json").use { it.readBytes().decodeToString() })
    val t = o.getJSONArray("texts")
    return Notices(
        o.getJSONArray("groups").objects().map { g ->
            NoticeGroup(g.getString("title"), g.getJSONArray("items").objects().map { i ->
                val n = i.getJSONArray("texts")
                Notice(i.getString("name"), i.getString("license"), i.optString("url"), i.optString("note"), List(n.length()) { n.getInt(it) })
            })
        },
        List(t.length()) { t.getString(it).split("\n\n") },
    )
}

@Composable
internal fun LicensesScreen(onClose: () -> Unit) {
    val context = LocalContext.current
    val notices by produceState<Notices?>(null) {
        value = withContext(Dispatchers.IO) { runCatching { readNotices(context) }.getOrDefault(Notices(emptyList(), emptyList())) }
    }
    var open by remember { mutableStateOf<Notice?>(null) }
    // The list stays where it was, behind a licence.
    val list = rememberLazyListState()
    fun back() = if (open != null) open = null else onClose()
    Dialog(
        onDismissRequest = { back() },
        properties = DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false, dismissOnClickOutside = false),
    ) {
        val light = LookCard.luminance() > 0.5f
        EdgeToEdgeWindow(light, light)
        val title = open?.name ?: "Open-source software"
        Box(
            Modifier.fillMaxSize().background(LookCard).windowInsetsPadding(WindowInsets.systemBars.union(WindowInsets.displayCutout)),
            contentAlignment = Alignment.TopCenter,
        ) {
            Column(Modifier.widthIn(max = 840.dp).fillMaxSize().semantics { paneTitle = title }) {
                Row(Modifier.fillMaxWidth().padding(start = 4.dp, end = 16.dp), verticalAlignment = Alignment.CenterVertically) {
                    DrawerIcon(AppIcons.Back, "Back", { back() })
                    Text(
                        title, Modifier.weight(1f).semantics { heading() }, style = MaterialTheme.typography.titleLarge, color = LookInk,
                        maxLines = 2, overflow = TextOverflow.Ellipsis,
                    )
                }
                DrawerLine()
                val all = notices
                val one = open
                when {
                    all == null -> {}
                    all.groups.isEmpty() -> Text(
                        "The list can't be read. It's also available from info@openwaterplotter.com.",
                        Modifier.padding(20.dp), style = MaterialTheme.typography.bodyLarge, color = LookInk,
                    )
                    one != null -> NoticeText(one, all.texts)
                    else -> LazyColumn(state = list, contentPadding = PaddingValues(bottom = 24.dp)) {
                        item {
                            Text(
                                "OpenWater is made with this software. Each part keeps its own license. Tap one to read it.",
                                Modifier.padding(horizontal = 20.dp, vertical = 12.dp), style = MaterialTheme.typography.bodyLarge, color = LookInk,
                            )
                        }
                        for (g in all.groups) {
                            item {
                                Text(
                                    g.title, Modifier.padding(start = 20.dp, end = 20.dp, top = 16.dp, bottom = 4.dp).semantics { heading() },
                                    style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold, color = LookInk,
                                )
                            }
                            items(g.items) { n ->
                                Column(
                                    Modifier.fillMaxWidth().heightIn(min = TouchSize).clickable(role = Role.Button) { open = n }
                                        .padding(horizontal = 20.dp, vertical = 8.dp),
                                ) {
                                    Text(n.name, style = MaterialTheme.typography.bodyLarge, color = LookInk)
                                    Text(n.license, style = MaterialTheme.typography.bodyMedium, color = LookSoft)
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun NoticeText(n: Notice, texts: List<List<String>>) {
    val paragraphs = remember(n) {
        buildList {
            if (n.note.isNotEmpty()) add(n.note)
            add("License: ${n.license}")
            if (n.url.isNotEmpty()) add(n.url)
            for (i in n.texts) addAll(texts.getOrElse(i) { emptyList() })
        }
    }
    SelectionContainer {
        LazyColumn(contentPadding = PaddingValues(start = 20.dp, end = 20.dp, top = 12.dp, bottom = 24.dp)) {
            items(paragraphs) { p ->
                Text(p, Modifier.fillMaxWidth().padding(bottom = 12.dp), style = MaterialTheme.typography.bodyMedium, color = LookInk)
            }
        }
    }
}

/** The privacy policy, on the website (the Play Store wants it reached from the app, too). */
internal fun openPrivacyPolicy(context: Context) {
    runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse("https://openwaterplotter.com/privacy/"))) }
}
