package com.openwaterplotter.chartplotter

import android.Manifest
import android.app.Activity
import android.app.NotificationManager
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable
import androidx.compose.runtime.State
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.platform.LocalContext
import kotlinx.coroutines.delay

// Asking Android for location and notifications (issue #49). The first run asks once, after
// saying why (StartScreens); after that, only the user's own tap on an Allow button asks again,
// on the page that needs it: Connections for location, Alarms for notifications. Android stops
// showing its question after two refusals, so from then on the same button opens the app's page
// in Android's settings.

private const val PREFS = "permissions"

/** Precise location: this device's GPS, and the Wi-Fi's name (Android 10 on). */
internal fun locationAllowed(context: Context) =
    context.checkSelfPermission(Manifest.permission.ACCESS_FINE_LOCATION) == PackageManager.PERMISSION_GRANTED

/** Notifications shown: refused when asked (Android 13 on), or turned off in Android's settings. */
internal fun notificationsAllowed(context: Context) =
    context.getSystemService(NotificationManager::class.java)?.areNotificationsEnabled() != false

/** Kept when Android is asked, so a question it won't show any more can be told from a first one. */
internal fun markAsked(context: Context, permissions: Collection<String>) {
    val edit = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit()
    permissions.forEach { edit.putBoolean("asked:$it", true) }
    edit.apply()
}

/**
 * Whether `check` holds, looked at every second: an answer can come from Android's settings, with
 * the app in the background, as well as from its question.
 */
@Composable
internal fun allowedNow(check: (Context) -> Boolean): State<Boolean> {
    val context = LocalContext.current
    return produceState(check(context)) {
        while (true) {
            value = check(context)
            delay(1000)
        }
    }
}

/**
 * What an Allow button does: Android's question for `permissions`, or where Android won't ask
 * (refused twice before, given already, or nothing to ask: notifications before Android 13),
 * `settings`.
 * `onGiven` when the first of them is given.
 */
@Composable
internal fun rememberAllow(permissions: Array<String>, settings: Intent, onGiven: () -> Unit = {}): () -> Unit {
    val context = LocalContext.current
    val given by rememberUpdatedState(onGiven)
    var askedAt by remember { mutableLongStateOf(0L) }
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) { got ->
        if (got[permissions.first()] == true) given()
        // Refused at once, with no question shown: Android won't ask, though nothing was kept
        // to say so (refused twice in a version before these were kept).
        else if (android.os.SystemClock.elapsedRealtime() - askedAt < 400) runCatching { context.startActivity(settings) }
    }
    return {
        val first = permissions.firstOrNull()
        val asked = first != null && context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getBoolean("asked:$first", false)
        // False both before the first question and after the last one: told apart by asked.
        val rationale = first != null && (context as? Activity)?.shouldShowRequestPermissionRationale(first) == true
        // Given already, yet an Allow button shown: notifications turned off in Android's settings.
        val granted = permissions.all { context.checkSelfPermission(it) == PackageManager.PERMISSION_GRANTED }
        if (first == null || granted || (asked && !rationale)) {
            runCatching { context.startActivity(settings) }
        } else {
            markAsked(context, permissions.toList())
            askedAt = android.os.SystemClock.elapsedRealtime()
            ask.launch(permissions)
        }
    }
}

/** Allow location: precise, or approximate if that's all the user gives (then the GPS stays off). */
@Composable
internal fun rememberAllowLocation(onGiven: () -> Unit = {}): () -> Unit {
    val context = LocalContext.current
    return rememberAllow(
        arrayOf(Manifest.permission.ACCESS_FINE_LOCATION, Manifest.permission.ACCESS_COARSE_LOCATION),
        Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", context.packageName, null)),
        onGiven,
    )
}

/** Allow notifications: asked from Android 13 on; before it, only Android's settings turn them on. */
@Composable
internal fun rememberAllowNotifications(): () -> Unit {
    val context = LocalContext.current
    return rememberAllow(
        if (Build.VERSION.SDK_INT >= 33) arrayOf(Manifest.permission.POST_NOTIFICATIONS) else emptyArray(),
        Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).putExtra(Settings.EXTRA_APP_PACKAGE, context.packageName),
    )
}
