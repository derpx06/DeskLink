/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.helpers

import org.desklink.mobile.ui.compose.components.DeskToast
import android.app.Activity
import android.content.Context
import android.content.ContextWrapper
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.provider.Settings
import androidx.core.content.ContextCompat
import androidx.core.content.edit
import org.desklink.mobile.R

/**
 * An "Allow" button that does nothing is the worst answer. Once Android stops asking (the person said no twice, or "don't ask
 * again") a request returns "denied" at once with no dialog; from then on the only way is the app's own permission page, so that
 * is where the button goes, with one line saying why.
 */
object PermissionRecovery {
    private const val PREFS = "permissions_asked"

    /** Pure: the system will not ask again when we asked before and it offers no rationale. */
    fun mustOpenSettings(askedBefore: Boolean, showsRationale: Boolean): Boolean = askedBefore && !showsRationale

    @Volatile private var launchedAt = 0L

    /** Pure: an answer that comes back this fast with nothing granted was not asked of the person: the system had already said no for good. */
    fun systemDidNotAsk(elapsedMs: Long, anyGranted: Boolean): Boolean = !anyGranted && elapsedMs in 0..FAST_ANSWER_MS

    /** Pure: nothing granted and no rationale on offer after a request (markAsked has run) means "don't ask again": a slow tap on Deny too. */
    fun deniedForGood(anyGranted: Boolean, showsRationale: Boolean): Boolean = !anyGranted && !showsRationale

    const val FAST_ANSWER_MS = 350L

    /**
     * Call with the result of a request made through [requestOrExplain]. If the system gave its "no" without asking (it remembered
     * one from before this app knew, e.g. after the app's data was cleared), the app's permission page opens now, not on the next tap.
     */
    fun onResult(context: Context, anyGranted: Boolean, now: Long = android.os.SystemClock.elapsedRealtime(), declined: () -> Unit = {}): Boolean {
        val started = launchedAt
        val permissions = launchedFor
        launchedAt = 0L
        if (started == 0L) return false
        val activity = activityOf(context)
        val noRationale = activity != null && permissions.isNotEmpty() && permissions.none { activity.shouldShowRequestPermissionRationale(it) }
        if (!systemDidNotAsk(now - started, anyGranted) && !deniedForGood(anyGranted, noRationale.not())) return false
        // The Open settings primer when this screen can draw one (its Not now and Open settings call [declined]); else the page at once.
        if (!org.desklink.mobile.ui.compose.components.PrimerGate.showBlocked(context, permissions, declined)) openSettings(context)
        return true
    }

    @Volatile private var launchedFor: List<String> = emptyList()

    fun openSettings(context: Context) {
        DeskToast.show(context, R.string.permission_blocked_hint, true)
        runCatching {
            context.startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", context.packageName, null)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        }
    }

    fun markAsked(context: Context, permissions: Collection<String>) =
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit { permissions.forEach { putBoolean(it, true) } }

    private fun asked(context: Context, permission: String) = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getBoolean(permission, false)

    fun activityOf(context: Context): Activity? {
        var current: Context? = context
        while (current is ContextWrapper) {
            if (current is Activity) return current
            current = current.baseContext
        }
        return null
    }

    /** The permissions of [permissions] that are missing and that Android will no longer ask for. */
    fun blocked(context: Context, permissions: Collection<String>): List<String> {
        val activity = activityOf(context) ?: return emptyList()
        return permissions.filter {
            ContextCompat.checkSelfPermission(context, it) != PackageManager.PERMISSION_GRANTED &&
                mustOpenSettings(asked(context, it), activity.shouldShowRequestPermissionRationale(it))
        }
    }

    /** For callers that ask with a bare `requestPermissions` (Java too): a permission Android will no longer ask for opens the app's page, else [launch] asks. */
    @JvmStatic
    fun askOrOpenSettings(activity: Activity, permissions: Array<String>, launch: Runnable) {
        if (blocked(activity, permissions.toList()).isNotEmpty()) openSettings(activity)
        else requestOrExplain(activity, permissions) { launch.run() }
    }

    /**
     * Asks through [launch], always: [blocked] is only a guess (after a grant revoked in system settings Android asks again), so
     * the request is tried first and, if Android answers "no" at once without asking, [onResult] opens the app's permission page.
     * Returns whether it launched the request.
     */
    fun requestOrExplain(context: Context, permissions: Array<String>, auto: Boolean = false, onDeclined: () -> Unit = {}, launch: (Array<String>) -> Unit): Boolean =
        // The primer (PermissionPrimer.kt) comes first where the app asks by itself; Continue then runs this launch.
        org.desklink.mobile.ui.compose.components.PrimerGate.request(context, permissions, auto, onDeclined) {
            markAsked(context, permissions.toList())
            launchedAt = android.os.SystemClock.elapsedRealtime()
            launchedFor = permissions.toList()
            launch(permissions)
        }
}
