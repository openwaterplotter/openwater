package com.openwaterplotter.chartplotter

import android.Manifest
import android.app.Activity
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.location.LocationManager
import android.os.Build
import android.provider.Settings
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBars
import androidx.compose.foundation.layout.union
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import kotlinx.coroutines.delay
import org.json.JSONObject
import java.io.File

// First run (FR-UI-008; docs/09 §9.3): the safety notice, what
// Android will ask and why, where the position comes from and the boat's connection, keeping the
// screen on, and charts with mobile data. Only a new install gets them all; whoever used the app
// before gets the notice, once (the core's setting app.notice_accepted).

/**
 * Which step setting up is at: 1 to 5, or 0 when it's done. Kept on the device, so it goes on from
 * there if the app is closed part way.
 */
internal object FirstRun {
    private const val STEP = "step"
    var step by mutableIntStateOf(0)
        private set

    /**
     * Set up, yet this device never asked for location and notifications: a device restored from
     * a backup (settings.db comes back, the first run's progress doesn't). Its Allow step is
     * shown once, on its own.
     */
    var allowAlone by mutableStateOf(false)
        private set

    private fun prefs(context: Context) = context.getSharedPreferences("first_run", Context.MODE_PRIVATE)

    /**
     * Before the core makes its settings file: a new install has none. Written at once, as the
     * file will be there from now on.
     */
    fun decide(context: Context) {
        val p = prefs(context)
        if (!p.contains(STEP)) p.edit().putInt(STEP, if (File(context.filesDir, "settings.db").exists()) 0 else 1).commit()
        step = p.getInt(STEP, 0)
        allowAlone = step == 0 && !askedOnThisDevice(context) && permissionsWanted(context).isNotEmpty()
    }

    fun allowDone() {
        allowAlone = false
    }

    fun go(context: Context, to: Int) {
        step = to
        prefs(context).edit().putInt(STEP, to).apply()
    }
}

/**
 * What Android has to be asked for and hasn't given. Approximate location given is an answer:
 * the user chose it over precise, so precise isn't asked for again.
 */
internal fun permissionsWanted(context: Context): List<String> {
    val has = { p: String -> context.checkSelfPermission(p) == PackageManager.PERMISSION_GRANTED }
    return buildList {
        if (!has(Manifest.permission.ACCESS_COARSE_LOCATION)) {
            add(Manifest.permission.ACCESS_FINE_LOCATION)
            add(Manifest.permission.ACCESS_COARSE_LOCATION)
        }
        if (Build.VERSION.SDK_INT >= 33 && !has(Manifest.permission.POST_NOTIFICATIONS)) {
            add(Manifest.permission.POST_NOTIFICATIONS)
        }
    }
}

/**
 * Start the service, or have it look again at what it may use and what's on (the GPS). Called
 * with the app on screen; the service becomes a foreground one (with its notification) only
 * when something needs it off screen (CoreService.lookAtBackground).
 */
internal fun startCoreService(context: Context) {
    context.startService(Intent(context, CoreService::class.java))
}

/** This device's own GPS: whether it has one, the app may use it, and Android's Location is on. */
private data class OwnGps(val has: Boolean, val allowed: Boolean, val on: Boolean)

private fun ownGps(context: Context) = OwnGps(
    context.packageManager.hasSystemFeature(PackageManager.FEATURE_LOCATION_GPS),
    context.checkSelfPermission(Manifest.permission.ACCESS_FINE_LOCATION) == PackageManager.PERMISSION_GRANTED,
    context.getSystemService(LocationManager::class.java)?.isProviderEnabled(LocationManager.GPS_PROVIDER) == true,
)

/**
 * `notice`: the safety notice is to be accepted, whatever the step. `state`: what the core says of
 * the connections (as Settings has). `alarm`: the boat's alarm while there's one, which these
 * screens mustn't hide.
 */
@Composable
internal fun StartScreens(
    notice: Boolean, state: JSONObject, settings: JSONObject, prefs: ChartPrefs, phone: Boolean, send: (JSONObject) -> Unit,
    alarm: (@Composable () -> Unit)?, onAccept: () -> Unit, onCharts: () -> Unit,
) {
    val context = LocalContext.current
    val step = if (notice) 1 else if (FirstRun.step == 0 && FirstRun.allowAlone) 2 else FirstRun.step
    var connecting by remember { mutableStateOf(false) }
    if (step != 3 && connecting) connecting = false
    fun go(to: Int) = FirstRun.go(context, to)
    fun back() {
        when {
            connecting -> connecting = false
            step > 1 && FirstRun.step > 0 -> go(step - 1)
            else -> (context as? Activity)?.moveTaskToBack(true)
        }
    }
    val page = if (connecting) "connect" else "$step"
    // As the sheets' (DashSheets.kt): the tap that came here doesn't also choose here.
    var ready by remember(page) { mutableStateOf(false) }
    LaunchedEffect(page) { delay(350); ready = true }

    Dialog(
        onDismissRequest = { back() },
        properties = DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false, dismissOnClickOutside = false),
    ) {
        val lightTop = tc(0xFFE6EAEE).luminance() > 0.5f
        EdgeToEdgeWindow(lightTop, lightTop)
        BoxWithConstraints(Modifier.fillMaxSize().background(LookCard)) {
            // On a tablet, in a card in the middle.
            val card = maxWidth >= 600.dp && maxHeight >= 600.dp
            Box(
                Modifier.fillMaxSize().background(if (card) tc(0xFFE6EAEE) else LookCard).imePadding()
                    .windowInsetsPadding(WindowInsets.systemBars.union(WindowInsets.displayCutout)),
                contentAlignment = Alignment.Center,
            ) {
                val content: @Composable () -> Unit = {
                    key(page) {
                        when (page) {
                            "1" -> NoticeStep(if (FirstRun.step == 1) 1 else 0, alarm) {
                                onAccept()
                                if (FirstRun.step == 1) go(2)
                            }
                            "2" -> if (FirstRun.step == 2) AllowStep(2, alarm, { back() }) { go(3) }
                            else AllowStep(0, alarm, null) { FirstRun.allowDone() }
                            "3" -> PositionStep(state, phone, alarm, { back() }, onFind = { connecting = true }) { go(4) }
                            "connect" -> ConnectStep(state, send, alarm, { connecting = false }) { connecting = false }
                            "4" -> AlarmsStep(settings, send, alarm, { back() }) { go(5) }
                            else -> ChartsStep(settings, send, alarm, { back() }, onCharts = { go(0); onCharts() }) { go(0) }
                        }
                    }
                }
                if (card) Surface(
                    shape = RoundedCornerShape(28.dp), color = LookCard, contentColor = LookInk, shadowElevation = 4.dp,
                    modifier = Modifier.padding(16.dp).widthIn(max = 560.dp).heightIn(max = 700.dp),
                ) { Box(Modifier.padding(vertical = 16.dp)) { content() } }
                else content()
            }
            if (!ready) Box(Modifier.fillMaxSize().pointerInput(page) {
                awaitPointerEventScope { while (true) awaitPointerEvent(PointerEventPass.Initial).changes.forEach { it.consume() } }
            })
        }
    }
}

private class StartButton(val text: String, val onClick: () -> Unit)

/**
 * A step (`step` of five; 0: on its own): Back and where it is, what it says, which scrolls where
 * it doesn't fit, and its buttons, always in view.
 */
@Composable
private fun StartPage(
    step: Int, title: String, alarm: (@Composable () -> Unit)?, main: StartButton?, other: StartButton? = null, onBack: (() -> Unit)? = null,
    content: @Composable ColumnScope.(Boolean) -> Unit,
) {
    BoxWithConstraints(Modifier.semantics { paneTitle = title }) {
        // A phone on its side.
        val short = maxHeight < 480.dp
        Column(Modifier.fillMaxSize()) {
            if (step > 0) Box(Modifier.fillMaxWidth().heightIn(min = TouchSize), contentAlignment = Alignment.Center) {
                if (onBack != null) DrawerIcon(AppIcons.Back, "Back", onBack, Modifier.align(Alignment.CenterStart))
                Row(
                    Modifier.semantics { contentDescription = "Step $step of 5" },
                    horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically,
                ) {
                    for (i in 1..5) Box(
                        Modifier.size(width = if (i == step) 24.dp else 8.dp, height = 8.dp)
                            .background(if (i == step) tk(0xFFEA580C) else tc(0xFF7B8791), CircleShape)
                    )
                }
            }
            Column(
                Modifier.weight(1f).fillMaxWidth().verticalScroll(rememberScrollState()).padding(horizontal = 24.dp, vertical = if (short) 8.dp else 20.dp),
                verticalArrangement = Arrangement.spacedBy(20.dp),
            ) {
                Text(
                    title, Modifier.semantics { heading() }, style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.Medium, color = LookInk,
                )
                content(short)
            }
            if (alarm != null) Surface(
                shape = RoundedCornerShape(20.dp), color = LookRedFill, shadowElevation = 8.dp, modifier = Modifier.padding(horizontal = 12.dp),
            ) { alarm() }
            val buttons: @Composable (Modifier) -> Unit = { m ->
                if (main != null) DrawerButton(main.text, ButtonLook.Main, main.onClick, m, fill = true)
                if (other != null) DrawerButton(other.text, ButtonLook.Plain, other.onClick, m, fill = true)
            }
            if (short) Row(Modifier.padding(horizontal = 24.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) { buttons(Modifier.weight(1f)) }
            else Column(Modifier.padding(start = 24.dp, end = 24.dp, top = 8.dp, bottom = 4.dp)) { buttons(Modifier.fillMaxWidth()) }
        }
    }
}

@Composable
private fun Para(text: String) = Text(text, style = MaterialTheme.typography.bodyLarge, color = LookInk)

@Composable
private fun StartItem(icon: ImageVector, title: String, sub: String, end: (@Composable () -> Unit)? = null) {
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
        Box(Modifier.size(48.dp).background(tc(0xFFE6EDFD), CircleShape), contentAlignment = Alignment.Center) { RowIcon(icon, tc(0xFF1A43B8)) }
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(title, style = MaterialTheme.typography.titleMedium, color = LookInk)
            if (sub.isNotEmpty()) SheetNote(sub)
        }
        end?.invoke()
    }
}

@Composable
private fun StartCard(content: @Composable ColumnScope.() -> Unit) = Column(
    Modifier.fillMaxWidth().border(1.dp, tc(0xFF7B8791), RoundedCornerShape(16.dp)).padding(16.dp),
    verticalArrangement = Arrangement.spacedBy(12.dp), content = content,
)

@Composable
private fun Tick(what: String) = Box(
    Modifier.size(28.dp).background(tk(0xFF2F9E44), CircleShape).semantics { contentDescription = what },
    contentAlignment = Alignment.Center,
) { RowIcon(AppIcons.Check, LookWhite, 18.dp) }

/** 1. What the app is and isn't: the desktop's words. */
@Composable
private fun NoticeStep(step: Int, alarm: (@Composable () -> Unit)?, onAccept: () -> Unit) =
    StartPage(step, "Before you start", alarm, StartButton("I understand", onAccept)) {
        Para("OpenWater Chartplotter is a navigation aid, not a certified navigation system. Don't rely on it as your only means of navigation.")
        Para("Charts can be out of date or wrong, and a GPS can fail or be off. Keep a lookout, and check with official charts and other sources.")
    }

/**
 * 2. Why, before Android asks. The service starts whatever the answer: boat data needs neither.
 */
@Composable
private fun AllowStep(step: Int, alarm: (@Composable () -> Unit)?, onBack: (() -> Unit)?, onNext: () -> Unit) {
    val context = LocalContext.current
    fun next() {
        startCoreService(context)
        onNext()
    }
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) { next() }
    StartPage(
        step, "Two things to allow", alarm,
        StartButton("Continue") {
            markAsked(context)
            val wanted = permissionsWanted(context)
            if (wanted.isEmpty()) next() else ask.launch(wanted.toTypedArray())
        },
        StartButton("Not now") {
            markAsked(context)
            next()
        },
        onBack,
    ) {
        StartItem(AppIcons.Pin, "Location", "Shows where you are, and recognizes your boat's Wi-Fi.")
        StartItem(AppIcons.Bell, "Notifications", "Shows alarms while you're in another app.")
        // (Before Android 13, notifications need no asking.)
        SheetNote(if (Build.VERSION.SDK_INT >= 33) "Android asks about each one next." else "Android asks about location next.")
    }
}

/** Allow location, asked again; where Android won't ask any more, its settings for the app. */
@Composable
private fun AllowLocation() {
    val context = LocalContext.current
    DrawerButton("Allow location", ButtonLook.Tonal, rememberAllowLocation { startCoreService(context) }, Modifier.fillMaxWidth(), fill = true)
}

private fun open(context: Context, intent: Intent) {
    runCatching { context.startActivity(intent) }
}

/** The connections over the boat's network, with how each is doing. */
private fun boatConnections(state: JSONObject): List<Pair<JSONObject, JSONObject?>> {
    val statuses = state.optJSONArray("connections").objects()
    return state.optJSONArray("connection_list").objects().filter { isNetworkConnection(it) }
        .map { e -> e to statuses.firstOrNull { it.optString("id") == e.optString("id") } }
}

/** What's coming in over them: "position, depth and wind" (the first few); "" for nothing yet. */
private fun receivedWords(connections: List<Pair<JSONObject, JSONObject?>>): String {
    val data = connections.mapNotNull { it.second }.filter { it.optString("status") == "receiving" }
        .flatMap { s -> s.optJSONArray("data").let { a -> (0 until (a?.length() ?: 0)).map { a!!.getString(it) } } }.distinct()
    return listWords(org.json.JSONArray(if (data.size > 5) data.take(4) + "more" else data))
}

/** 3. Where the position comes from: this device's GPS, the boat, or both. */
@Composable
private fun PositionStep(
    state: JSONObject, phone: Boolean, alarm: (@Composable () -> Unit)?, onBack: () -> Unit, onFind: () -> Unit, onNext: () -> Unit,
) {
    val context = LocalContext.current
    val gps by produceState(ownGps(context)) { while (true) { delay(1000); value = ownGps(context) } }
    // Allowed or turned on just now: the service starts it.
    LaunchedEffect(gps) { if (gps.allowed && gps.on) startCoreService(context) }
    val device = if (phone) "phone" else "tablet"
    val boat = boatConnections(state)
    val received = receivedWords(boat)
    // Without a GPS or a connection, there's no position to go on with.
    val later = !gps.has && boat.isEmpty()
    StartPage(
        3, "Find your boat", alarm, if (later) null else StartButton("Continue", onNext),
        if (later) StartButton("Set up later", onNext) else null, onBack,
    ) {
        StartCard {
            when {
                !gps.has -> StartItem(AppIcons.Pin, "This $device has no GPS", "Connect to your boat to see where you are.")
                !gps.allowed -> {
                    StartItem(AppIcons.Pin, "This $device's GPS", "Needs precise location, which isn't allowed.")
                    AllowLocation()
                }
                !gps.on -> {
                    StartItem(AppIcons.Pin, "This $device's GPS", "Location is off.")
                    DrawerButton("Turn on location", ButtonLook.Tonal, {
                        open(context, Intent(Settings.ACTION_LOCATION_SOURCE_SETTINGS))
                    }, Modifier.fillMaxWidth(), fill = true)
                }
                else -> StartItem(AppIcons.Pin, "This $device's GPS", "Ready") { Tick("Ready") }
            }
        }
        StartCard {
            StartItem(
                AppIcons.Wifi, "Your boat",
                when {
                    received.isNotEmpty() -> "Connected: $received."
                    boat.isNotEmpty() -> "Added. No data yet."
                    gps.has -> "Connect for depth, wind, ships and more."
                    else -> "Position, depth, wind, ships and more."
                },
                if (received.isNotEmpty()) ({ Tick("Connected") }) else null,
            )
            DrawerButton("Find connections", if (later) ButtonLook.Main else ButtonLook.Tonal, onFind, Modifier.fillMaxWidth(), fill = true)
        }
        SheetNote(if (gps.has) "You can use both. Change them in Settings, Connections." else "Change it in Settings, Connections.")
    }
}

/** Connecting to the boat: its Wi-Fi first, then what's found on it (ADR-0008 §3). */
@Composable
private fun ConnectStep(
    state: JSONObject, send: (JSONObject) -> Unit, alarm: (@Composable () -> Unit)?, onBack: () -> Unit, onDone: () -> Unit,
) {
    val context = LocalContext.current
    val net = state.optJSONObject("network")
    val wifi = net?.optJSONArray("wifi")
    val onWifi = wifi != null && wifi.length() > 0
    val here = if (onWifi) wifi!!.optString(0) else ""
    val trusted = net?.optBoolean("trusted") == true
    // (On neither, and not told there's none: a cable.)
    val looking = net != null && !net.optBoolean("no_local") && (trusted || !onWifi)
    DisposableEffect(looking) {
        if (looking) send(JSONObject().put("cmd", "connections_find"))
        onDispose { if (looking) send(JSONObject().put("cmd", "connections_find_stop")) }
    }
    var adding by remember { mutableStateOf(false) }
    val boat = boatConnections(state)
    val skip = StartButton("Skip", onDone)
    StartPage(
        3, "Connect to your boat", alarm, if (looking && boat.isNotEmpty()) StartButton("Continue", onDone) else null,
        if (looking && boat.isNotEmpty()) null else skip, onBack,
    ) {
        when {
            net == null -> {}
            net.optBoolean("no_local") -> StartCard {
                StartItem(AppIcons.Wifi, "Not on Wi-Fi", "Join your boat's Wi-Fi, then come back here. Boat data never uses mobile data.")
                DrawerButton("Wi-Fi settings", ButtonLook.Main, { open(context, Intent(Settings.ACTION_WIFI_SETTINGS)) }, Modifier.fillMaxWidth(), fill = true)
            }
            onWifi && here.isEmpty() -> StartCard {
                StartItem(
                    AppIcons.Wifi, "Which Wi-Fi is this?",
                    "Android only says with location allowed and turned on. Then OpenWater can tell your boat's Wi-Fi from a marina's.",
                )
                if (!ownGps(context).allowed) AllowLocation()
                else DrawerButton("Location settings", ButtonLook.Tonal, {
                    open(context, Intent(Settings.ACTION_LOCATION_SOURCE_SETTINGS))
                }, Modifier.fillMaxWidth(), fill = true)
            }
            !looking -> {
                StartCard {
                    StartItem(AppIcons.Wifi, here, "The Wi-Fi you're on")
                    Text("Is this your boat's Wi-Fi?", style = MaterialTheme.typography.titleMedium, color = LookInk)
                    Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                        DrawerButton("No", ButtonLook.Plain, {
                            send(JSONObject().put("cmd", "settings_set").put("key", "connections.boat_wifi_asked").put("value", true))
                            onDone()
                        }, Modifier.weight(1f), fill = true)
                        DrawerButton("Yes", ButtonLook.Main, { send(JSONObject().put("cmd", "boat_wifi_trust")) }, Modifier.weight(1f), fill = true)
                    }
                }
                SheetNote("Boat data is accepted from your designated boat Wi-Fi connection only.")
            }
            else -> {
                val find = state.optJSONObject("find") ?: JSONObject()
                val found = find.optJSONArray("found").objects()
                val active = find.optBoolean("active")
                if (boat.isNotEmpty() || found.isNotEmpty()) StartCard {
                    for ((entry, status) in boat) {
                        val title = entry.optString("name").ifEmpty { status?.optString("label") ?: "" }.ifEmpty { entry.optString("host") }
                        val receiving = status?.optString("status") == "receiving"
                        StartItem(AppIcons.Wifi, title, if (status == null) "Connecting…" else if (receiving) "Connected" else statusWords(status), if (receiving) ({ Tick("Connected") }) else null)
                    }
                    for (f in found) {
                        val title = foundTitle(f)
                        StartItem(AppIcons.Wifi, title, foundWhere(f, sent = false)) {
                            DrawerIcon(AppIcons.ZoomIn, "Add $title", { send(addFound(f)) })
                        }
                    }
                }
                if (active) SheetNote(if (found.isEmpty()) "Looking on your boat network…" else "Still looking…")
                else if (found.isEmpty() && boat.isEmpty()) SheetNote("Nothing found. Is the device on, and on this Wi-Fi? You can also add it by its address.")
                receivedWords(boat).takeIf { it.isNotEmpty() }?.let {
                    Text("Connected: $it.", style = MaterialTheme.typography.titleMedium, color = LookInk)
                }
                if (adding) AddPanel(send) { adding = false }
                else Column {
                    if (!active) DrawerButton("Look again", ButtonLook.Tonal, { send(JSONObject().put("cmd", "connections_find")) }, Modifier.fillMaxWidth(), fill = true)
                    DrawerButton("Add by address", ButtonLook.Tonal, { adding = true }, Modifier.fillMaxWidth(), fill = true)
                }
            }
        }
    }
}

/**
 * 4. Alarms: whether OpenWater keeps running off screen for them (the
 * setting "alarms.on", Settings, Alarms). The screen kept on while charging is in Settings,
 * Display, and isn't asked.
 */
@Composable
private fun AlarmsStep(settings: JSONObject, send: (JSONObject) -> Unit, alarm: (@Composable () -> Unit)?, onBack: () -> Unit, onNext: () -> Unit) =
    StartPage(4, "On board", alarm, StartButton("Continue", onNext), onBack = onBack) { short ->
        if (!short) Canvas(Modifier.fillMaxWidth().aspectRatio(348f / 170f)) {
            val u = size.width / 348f
            drawCircle(tk(0xFFFDE7D8), 78 * u, Offset(174 * u, 85 * u))
            drawRoundRect(tk(0xFF1E2A33), Offset(132 * u, 12 * u), Size(84 * u, 146 * u), CornerRadius(14 * u))
            drawRoundRect(tk(0xFFCFE2F1), Offset(139 * u, 22 * u), Size(70 * u, 126 * u), CornerRadius(6 * u))
            drawPath(boatShape(174f, 62f, u, 40f), tk(0xFFE0201B))
        }
        SheetSwitch("Keep running off screen to support alarms?", AlarmsHelp, settings.settingOn("alarms.on")) {
            send(JSONObject().put("cmd", "settings_set").put("key", "alarms.on").put("value", it))
        }
        Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Para("Alarms can warn you about:")
            for (what in listOf("Ships passing close, from AIS", "Dangers ahead: rocks, shallows, low bridges", "Rescue beacons: MOB, SART and EPIRB signals")) {
                Row(Modifier.padding(start = 8.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    Text("•", style = MaterialTheme.typography.bodyLarge, color = LookInk)
                    Text(what, style = MaterialTheme.typography.bodyLarge, color = LookInk)
                }
            }
        }
    }

/** 5. Charts, and whether they and the weather may use mobile data. */
@Composable
private fun ChartsStep(
    settings: JSONObject, send: (JSONObject) -> Unit, alarm: (@Composable () -> Unit)?, onBack: () -> Unit, onCharts: () -> Unit, onLater: () -> Unit,
) = StartPage(5, "Get your charts", alarm, StartButton("Choose charts", onCharts), StartButton("Later", onLater), onBack) { short ->
    if (!short) Canvas(Modifier.fillMaxWidth().aspectRatio(348f / 150f).clip(RoundedCornerShape(16.dp))) {
        val u = size.width / 348f
        drawRect(tm(0xFFCFE2F1))
        drawPath(Path().apply {
            moveTo(250 * u, 0f)
            cubicTo(232 * u, 50 * u, 292 * u, 84 * u, 268 * u, 150 * u)
            lineTo(348 * u, 150 * u); lineTo(348 * u, 0f); close()
        }, tm(0xFFE4D5A3))
        val route = Path().apply { moveTo(40 * u, 120 * u); lineTo(120 * u, 62 * u); lineTo(206 * u, 92 * u) }
        drawPath(route, tm(RouteBlue), style = Stroke(5 * u, cap = StrokeCap.Round))
        drawCircle(tm(0xFFFFFFFF), 9 * u, Offset(206 * u, 92 * u))
        drawCircle(tm(RouteBlue), 9 * u, Offset(206 * u, 92 * u), style = Stroke(4 * u))
        drawPath(boatShape(120f, 36f, u, 44f), tm(0xFFE0201B))
        drawPath(boatShape(120f, 36f, u, 44f), tm(0xFFFFFFFF), style = Stroke(3 * u))
    }
    Para("Charts are free, and work without internet once they're downloaded.")
    SheetSwitch("Mobile data for charts and weather", "When off, they wait for Wi-Fi, or ask first.", settings.settingOn("downloads.metered")) {
        send(JSONObject().put("cmd", "settings_set").put("key", "downloads.metered").put("value", it))
    }
    SheetNote("Change it in Settings, Connections.")
}

/** The boat's arrow, its bow at (x, y), `h` long. */
private fun boatShape(x: Float, y: Float, u: Float, h: Float) = Path().apply {
    moveTo(x * u, y * u)
    lineTo((x + h * 0.36f) * u, (y + h) * u)
    lineTo(x * u, (y + h * 0.77f) * u)
    lineTo((x - h * 0.36f) * u, (y + h) * u)
    close()
}
