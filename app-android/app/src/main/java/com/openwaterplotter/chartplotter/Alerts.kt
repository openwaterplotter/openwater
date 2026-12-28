package com.openwaterplotter.chartplotter

import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioTrack
import android.os.Handler
import android.os.Looper
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.json.JSONArray
import org.json.JSONObject
import kotlin.math.PI
import kotlin.math.exp
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import kotlin.math.sin

// ---- Alarms (FR-DAT-010, FR-NAV-011, FR-NAV-012; ADR-0008 §6): the core decides what sounds
// (state.alarm, state.ahead); the app shows it in red cards over every page that has the boat's
// picture, sounds it (the service, CoreService, so it sounds with the screen off too), and with
// the app out of sight posts a notification with Silence. As the desktop's Main.qml. ----

private fun JSONObject.num(key: String): Double? = (opt(key) as? Number)?.toDouble()
private fun JSONObject.text(key: String): String? = optString(key).takeIf { !isNull(key) && it.isNotEmpty() }

/**
 * What the alarm card says, or null when nothing it covers sounds (the dangers ahead have their
 * own card): the anchor first, then the ship passing closest, then the timer. As the desktop's
 * alarmText: "TEST FERRY will pass 0.3 nm away in 4 min".
 */
internal fun alarmWords(alarm: JSONObject?, ships: JSONArray?, timer: JSONObject?, units: Units): String? =
    alarmNotice(alarm, ships, timer, units, live = true)?.second

/**
 * Which alarm is sounding ("mob", "anchor:dragging", "ship:<MMSI>", "test", "timer") and its words, or
 * null. The notification is put up again only when which alarm it is changes, as the desktop's
 * alarmNoticeKind: words that change with every position would post it again every second.
 * Not [live], the anchor's words say the limit it's past instead of how far it is (as the anchor
 * tile says the limit: feet by 5). [ahead] is given for the notification only, which has room for
 * one alarm ("ahead", after crew overboard); in the app the dangers ahead have their own card.
 */
internal fun alarmNotice(
    alarm: JSONObject?, ships: JSONArray?, timer: JSONObject?, units: Units, live: Boolean, ahead: JSONObject? = null,
): Pair<String, String>? {
    if (alarm == null || !alarm.optBoolean("sounding")) return null
    // (In the app it has its own panel: Mob.kt.)
    if (!live && alarm.optJSONObject("mob")?.optBoolean("sounding") == true) return "mob" to "Crew overboard"
    ahead?.takeIf { it.optBoolean("sounding") }?.text("warning")?.let { return "ahead" to it }
    alarm.optJSONObject("anchor")?.let { a ->
        val why = a.text("alarm")
        if (why != null && !a.optBoolean("silenced")) {
            return "anchor:$why" to when {
                why == "no_position" -> "Anchor alarm: no position, the anchor isn't being watched"
                live -> "Anchor dragging: " + units.wholeHeight(a.num("distance_m") ?: 0.0) + " from the anchor"
                else -> "Anchor dragging: beyond the " + units.limitHeight(a.num("radius_m") ?: 0.0) + " limit"
            }
        }
    }
    val list = alarm.optJSONArray("ships")
    val first = list?.optLong(0)
    val s = if (first != null && list.length() > 0) ships.objects().firstOrNull { it.optLong("mmsi") == first } else null
    if (s != null) {
        val where = s.num("distance_m")?.let { units.distance(it) + " away, " + (s.num("bearing_deg")?.let { b -> units.bearing(b) } ?: "") } ?: ""
        val more = if (list.length() > 1) " (and ${list.length() - 1} more)" else ""
        val kind = "ship:$first"
        if (s.text("beacon") != null) return kind to (s.text("kind") ?: "Rescue beacon") + (if (where.isNotEmpty()) ", $where" else "") + more
        val who = s.text("name") ?: s.text("kind")?.let { "A " + it.lowercase() } ?: "A ship"
        val cpa = s.num("cpa_m") ?: 0.0
        // Under about 100 m, "0.02 nm" says less than the plain words.
        if (cpa < 100) return kind to "$who is on a collision course, ${units.duration(s.num("tcpa_s"))} away$more"
        return kind to "$who will pass ${units.distance(cpa)} away in ${units.duration(s.num("tcpa_s"))}$more"
    }
    if (alarm.optBoolean("test")) return "test" to "Test alarm: this is how an alarm sounds"
    if (timer != null && timer.optBoolean("done") && !timer.optBoolean("silenced")) return "timer" to "Timer: time's up"
    return null
}

/** The danger ahead's words while it's to be shown, or null. */
internal fun aheadWords(ahead: JSONObject?): String? =
    ahead?.takeIf { it.optBoolean("active") && it.optBoolean("alert") }?.text("warning")

/** Under the warning, where the chart shows less than another to be had, or null. */
internal fun aheadLess(ahead: JSONObject?): String? =
    "Less detailed chart here: there may be more".takeIf { ahead?.optJSONObject("charts")?.optString("detail") == "less" }

/**
 * What the drawer says while the dangers ahead are looked for on a less detailed chart than there
 * is, or where nothing is charted, or null. On the red card while there's a warning.
 */
internal fun aheadChartsWords(ahead: JSONObject?): String? =
    ahead?.takeIf { it.optBoolean("active") && aheadWords(it) == null }?.optJSONObject("charts")?.let {
        if (it.optString("detail") == "none") "Dangers ahead: no chart here" else "Dangers ahead: less detailed chart here"
    }

/**
 * The alarms on the Chart page: red, at the top of the drawer, until dealt
 * with, whatever else the drawer shows under them. Show: what it is, on the chart.
 */
@Composable
internal fun AlarmPanel(
    alarmText: String?,
    ahead: JSONObject?,
    onSilence: () -> Unit,
    onAheadAck: () -> Unit,
    onAheadShow: (() -> Unit)?,
    onAlarmShow: (() -> Unit)?,
) {
    Column(Modifier.fillMaxWidth().background(LookRedFill)) {
        aheadWords(ahead)?.let { words ->
            AlarmBlock(words, aheadLess(ahead)) {
                if (onAheadShow != null) DrawerButton("Show", ButtonLook.OutlineOnRed, onAheadShow, Modifier.weight(1f), fill = true)
                if (ahead?.optBoolean("sounding") == true) DrawerButton("Silence", ButtonLook.OnRed, onSilence, Modifier.weight(1f), fill = true)
                if (ahead?.optBoolean("can_ack") == true) DrawerButton("OK", ButtonLook.OnRed, onAheadAck, Modifier.weight(1f), fill = true)
            }
        }
        if (alarmText != null) AlarmBlock(alarmText) {
            if (onAlarmShow != null) DrawerButton("Show", ButtonLook.OutlineOnRed, onAlarmShow, Modifier.weight(1f), fill = true)
            DrawerButton("Silence", ButtonLook.OnRed, onSilence, Modifier.weight(1f), fill = true)
        }
    }
}

@Composable
private fun AlarmBlock(words: String, sub: String? = null, buttons: @Composable RowScope.() -> Unit) {
    Column(Modifier.fillMaxWidth().padding(start = 16.dp, end = 16.dp, top = 16.dp, bottom = 8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
            RowIcon(AppIcons.Warn, LookAlarmInk, 32.dp)
            Column {
                Text(words, style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.Bold, color = LookAlarmInk)
                if (sub != null) Text(sub, style = MaterialTheme.typography.bodyMedium, color = LookAlarmInk)
            }
        }
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp), content = buttons)
    }
}

// ---- Chart status (FR-CUR-003, FR-CUR-004): all well, nothing; something to do (no charts yet,
// updates, not checked lately, withdrawn charts), a message in the drawer with one action, and
// Close for later. ----

/**
 * Which chart status this is: Later hides it, and it opens the drawer once, until this changes.
 * Its light and words, without the day count of "Not checked for 31 days" (the same status as
 * the day before's 30, until the light turns red); a new count of charts is a new status.
 */
internal fun bannerKey(charts: JSONObject) =
    charts.optString("action") + "|" + charts.optString("indicator") + "|" +
        charts.optString("indicator_text").replace(DaysUnchecked, "Not checked for days")

private val DaysUnchecked = Regex("Not checked for \\d+ days")

@Composable
internal fun ChartStatusRow(charts: JSONObject, onAction: () -> Unit, onLater: () -> Unit) {
    val action = charts.text("action") ?: return
    val words = when (action) {
        "get" -> "No charts yet"
        "review" -> charts.optString("indicator_text") + ". Don't rely on them."
        // ("Not checked for 40 days": which of the app's things, said here.)
        else -> charts.optString("indicator_text").let { if (it.endsWith("days")) it.replace("Not checked", "Charts not checked") else it }
    }
    DrawerRow(
        words,
        // After Update all failed, the reason.
        sub = charts.text("last_error")?.takeIf { charts.isNull("job") && action != "get" && action != "review" },
        icon = { RowIcon(AppIcons.Chart, if (charts.optString("indicator") == "red") LookRed else tc(0xFFEA580C)) },
        onClose = onLater, closeLabel = "Later",
    ) {
        DrawerButton(when (action) { "get" -> "Get charts"; "update" -> "Update"; "check" -> "Check now"; else -> "Show" }, ButtonLook.Tonal, onAction)
    }
}

/**
 * "Download charts?": where the map or the boat is somewhere NOAA has more
 * detailed charts than this device (the state's charts.offer).
 */
@Composable
internal fun ChartOfferRow(offer: JSONObject, onAnswer: (Boolean) -> Unit) {
    val where = if (offer.optString("at") == "boat") "where your boat is" else "here"
    DrawerRow(
        if (offer.optBoolean("some_installed")) "More detailed charts available $where" else "No charts $where",
        icon = { RowIcon(AppIcons.Chart, tc(0xFFEA580C)) },
        onClose = { onAnswer(false) }, closeLabel = "Not now",
    ) {
        DrawerButton("Download", ButtonLook.Tonal, { onAnswer(true) })
    }
}

/**
 * [aheadChartsWords], with Download where there's a better chart to be had. No way to close it:
 * with no warning on the screen, nothing else says that small dangers may be missing.
 */
@Composable
internal fun AheadChartsRow(words: String, onDownload: (() -> Unit)?) {
    DrawerRow(
        words,
        icon = { RowIcon(AppIcons.Chart, tc(0xFFEA580C)) },
        actions = onDownload?.let { { DrawerButton("Download", ButtonLook.Tonal, it) } },
    )
}

// ---- Watched ships: ticked on their card, they're bracketed on the chart
// and kept in a slim row each, top left: what it is, and how close it will pass and when, else
// how far. A tap opens the row with the ship's card, and lights its brackets. ----

@Composable
internal fun WatchRows(
    watched: List<JSONObject>,
    open: Long,
    units: Units,
    alarmLimitM: Double,
    onTap: (Long) -> Unit,
    onWatch: (Long, Boolean) -> Unit,
    modifier: Modifier = Modifier,
) {
    Column(modifier, verticalArrangement = Arrangement.spacedBy(6.dp)) {
        for (s in watched) {
            val mmsi = s.optLong("mmsi")
            val isOpen = mmsi == open
            val lost = s.optBoolean("lost")
            val alarm = s.text("alarm") != null
            Column(
                Modifier.fillMaxWidth().clip(RoundedCornerShape(10.dp))
                    .background(if (lost) tc(0xFFEEF1F3) else if (alarm) tc(0xFFFDECEA) else tc(0xFFEAF4EC))
                    .border(if (isOpen) 2.dp else 1.dp, if (isOpen) tc(0xFF1E2A33) else tc(0x33000000), RoundedCornerShape(10.dp)),
            ) {
                Row(
                    Modifier.fillMaxWidth().heightIn(min = 44.dp).clickable { onTap(mmsi) }.padding(horizontal = 12.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Text("▲", fontSize = 15.sp, color = if (lost) tc(0xFF8A8F98) else if (alarm) tk(0xFFD92D20) else tk(0xFF138A3D))
                    Text(
                        s.text("name") ?: s.text("kind") ?: "Unknown ship", Modifier.weight(1f),
                        fontSize = 15.sp, fontWeight = FontWeight.Bold, color = tc(0xFF1B1F24), maxLines = 1, overflow = TextOverflow.Ellipsis,
                    )
                    Text(watchFigure(s, units), fontSize = 15.sp, color = if (alarm) tc(0xFFB42318) else tc(0xFF3D4650), maxLines = 1)
                    Text(if (isOpen) "▲" else "▼", fontSize = 12.sp, color = tc(0xFF5B6670))
                }
                if (isOpen) {
                    Box(Modifier.padding(start = 6.dp, end = 6.dp, bottom = 6.dp)) {
                        ShipBox(s, units, alarmLimitM, watching = true, onWatch = { onWatch(mmsi, it) }, titled = false)
                    }
                }
            }
        }
    }
}

/** How a watched ship stands, in a few words. */
private fun watchFigure(s: JSONObject, units: Units): String {
    if (s.optBoolean("lost")) return "not heard for " + units.duration(s.num("age_s"))
    s.num("cpa_m")?.let { return units.distance(it) + " in " + units.duration(s.num("tcpa_s")) }
    return s.num("distance_m")?.let { units.distance(it) + " away" } ?: ""
}

// ---- The alarm's sound (docs/09 §9.4), as the desktop's alarm_sound.cpp: two rising tones,
// repeated every 2 s while an alarm sounds; a soft chime once for a new danger ahead. The
// countdown timer alone sounds like an alarm clock instead, as it's not a
// danger: four quick beeps a second. Made here as samples, played as an alarm (Android's alarm
// volume, heard in silent mode). ----

internal class AlarmSound {
    private val rate = 22050
    private val alarm: AudioTrack = track(alarmSamples())
    private val chime: AudioTrack = track(chimeSamples())
    private val clock: AudioTrack = track(clockSamples())
    private val handler = Handler(Looper.getMainLooper())
    private var sounding = false
    private var clockOnly = false
    private val repeat = object : Runnable {
        override fun run() {
            play(if (clockOnly) clock else alarm)
            handler.postDelayed(this, if (clockOnly) 1000L else 2000L)
        }
    }

    /** `clockOnly`: only the countdown timer is sounding (state.alarm.clock_only). */
    fun setSounding(on: Boolean, clockOnly: Boolean = false) {
        if (on == sounding && clockOnly == this.clockOnly) return
        sounding = on
        this.clockOnly = clockOnly
        handler.removeCallbacks(repeat)
        if (on) handler.post(repeat)
    }

    /** Not while the alarm sounds. */
    fun chime() {
        if (!sounding) play(chime)
    }

    fun release() {
        handler.removeCallbacks(repeat)
        runCatching { alarm.release() }
        runCatching { chime.release() }
        runCatching { clock.release() }
    }

    private fun play(t: AudioTrack) {
        runCatching {
            t.stop()
            t.reloadStaticData()
            t.play()
        }
    }

    private fun track(samples: ShortArray): AudioTrack {
        val t = AudioTrack.Builder()
            .setAudioAttributes(
                AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_ALARM)
                    .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION).build()
            )
            .setAudioFormat(
                AudioFormat.Builder().setEncoding(AudioFormat.ENCODING_PCM_16BIT).setSampleRate(rate)
                    .setChannelMask(AudioFormat.CHANNEL_OUT_MONO).build()
            )
            .setTransferMode(AudioTrack.MODE_STATIC)
            .setBufferSizeInBytes(samples.size * 2)
            .build()
        t.write(samples, 0, samples.size)
        return t
    }

    // A tone of `hz` for `seconds`, faded in and out over 5 ms so it doesn't click.
    private fun MutableList<Short>.tone(hz: Double, seconds: Double) {
        val n = (seconds * rate).toInt()
        val fade = rate / 200
        for (i in 0 until n) {
            val edge = min(1.0, min(i.toDouble() / fade, (n - i).toDouble() / fade))
            add((0.55 * 32767 * edge * sin(2 * PI * hz * i / rate)).roundToInt().toShort())
        }
    }

    private fun MutableList<Short>.silence(seconds: Double) = repeat((seconds * rate).toInt()) { add(0) }

    // A struck bell's note: loud at once, then dying away over `seconds`.
    private fun MutableList<Short>.bell(hz: Double, seconds: Double, loud: Double) {
        val n = (seconds * rate).toInt()
        val fade = rate / 400
        for (i in 0 until n) {
            val t = i.toDouble() / rate
            val edge = min(1.0, i.toDouble() / fade) * exp(-4.0 * t / seconds)
            val v = sin(2 * PI * hz * t) + 0.25 * sin(4 * PI * hz * t)
            add(max(-32767.0, min(32767.0, loud * 32767 * edge * v / 1.25)).roundToInt().toShort())
        }
    }

    // Two rising tones (A5 then D6), twice: urgent, but not a smoke alarm.
    private fun alarmSamples(): ShortArray = buildList<Short> {
        repeat(2) {
            tone(880.0, 0.16)
            silence(0.04)
            tone(1175.0, 0.16)
            silence(0.12)
        }
    }.toShortArray()

    // An alarm clock: four short beeps (C7), then the rest of the second quiet.
    private fun clockSamples(): ShortArray = buildList<Short> {
        repeat(4) {
            tone(2093.0, 0.07)
            silence(0.06)
        }
    }.toShortArray()

    // Two soft bell notes, falling (E6 then C6): "have a look", not "act now".
    private fun chimeSamples(): ShortArray = buildList<Short> {
        bell(1319.0, 0.35, 0.4)
        bell(1047.0, 0.7, 0.4)
    }.toShortArray()
}
