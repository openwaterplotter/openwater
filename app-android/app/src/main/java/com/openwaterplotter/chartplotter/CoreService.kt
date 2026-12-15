package com.openwaterplotter.chartplotter

import android.Manifest
import android.annotation.SuppressLint
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.location.Location
import android.location.LocationListener
import android.location.LocationManager
import android.location.OnNmeaMessageListener
import android.net.wifi.WifiManager
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.PowerManager

// Keeps the core receiving with the screen off (a foreground service, shown by its notification),
// and feeds it the tablet's own GPS: the GNSS chip's NMEA sentences, read by the core as any
// connection's ("device_gps", FR-GPS-001). It runs while the app is on screen, and off screen only
// while something needs it (the core's state.background: the anchor alarm, the
// timer, a track, and this device's alarms): otherwise it stops once the app is left, so a phone
// used only to look at the chart doesn't drain its battery. The app starts it again when it's
// opened (MainActivity.onStart). Its notification has no Stop: that ended an anchor watch without
// asking; Settings, Alarms turns things off, and asks first for the anchor (FR-GPS-003).
class CoreService : Service() {
    private var wakeLock: PowerManager.WakeLock? = null
    private var wifiLock: WifiManager.WifiLock? = null
    private var locations: LocationManager? = null
    // The GPS's sentences (10-20 a second) and fixes are handled on a thread of their own, not the
    // screen's; both listeners use it, so lastGoodRmc is only touched there. Started with the GPS.
    private var gpsThread: android.os.HandlerThread? = null
    private val core by lazy { CoreHolder.get(this) }
    private val nmea = OnNmeaMessageListener { message, _ ->
        if (message.startsWith("\$GPRMC") || message.startsWith("\$GNRMC")) {
            if (nmeaChecksumOk(message)) lastGoodRmc = android.os.SystemClock.elapsedRealtime()
        }
        sendToCore(core, org.json.JSONObject().put("cmd", "device_nmea").put("line", message))
    }
    // Asking for locations keeps the GNSS chip on; the fixes themselves come in as NMEA.
    // Before Android 11 the listener's other methods have no default: a lambda left them abstract,
    // and the GPS being turned off in quick settings crashed the app (AbstractMethodError).
    private val keepOn = object : LocationListener {
        // A device whose GPS sends no NMEA, or only damaged sentences (the emulator's all end
        // *47), would have no position: then the fix is made from Android's location instead,
        // after 3 s with no good RMC (FR-GPS-001: still the GPS provider, never fused). Damaged sentences still reach the core and are counted.
        override fun onLocationChanged(location: Location) {
            if (android.os.SystemClock.elapsedRealtime() - lastGoodRmc < 3000) return
            for (line in sentencesFrom(location)) {
                sendToCore(core, org.json.JSONObject().put("cmd", "device_nmea").put("line", line))
            }
        }
        override fun onProviderEnabled(provider: String) {}
        override fun onProviderDisabled(provider: String) {}
        @Deprecated("Called only before Android 10's replacement; required there")
        override fun onStatusChanged(provider: String?, status: Int, extras: android.os.Bundle?) {}
    }

    private var lastGoodRmc = 0L

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.action == SILENCE) {
            android.util.Log.i("OpenWater", "alarm silenced from the notification")
            sendToCore(CoreHolder.get(this), org.json.JSONObject().put("cmd", "alarms_silence"))
            return START_STICKY
        }
        // Android started it again by itself (START_STICKY), with the app out of sight: only as a
        // foreground service. Otherwise the app is on screen, which keeps it running, and it
        // becomes one only when something needs it off screen (lookAtBackground).
        if (intent == null) startInForeground()
        CoreHolder.get(this)
        holdAwake()
        startGps()
        watchWifi()
        watchAlarms()
        return START_STICKY
    }

    // ---- Alarms (FR-DAT-010, FR-NAV-011, FR-NAV-012; docs/09 §9.4): sounded here, so they sound
    // with the screen off and the app out of sight, as long as the core runs. The core says what
    // sounds (state.alarm.sounding: ships passing close, beacons, the anchor, the timer, a danger
    // close ahead); a new danger ahead chimes once (its count goes up). This device's "alarms.on"
    // off, the core has no ship, beacon or danger alarms to sound; the anchor and the timer still
    // do. With the app out of sight, a notification says what it is, with Silence. ----
    private val alarmHandler = Handler(Looper.getMainLooper())
    // The state is read and parsed here, once a second, off the main thread; what it says is
    // acted on (sound, notification) on the main thread.
    private val alarmReader = android.os.HandlerThread("alarms").apply { start() }
    private val alarmRead = Handler(alarmReader.looper)
    // Set in onDestroy, on the main thread: a read already under way then posts nothing more.
    private var alarmsStopped = false
    private var sound: AlarmSound? = null
    private var chimes = -1
    private var alarmShown = ""
    private var wasSounding = false
    private val alarmLook = object : Runnable {
        override fun run() {
            runCatching { org.json.JSONObject(CoreHolder.get(this@CoreService).stateJson()) }
                .onSuccess { state ->
                    alarmHandler.post {
                        if (alarmsStopped) return@post
                        runCatching { lookAtAlarms(state) }
                            .onFailure { android.util.Log.e("OpenWater", "alarm check failed", it) }
                    }
                }
                .onFailure { android.util.Log.e("OpenWater", "alarm check couldn't read the state", it) }
            alarmRead.postDelayed(this, 1000L)
        }
    }

    private fun watchAlarms() {
        if (sound != null) return
        sound = AlarmSound()
        val manager = getSystemService(NotificationManager::class.java)
        manager.createNotificationChannel(
            NotificationChannel(ALARM_CHANNEL, "Alarms", NotificationManager.IMPORTANCE_HIGH).apply {
                description = "Ships passing close, the anchor, dangers ahead, the timer"
                // The app plays the alarm's own sound (as an alarm, so silent mode doesn't stop it).
                setSound(null, null)
                enableVibration(true)
                lockscreenVisibility = Notification.VISIBILITY_PUBLIC
            }
        )
        alarmRead.post(alarmLook)
    }

    private fun lookAtAlarms(state: org.json.JSONObject) {
        val values = state.optJSONObject("settings")?.optJSONObject("values") ?: org.json.JSONObject()
        lookAtBackground(state)
        followGpsSwitch(values)
        logDamaged(state)
        val alarm = state.optJSONObject("alarm")
        val ahead = state.optJSONObject("ahead")
        val sounding = alarm?.optBoolean("sounding") == true
        if (sounding != wasSounding) {
            android.util.Log.i("OpenWater", "alarm " + (if (sounding) "sounding: $alarm" else "stopped: $alarm"))
            wasSounding = sounding
        }
        sound?.setSounding(sounding, alarm?.optBoolean("clock_only") == true)
        // Not the first state seen, which may carry a count from before.
        val c = ahead?.optInt("chime") ?: 0
        if (chimes >= 0 && c > chimes) sound?.chime()
        chimes = c
        val notice = if (!sounding || AppVisible.shown) null else {
            ahead?.takeIf { it.optBoolean("sounding") }?.optString("warning")?.takeIf { it.isNotEmpty() }?.let { "ahead" to it }
                ?: alarmNotice(alarm, state.optJSONArray("ships"), state.optJSONObject("timer"), Units(values, this), live = false)
                ?: ("alarm" to "An alarm is sounding")
        }
        // Posted again only when which alarm it is changes, with the words as they were then.
        val kind = notice?.first ?: ""
        if (kind == alarmShown) return
        alarmShown = kind
        val show = notice?.second ?: ""
        android.util.Log.i("OpenWater", "alarm notification: " + show.ifEmpty { "(none)" } + ", app shown ${AppVisible.shown}")
        val manager = getSystemService(NotificationManager::class.java)
        if (show.isEmpty()) {
            manager.cancel(ALARM_NOTIFICATION)
            return
        }
        val open = PendingIntent.getActivity(
            this, 2, Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        val silence = PendingIntent.getService(
            this, 3, Intent(this, CoreService::class.java).setAction(SILENCE), PendingIntent.FLAG_IMMUTABLE
        )
        manager.notify(
            ALARM_NOTIFICATION,
            Notification.Builder(this, ALARM_CHANNEL)
                .setSmallIcon(R.drawable.ic_notification)
                .setContentTitle("OpenWater alarm")
                .setContentText(show)
                .setStyle(Notification.BigTextStyle().bigText(show))
                .setCategory(Notification.CATEGORY_ALARM)
                .setVisibility(Notification.VISIBILITY_PUBLIC)
                .setContentIntent(open)
                .addAction(Notification.Action.Builder(null, "Silence", silence).build())
                .setOngoing(true)
                .setOnlyAlertOnce(true)
                .build(),
        )
    }

    // ---- Which Wi-Fi this device is on, for the core (ADR-0008 §3): network connections open
    // only on the boat's. The core can't ask Android itself; told again at every change of
    // network. The name needs the location permission: without it, "" (never the boat's). ----
    private var wifiWatched = false
    // The Wi-Fi and cable networks, not only the one Android uses (that's often mobile data on a
    // boat's Wi-Fi without internet). Called on the main thread.
    private val lans = Lans()
    // From Android 12 the callback gives the Wi-Fi's name too, when asked for (and the location
    // permission is given); before, only WifiManager says it (tellWifi). The constructor with flags
    // is Android 12's: called on 10 or 11, even with none, it would crash.
    private val networks = if (Build.VERSION.SDK_INT >= 31) LanCallback(android.net.ConnectivityManager.NetworkCallback.FLAG_INCLUDE_LOCATION_INFO) else LanCallback()

    private inner class LanCallback : android.net.ConnectivityManager.NetworkCallback {
        constructor() : super()
        @androidx.annotation.RequiresApi(31)
        constructor(flags: Int) : super(flags)

        override fun onCapabilitiesChanged(network: android.net.Network, caps: android.net.NetworkCapabilities) {
            lans.caps(network, caps)
            tellWifi()
        }
        override fun onLinkPropertiesChanged(network: android.net.Network, links: android.net.LinkProperties) {
            lans.links(network, links)
            tellWifi()
        }
        override fun onLost(network: android.net.Network) {
            lans.lost(network)
            tellWifi()
        }
    }

    // What Android uses for the internet, and so what charts and forecasts download over: whether
    // it's metered (mobile data, or a hotspot with a limit), for the core's metered.rs.
    private var internetKnown = false
    private val internet = object : android.net.ConnectivityManager.NetworkCallback() {
        override fun onCapabilitiesChanged(network: android.net.Network, caps: android.net.NetworkCapabilities) {
            val free = caps.hasCapability(android.net.NetworkCapabilities.NET_CAPABILITY_NOT_METERED) ||
                (Build.VERSION.SDK_INT >= 30 && caps.hasCapability(android.net.NetworkCapabilities.NET_CAPABILITY_TEMPORARILY_NOT_METERED))
            tellInternet(if (free) "unmetered" else "metered")
        }
        override fun onLost(network: android.net.Network) = tellInternet("none")
    }
    private var internetTold = ""

    private fun tellInternet(now: String) {
        internetKnown = true
        // (Told only when it changes: the signal's strength changes the rest often.)
        if (now == internetTold) return
        internetTold = now
        sendToCore(CoreHolder.get(this), org.json.JSONObject().put("cmd", "device_internet").put("internet", now))
    }

    // Broadcasts and Signal K's announcements (mDNS) reach the app only while it holds this:
    // Android drops them otherwise to save power (an NMEA 0183 broadcast, Find connections).
    private var multicast: WifiManager.MulticastLock? = null
    // Asking again for the Wi-Fi's name while Android won't say it.
    private val wifiRetry = Handler(Looper.getMainLooper())

    private fun watchWifi() {
        if (wifiWatched) return
        wifiWatched = true
        multicast = (applicationContext.getSystemService(Context.WIFI_SERVICE) as? WifiManager)
            ?.createMulticastLock("openwater:boat-data")?.apply { setReferenceCounted(false); acquire() }
        // (With or without internet: that's only asked for when it's named. Either transport.)
        val local = android.net.NetworkRequest.Builder()
            .addTransportType(android.net.NetworkCapabilities.TRANSPORT_WIFI)
            .addTransportType(android.net.NetworkCapabilities.TRANSPORT_ETHERNET)
            .build()
        getSystemService(android.net.ConnectivityManager::class.java)
            ?.registerNetworkCallback(local, networks, Handler(Looper.getMainLooper()))
        getSystemService(android.net.ConnectivityManager::class.java)
            ?.registerDefaultNetworkCallback(internet, Handler(Looper.getMainLooper()))
        // They're called at once for each there is; for none, never.
        wifiRetry.postDelayed({
            tellWifi()
            if (!internetKnown) tellInternet("none")
        }, 1_500L)
    }

    @Suppress("DEPRECATION") // WifiManager.connectionInfo: Android 10 and 11's only way, and a fallback after
    private fun tellWifi() {
        val boat = lans.forBoat()
        // Another network: nothing new goes on it before the core has its name.
        if (boat != BoatLan.network) BoatLan.network = null
        val ssids = org.json.JSONArray()
        if (lans.wifiCount() > 0) {
            val name = lans.wifiName(boat).ifEmpty {
                unquoted((applicationContext.getSystemService(Context.WIFI_SERVICE) as? WifiManager)?.connectionInfo?.ssid)
            }
            ssids.put(name)
            // On a second one, whose name this doesn't give: not known to be the boat's.
            if (lans.wifiCount() > 1) ssids.put("")
            // Android may not say yet (the location permission given since, or just after
            // starting): asked again in a moment. Otherwise nothing changes to ask again, and
            // the boat network's connections stayed off and Settings read-only.
            wifiRetry.removeCallbacksAndMessages(null)
            if (name.isEmpty() && wifiWatched) wifiRetry.postDelayed({ tellWifi() }, 5_000L)
        }
        sendToCore(
            CoreHolder.get(this),
            org.json.JSONObject().put("cmd", "device_wifi").put("ssids", ssids)
                // Only mobile data, or nothing: never boat data.
                .put("no_local", boat == null).put("own", lans.own(boat)),
        )
        BoatLan.network = boat
    }

    // ---- Off screen only while needed: the core says why it's needed
    // (state.background); with the app out of sight and no reason for a few seconds, it stops.
    // It's a foreground service, with its notification saying why, only while there's a reason
    // (no notification for an app that will stop by itself). Android lets
    // it become one only while the app is on screen, which is where the reasons are turned on. ----
    private var foreground = false
    private var reasonsShown: List<String>? = null
    private var shownWhileVisible = true
    private var idleSince = 0L

    private fun lookAtBackground(state: org.json.JSONObject) {
        val list = state.optJSONArray("background")
        val reasons = (0 until (list?.length() ?: 0)).map { list!!.optString(it) }
        val visible = AppVisible.shown
        val changed = reasons != reasonsShown || visible != shownWhileVisible
        reasonsShown = reasons
        shownWhileVisible = visible
        if (reasons.isNotEmpty() && !foreground) {
            startInForeground()
        } else if (reasons.isEmpty() && foreground && visible) {
            stopForeground(STOP_FOREGROUND_REMOVE)
            foreground = false
        } else if (changed && foreground) {
            getSystemService(NotificationManager::class.java).notify(NOTIFICATION, runningNotification(reasons))
        }
        val now = android.os.SystemClock.elapsedRealtime()
        if (visible || reasons.isNotEmpty()) {
            idleSince = 0L
        } else if (idleSince == 0L) {
            idleSince = now
        } else if (now - idleSince >= IDLE_STOP_MS) {
            android.util.Log.i("OpenWater", "nothing needs running off screen: stopping")
            stopSelf()
        }
    }

    /**
     * "Monitoring in background" and why, or while nothing needs it, that it stops when the app
     * is left. Tapping it opens the app; Settings opens Settings, Alarms.
     */
    private fun runningNotification(reasons: List<String>): Notification {
        val open = PendingIntent.getActivity(
            this, 0, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE
        )
        val settings = PendingIntent.getActivity(
            this, 1,
            Intent(this, MainActivity::class.java).putExtra(MainActivity.OPEN, MainActivity.OPEN_ALARMS)
                .addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        val why = reasons.mapNotNull { ReasonWords[it] }
        val text = if (why.isEmpty()) "Stops when you leave OpenWater."
        else why.joinToString(", ").replaceFirstChar { it.uppercase() } + ". Uses battery while the screen is off."
        return Notification.Builder(this, CHANNEL)
            .setSmallIcon(R.drawable.ic_notification)
            // (The app's own name while nothing needs it: a debug build can be beside the Store's.)
            .setContentTitle(if (why.isEmpty()) applicationInfo.loadLabel(packageManager) else "Monitoring in background")
            .setContentText(text)
            .setStyle(Notification.BigTextStyle().bigText(text))
            .setContentIntent(open)
            .addAction(Notification.Action.Builder(null, "Settings", settings).build())
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .build()
    }

    private fun startInForeground() {
        val manager = getSystemService(NotificationManager::class.java)
        manager.createNotificationChannel(
            NotificationChannel(CHANNEL, "Boat data", NotificationManager.IMPORTANCE_LOW)
        )
        val notification = runningNotification(reasonsShown ?: emptyList())
        // Boat data over the network, and this device's GPS only where it's allowed: from Android
        // 14, the location type without the permission crashes the app, or with it
        // when Android starts the service again with the app out of sight.
        val boat = ServiceInfo.FOREGROUND_SERVICE_TYPE_CONNECTED_DEVICE
        if (hasLocation()) {
            try {
                startForeground(NOTIFICATION, notification, boat or ServiceInfo.FOREGROUND_SERVICE_TYPE_LOCATION)
                foreground = true
                return
            } catch (e: SecurityException) {
                android.util.Log.w("OpenWater", "no location type: $e")
            } catch (e: IllegalStateException) {
                // Out of sight (Android 12+ refuses): tried again when the app is next shown.
                android.util.Log.w("OpenWater", "can't run off screen now: $e")
                return
            }
        }
        try {
            startForeground(NOTIFICATION, notification, boat)
            foreground = true
        } catch (e: IllegalStateException) {
            android.util.Log.w("OpenWater", "can't run off screen now: $e")
        }
    }

    // The CPU and Wi-Fi stay up with the screen off: without them the core's threads and the
    // network sleep, and boat data stops (what S3 measures the battery cost of).
    private fun holdAwake() {
        if (wakeLock == null) {
            wakeLock = getSystemService(PowerManager::class.java)
                .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "OpenWater:core")
                .apply { acquire() }
        }
        if (wifiLock == null) {
            @Suppress("DEPRECATION")
            wifiLock = (applicationContext.getSystemService(Context.WIFI_SERVICE) as WifiManager)
                .createWifiLock(WifiManager.WIFI_MODE_FULL_LOW_LATENCY, "OpenWater:core")
                .apply { acquire() }
        }
    }

    private fun hasLocation() =
        checkSelfPermission(Manifest.permission.ACCESS_FINE_LOCATION) == PackageManager.PERMISSION_GRANTED

    /**
     * Each connection's last damaged line, logged once (the core's last_bad): what a device
     * sends that isn't NMEA as we read it shows in `adb logcat -s OpenWater`.
     */
    private val damagedLogged = HashMap<String, String>()

    private fun logDamaged(state: org.json.JSONObject) {
        val list = state.optJSONArray("connections") ?: return
        for (i in 0 until list.length()) {
            val c = list.optJSONObject(i) ?: continue
            val bad = c.optString("last_bad").takeIf { !c.isNull("last_bad") && it.isNotEmpty() } ?: continue
            val id = c.optString("id")
            if (damagedLogged[id] == bad) continue
            damagedLogged[id] = bad
            android.util.Log.w("OpenWater", "damaged from $id (${c.optLong("bad_sentences")} so far): $bad")
        }
    }

    /**
     * This device's GPS turned off or on in Settings, Connections ("connections.device_gps"):
     * stop or start listening to the chip.
     */
    private fun followGpsSwitch(values: org.json.JSONObject) {
        val on = values.settingOn("connections.device_gps")
        if (!on && locations != null) stopGps() else if (on && locations == null) startGps()
    }

    private fun stopGps() {
        locations?.let {
            it.removeNmeaListener(nmea)
            it.removeUpdates(keepOn)
        }
        locations = null
        gpsThread?.quitSafely()
        gpsThread = null
    }

    @SuppressLint("MissingPermission") // checked by hasLocation()
    private fun startGps() {
        if (locations != null || !hasLocation()) return
        // Turned off in Settings, Connections: not listened to (read from the core's settings).
        val values = runCatching {
            org.json.JSONObject(CoreHolder.get(this).stateJson()).optJSONObject("settings")?.optJSONObject("values")
        }.getOrNull()
        if (values?.settingOn("connections.device_gps") == false) return
        val lm = getSystemService(LocationManager::class.java)
        if (!lm.isProviderEnabled(LocationManager.GPS_PROVIDER)) return
        val thread = android.os.HandlerThread("gps").also { it.start() }
        gpsThread = thread
        lm.addNmeaListener(nmea, Handler(thread.looper))
        lm.requestLocationUpdates(LocationManager.GPS_PROVIDER, 1000L, 0f, keepOn, thread.looper)
        locations = lm
    }

    override fun onDestroy() {
        wifiRetry.removeCallbacksAndMessages(null)
        if (wifiWatched) runCatching { getSystemService(android.net.ConnectivityManager::class.java)?.unregisterNetworkCallback(networks) }
        if (wifiWatched) runCatching { getSystemService(android.net.ConnectivityManager::class.java)?.unregisterNetworkCallback(internet) }
        wifiWatched = false
        lans.clear()
        BoatLan.network = null
        multicast?.takeIf { it.isHeld }?.release()
        stopGps()
        alarmsStopped = true
        alarmRead.removeCallbacks(alarmLook)
        alarmReader.quitSafely()
        alarmHandler.removeCallbacksAndMessages(null)
        sound?.release()
        sound = null
        getSystemService(NotificationManager::class.java).cancel(ALARM_NOTIFICATION)
        wakeLock?.takeIf { it.isHeld }?.release()
        wifiLock?.takeIf { it.isHeld }?.release()
        super.onDestroy()
    }

    companion object {
        private const val CHANNEL = "boat-data"
        private const val NOTIFICATION = 1
        /**
         * Off screen with nothing needing it this long: stopped (a moment's grace, as the app
         * is left to pick a file, say, and comes straight back).
         */
        private const val IDLE_STOP_MS = 5_000L
        /** The core's reasons (state.background), in words, lower case: joined after the first. */
        private val ReasonWords = mapOf(
            "anchor" to "anchor alarm", "timer" to "timer", "track" to "recording a track", "test" to "test alarm",
            "ships" to "ships passing close", "beacons" to "rescue beacons", "dangers" to "dangers ahead",
        )
        const val SILENCE = "com.openwaterplotter.chartplotter.SILENCE"
        private const val ALARM_CHANNEL = "alarms"
        private const val ALARM_NOTIFICATION = 2
    }
}

internal fun nmeaChecksumOk(line: String): Boolean {
    val star = line.lastIndexOf('*')
    if (!line.startsWith("$") || star < 1 || star + 3 > line.length) return false
    var sum = 0
    for (i in 1 until star) sum = sum xor line[i].code
    return line.substring(star + 1, star + 3).toIntOrNull(16) == sum
}

// RMC and GGA sentences for an Android location, so it takes the same path as the GPS's own.
private fun sentencesFrom(location: Location): List<String> = gpsSentences(
    location.time,
    location.latitude,
    location.longitude,
    if (location.hasSpeed()) location.speed.toDouble() else null,
    if (location.hasBearing()) location.bearing.toDouble() else null,
    location.altitude,
)

/** RMC and GGA for a fix: [timeMs] since 1970 (UTC), degrees, [speed] in m/s and [bearing] in
 * degrees when known, [altitude] in metres. */
internal fun gpsSentences(timeMs: Long, latitude: Double, longitude: Double, speed: Double?, bearing: Double?, altitude: Double): List<String> {
    val utc = java.util.Calendar.getInstance(java.util.TimeZone.getTimeZone("UTC")).apply { timeInMillis = timeMs }
    val time = String.format(java.util.Locale.US, "%02d%02d%02d.00", utc.get(java.util.Calendar.HOUR_OF_DAY), utc.get(java.util.Calendar.MINUTE), utc.get(java.util.Calendar.SECOND))
    val date = String.format(java.util.Locale.US, "%02d%02d%02d", utc.get(java.util.Calendar.DAY_OF_MONTH), utc.get(java.util.Calendar.MONTH) + 1, utc.get(java.util.Calendar.YEAR) % 100)
    // Degrees and minutes to 1/10000 of a minute, rounded as one number: rounding the minutes
    // alone writes 59.99999' as 60.0000', which no parser takes.
    fun dm(value: Double, digits: Int): String {
        val units = kotlin.math.round(kotlin.math.abs(value) * 600_000).toLong()
        val d = units / 600_000
        val m = units % 600_000
        return String.format(java.util.Locale.US, "%0${digits}d%02d.%04d", d, m / 10_000, m % 10_000)
    }
    val lat = dm(latitude, 2) + "," + if (latitude >= 0) "N" else "S"
    val lon = dm(longitude, 3) + "," + if (longitude >= 0) "E" else "W"
    val sog = if (speed != null) String.format(java.util.Locale.US, "%.1f", speed / 0.514444) else ""
    val cog = if (bearing != null) String.format(java.util.Locale.US, "%.1f", bearing) else ""
    fun ck(body: String): String {
        var sum = 0
        for (c in body) sum = sum xor c.code
        return "$" + body + "*" + String.format("%02X", sum)
    }
    // Satellites and HDOP left empty: Android's location doesn't say them, and made-up ones would
    // show as a signal the GPS may not have (the core rates what it's given, vessel::signal_level).
    return listOf(
        ck("GPRMC,$time,A,$lat,$lon,$sog,$cog,$date,,,A"),
        ck("GPGGA,$time,$lat,$lon,1,,,${String.format(java.util.Locale.US, "%.1f", altitude)},M,,M,,"),
    )
}

