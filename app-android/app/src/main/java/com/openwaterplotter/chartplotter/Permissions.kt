package com.openwaterplotter.chartplotter

import android.Manifest
import android.app.Activity
import android.app.NotificationManager
import android.content.Context
import android.content.ContextWrapper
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
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.lifecycle.compose.LifecycleResumeEffect

// Asking Android for location and notifications (FR-GPS-003). The first run asks once, after
// saying why (StartScreens); after that, only the user's own tap on an Allow button asks again,
// on the page that needs it: Connections for location, Alarms for notifications. Where Android
// won't show its question any more, the same button opens the app's page in Android's settings.

private const val PREFS = "permissions"
// Kept on the device only (permissions.xml isn't backed up): a device restored from a backup
// skips the first run, so without either key it hasn't been asked yet (FirstRun.decide).
private const val ASKED = "asked"
// The key installs that asked at every start kept; such a device has been asked.
private const val ASKED_AT_START = "asked_at_start"

/** Precise location: this device's GPS, and the Wi-Fi's name (Android 10 on). */
internal fun locationAllowed(context: Context) =
    context.checkSelfPermission(Manifest.permission.ACCESS_FINE_LOCATION) == PackageManager.PERMISSION_GRANTED

/** Notifications shown: refused when asked (Android 13 on), or turned off in Android's settings. */
internal fun notificationsAllowed(context: Context) =
    context.getSystemService(NotificationManager::class.java)?.areNotificationsEnabled() != false

/** The first run's question was answered on this device, even with "Not now". */
internal fun markAsked(context: Context) {
    context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit().putBoolean(ASKED, true).apply()
}

internal fun askedOnThisDevice(context: Context): Boolean {
    val p = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
    return p.contains(ASKED) || p.contains(ASKED_AT_START)
}

/**
 * Whether `check` holds, looked at again each time the app comes back on screen: an answer
 * given in Android's settings, or to its question, reaches the app only then.
 */
@Composable
internal fun allowedNow(check: (Context) -> Boolean): State<Boolean> {
    val context = LocalContext.current
    val allowed = remember { mutableStateOf(check(context)) }
    LifecycleResumeEffect(Unit) {
        allowed.value = check(context)
        onPauseOrDispose {}
    }
    return allowed
}

// The activity under `context`: inside a Compose Dialog (the first run's screens) it's a wrapper.
private tailrec fun activityOf(context: Context): Activity? = when (context) {
    is Activity -> context
    is ContextWrapper -> activityOf(context.baseContext)
    else -> null
}

private fun rationale(context: Context, permission: String?) =
    permission != null && activityOf(context)?.shouldShowRequestPermissionRationale(permission) == true

/**
 * What an Allow button does: Android's question for `permissions`, or, where Android shows none,
 * `settings`: nothing to ask (notifications before Android 13), given already (notifications
 * turned off in Android's settings), or refused for good. `onGiven` when one of them is given.
 */
@Composable
internal fun rememberAllow(permissions: Array<String>, settings: Intent, onGiven: () -> Unit = {}): () -> Unit {
    val context = LocalContext.current
    val given by rememberUpdatedState(onGiven)
    // While Android's question is up, a second tap does nothing. Kept over a rotation, as the
    // answer comes to the new activity.
    var asking by rememberSaveable { mutableStateOf(false) }
    var rationaleBefore by rememberSaveable { mutableStateOf(false) }
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) { got ->
        asking = false
        when {
            // No answer: the question was backed out of or cut short (Android's documented
            // cancellation). It can be asked again.
            got.isEmpty() -> {}
            // Approximate location instead of precise is an answer too.
            got.values.any { it } -> given()
            // Refused with no explanation wanted before or after: Android refused without showing
            // its question (twice refused, "Don't ask again", or set in its settings), so its
            // settings are where this can be changed. A refusal to a question that was shown
            // leaves the explanation wanted, or follows one that was, and stays an answer.
            !rationaleBefore && !rationale(context, permissions.firstOrNull()) -> runCatching { context.startActivity(settings) }
        }
    }
    return remember(permissions.toList(), settings) {
        {
            val granted = permissions.isNotEmpty() &&
                permissions.all { context.checkSelfPermission(it) == PackageManager.PERMISSION_GRANTED }
            when {
                asking -> {}
                permissions.isEmpty() || granted -> runCatching { context.startActivity(settings) }
                else -> {
                    rationaleBefore = rationale(context, permissions.first())
                    asking = true
                    ask.launch(permissions)
                }
            }
        }
    }
}

/** Allow location: precise, or approximate if that's all the user gives (then the GPS stays off). */
@Composable
internal fun rememberAllowLocation(onGiven: () -> Unit = {}): () -> Unit {
    val context = LocalContext.current
    val permissions = remember { arrayOf(Manifest.permission.ACCESS_FINE_LOCATION, Manifest.permission.ACCESS_COARSE_LOCATION) }
    val settings = remember { Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", context.packageName, null)) }
    return rememberAllow(permissions, settings, onGiven)
}

/** Allow notifications: asked from Android 13 on; before it, only Android's settings turn them on. */
@Composable
internal fun rememberAllowNotifications(): () -> Unit {
    val context = LocalContext.current
    val permissions = remember { if (Build.VERSION.SDK_INT >= 33) arrayOf(Manifest.permission.POST_NOTIFICATIONS) else emptyArray() }
    val settings = remember {
        Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).putExtra(Settings.EXTRA_APP_PACKAGE, context.packageName)
    }
    return rememberAllow(permissions, settings)
}
