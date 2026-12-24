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

    /**
     * Pure: a rationale was on offer before the request and is gone after a "no": that was the last one. With none before either, the
     * person only closed Android's dialog (Back, a tap beside it), which is no answer: Android asks again. One known to be refused for good
     * before counts as [showedRationale] when the answer came within [SLOW_ANSWER_MS]: a slow phone gives its automatic "no" later than
     * [FAST_ANSWER_MS]. Later than both, a person closed the dialog: the permission was allowed and taken away again in Settings since.
     */
    fun deniedForGood(anyGranted: Boolean, showedRationale: Boolean, showsRationale: Boolean): Boolean = !anyGranted && showedRationale && !showsRationale

    const val FAST_ANSWER_MS = 350L
    /** Generous on purpose: too short leaves a slow phone with an Allow that does nothing, too long only offers Settings once too often. */
    const val SLOW_ANSWER_MS = 3_000L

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
        val shows = activity == null || permissions.isEmpty() || permissions.any { activity.shouldShowRequestPermissionRationale(it) }
        val blocked = systemDidNotAsk(now - started, anyGranted) || deniedForGood(anyGranted, showedRationale || (now - started <= SLOW_ANSWER_MS && permissions.any { asked(context, it) }), shows)
        markAsked(context, permissions, blocked)
        if (!blocked) return false
        // The Open settings primer when this screen can draw one (its Not now and Open settings call [declined]); else the page at once.
        if (!org.desklink.mobile.ui.compose.components.PrimerGate.showBlocked(context, permissions, declined)) openSettings(context)
        return true
    }

    @Volatile private var launchedFor: List<String> = emptyList()
    @Volatile private var showedRationale = false

    fun openSettings(context: Context) {
        DeskToast.show(context, R.string.permission_blocked_hint, true)
        runCatching {
            context.startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", context.packageName, null)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        }
    }

    /** Remembers that Android said no to [permissions] for good; or, after any other answer, that it did not. */
    fun markAsked(context: Context, permissions: Collection<String>, blocked: Boolean = true) =
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit { permissions.forEach { if (blocked) putBoolean(it, true) else remove(it) } }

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

    /** [requestOrExplain] for callers that ask with a bare `requestPermissions` (Java too); their onRequestPermissionsResult calls [onResult]. */
    @JvmStatic
    fun ask(activity: Activity, permissions: Array<String>, launch: Runnable) {
        requestOrExplain(activity, permissions) { launch.run() }
    }

    /**
     * Asks through [launch], always: [blocked] is only a guess (after a grant revoked in system settings Android asks again), so
     * the request is tried first and, if Android answers "no" at once without asking, [onResult] opens the app's permission page.
     * Returns whether it launched the request.
     */
    fun requestOrExplain(context: Context, permissions: Array<String>, auto: Boolean = false, onDeclined: () -> Unit = {}, launch: (Array<String>) -> Unit): Boolean =
        // The primer (PermissionPrimer.kt) comes first where the app asks by itself; Continue then runs this launch.
        org.desklink.mobile.ui.compose.components.PrimerGate.request(context, permissions, auto, onDeclined) {
            val activity = activityOf(context)
            showedRationale = activity != null && permissions.any { activity.shouldShowRequestPermissionRationale(it) }
            launchedAt = android.os.SystemClock.elapsedRealtime()
            launchedFor = permissions.toList()
            launch(permissions)
        }
}
