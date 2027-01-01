/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.mousereceiver

import org.desklink.mobile.ui.compose.components.DeskToast
import android.Manifest
import android.app.PendingIntent
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.activity.compose.setContent
import androidx.compose.material3.Text
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.res.stringResource
import org.desklink.mobile.ui.compose.DeskLinkTheme
import org.desklink.mobile.ui.compose.components.AccessibilityDisclosureDialog
import org.desklink.mobile.ui.compose.components.DeskDialog
import org.desklink.mobile.ui.compose.components.DialogAction
import androidx.appcompat.app.AppCompatActivity
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import org.desklink.mobile.R
import org.desklink.mobile.helpers.NotificationHelper

/**
 * Turning on DeskLink's accessibility service (desk control, typing on the phone, locking it),
 * step by step. On Android 13+ a sideloaded app's service is greyed out as a "Restricted setting"
 * until App info → ⋮ → Allow restricted settings, which nobody finds unaided, so the steps say so
 * and both screens are one tap away. Re-checked on every return; closes itself once it is on.
 */
class AccessibilitySetupActivity : AppCompatActivity() {
    /** What is on screen now: the disclosure first, then the steps (re-chosen on every return), or nothing. */
    private enum class Step { NONE, DISCLOSURE, STEPS }
    private var step by mutableStateOf(Step.NONE)

    override fun onCreate(savedInstanceState: android.os.Bundle?) {
        super.onCreate(savedInstanceState)
        // The "Fix Glide" notification brought the person here: its button does not take it away by itself.
        androidx.core.app.NotificationManagerCompat.from(this).cancel(org.desklink.mobile.plugins.inputdevicesreceiver.FIX_GLIDE_ID)
        // Allow on a desk's Glide ask, with the service not running: the switch for that desk goes on (the person tapped
        // Allow), then the steps for the service below.
        if (savedInstanceState == null) intent.getStringExtra(EXTRA_ALLOW_GLIDE)?.let {
            org.desklink.mobile.plugins.inputdevicesreceiver.InputDevicesReceiverPlugin.answered(this, it, allow = true)
        }
        setContent {
            DeskLinkTheme(this) {
                when (step) {
                    Step.DISCLOSURE -> AccessibilityDisclosureDialog(
                        onAgree = { acceptDisclosure(this@AccessibilitySetupActivity); choose() },
                        onDeny = { finish() },
                    )
                    Step.STEPS -> org.desklink.mobile.ui.compose.screen.onboarding.AccessibilityGuideScreen(
                        restart = enabled(this@AccessibilitySetupActivity),
                        onOpenSettings = { open(Intent(Settings.ACTION_ACCESSIBILITY_SETTINGS)) },
                        onAppInfo = { open(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", packageName, null))) },
                        onClose = { finish() },
                        restrictedHint = Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU,
                    )
                    Step.NONE -> Unit
                }
            }
        }
    }

    override fun onResume() {
        super.onResume()
        NotificationManagerCompat.from(this).cancel(NOTIFICATION_ASK)
        if (running()) {
            DeskToast.system(this, R.string.accessibility_setup_done)
            return finish()
        }
        choose()
        // The service binds a moment after its switch goes on, and the person may be back before it has: look again.
        recheck.removeCallbacksAndMessages(null)
        for (delay in longArrayOf(500, 1500)) recheck.postDelayed({
            if (!isFinishing && running()) { DeskToast.system(this, R.string.accessibility_setup_done); finish() }
        }, delay)
    }

    /** The gate was asked once to switch the service on by itself (its answer: on, or the steps by hand). */
    private var triedItself = false

    private val recheck = android.os.Handler(android.os.Looper.getMainLooper())

    override fun onPause() {
        recheck.removeCallbacksAndMessages(null)
        super.onPause()
    }

    /** Prominent disclosure and consent first: nothing sends the person to Accessibility settings before they said yes. */
    private fun choose() {
        if (disclosureAccepted(this) && !triedItself && AccessibilityGate.managed(this)) return switchOnItself()
        step = if (!disclosureAccepted(this)) Step.DISCLOSURE else Step.STEPS
    }

    /** Where DeskLink may switch its service on itself, "Agree" is all it takes; the steps by hand only when that did not work. */
    private fun switchOnItself() {
        triedItself = true
        step = Step.NONE
        org.desklink.mobile.helpers.ThreadHelper.execute {
            val on = AccessibilityGate.acquire(applicationContext) != null
            runOnUiThread {
                if (isFinishing || isDestroyed) return@runOnUiThread
                if (on) { DeskToast.system(this, R.string.accessibility_setup_done); finish() } else step = Step.STEPS
            }
        }
    }


    private fun open(intent: Intent) {
        // Never closes the screen on failure: the person is told and sent to app info instead.
        org.desklink.mobile.helpers.SystemSettingsOpener.open(this, intent)
    }

    companion object {
        private const val NOTIFICATION_ASK = 1739

        /** The desk whose Glide ask the person allowed (the switch for it goes on). */
        const val EXTRA_ALLOW_GLIDE = "allowGlideFor"

        private const val PREFS = "accessibility_disclosure"
        private const val KEY_ACCEPTED_AT = "accepted_at"

        /** The person read what the service can see and do, and agreed. */
        fun disclosureAccepted(context: Context): Boolean =
            context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getLong(KEY_ACCEPTED_AT, 0L) > 0L

        fun acceptDisclosure(context: Context) =
            context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit().putLong(KEY_ACCEPTED_AT, System.currentTimeMillis()).apply()

        /** Bound and working: what every feature actually needs. */
        fun running() = MouseReceiverService.instance != null

        /** Switched on in Settings (it may not be bound yet, or Android stopped it). */
        fun enabled(context: Context): Boolean {
            val ours = ComponentName(context, MouseReceiverService::class.java)
            return Settings.Secure.getString(context.contentResolver, Settings.Secure.ENABLED_ACCESSIBILITY_SERVICES)
                .orEmpty().split(':').any { ComponentName.unflattenFromString(it) == ours }
        }

        fun open(context: Context) = context.startActivity(
            Intent(context, AccessibilitySetupActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
        )

        private const val KEY_WAS_RUNNING = "was_running"
        private const val KEY_TOLD_STOPPED = "told_stopped"
        private fun prefs(context: Context) = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)

        /** The service is bound ([running] = true); remembered so a later stop that the person did not make is seen. */
        fun markRunning(context: Context) =
            prefs(context).edit().putBoolean(KEY_WAS_RUNNING, true).putBoolean(KEY_TOLD_STOPPED, false).apply()

        /** Switched off while the app ran (the person, in Settings): not Android's doing, nothing to tell. */
        fun markSwitchedOff(context: Context) = prefs(context).edit().putBoolean(KEY_WAS_RUNNING, false).putBoolean(KEY_GATE_OWNS, false).apply()

        private const val KEY_GATE_OWNS = "gate_switched_on"

        /** [AccessibilityGate] switched the service on, not the person: it may switch it off again. */
        fun markGateOwns(context: Context) = prefs(context).edit().putBoolean(KEY_GATE_OWNS, true).apply()
        fun gateOwns(context: Context) = prefs(context).getBoolean(KEY_GATE_OWNS, false)

        /**
         * It was running and went without being switched off while the app ran: ColorOS (and some other builds) turn an
         * app's accessibility service off when the app is force-stopped or updated, and Android may leave it on in
         * Settings but unbound. Control, typing and Glide then stop with no word, so this is said.
         */
        fun stoppedByAndroid(context: Context): Boolean = !running() && prefs(context).getBoolean(KEY_WAS_RUNNING, false)

        /** Once per stop: a notification one tap from the setup (which says "off and on again" when it is still on). */
        fun tellIfStopped(context: Context) {
            if (!stoppedByAndroid(context) || prefs(context).getBoolean(KEY_TOLD_STOPPED, false)) return
            android.util.Log.w("MouseReceiverService", "accessibility service is not running after it ran, not switched off while the app ran (enabled in settings: ${enabled(context)})")
            prefs(context).edit().putBoolean(KEY_TOLD_STOPPED, true).apply()
            notify(context, context.getString(R.string.accessibility_stopped_title), context.getString(R.string.accessibility_stopped_text))
        }

        private val toldControl = java.util.concurrent.ConcurrentHashMap<String, String>()

        /**
         * A viewer wanted control with its view and Accessibility is off: one notification per share (a tap opens this guided
         * setup, with the ColorOS "restricted setting" steps), never a repeat for the same share; the viewer's Ask again starts a
         * new share and so says it once more.
         */
        fun tellControlWanted(context: Context, deviceId: String, sessionId: String, peerName: String, again: Boolean = false) {
            // [again]: the viewer's person pressed "Ask to turn on" on this very share, so it is said once more (it replaces the last).
            if (toldControl.put(deviceId, sessionId) == sessionId && !again) return
            // The ask machinery's heads-up ("<peer> asks to control this device", Allow opens this setup) and, with notifications
            // off on a fresh install, the banner in the app: a plain notice here was easy to miss behind Android's share sheet.
            org.desklink.mobile.plugins.desksettings.Asks.onAsked(context, deviceId, peerName, org.desklink.mobile.plugins.desksettings.Asks.Feature.CONTROL, on = false)
        }

        /** The share carries on over a new connection as [sessionId]: what was told about it stays told. */
        fun shareCarriesOn(deviceId: String, sessionId: String) {
            toldControl.computeIfPresent(deviceId) { _, _ -> sessionId }
        }

        private fun notify(context: Context, title: String, text: String) {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
                ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
            ) {
                // The control-denied reason already told the desk; with notifications off the person cannot be told here.
                android.util.Log.w("MouseReceiverService", "accessibility notice not shown: notifications are off")
                return
            }
            val open = Intent(context, AccessibilitySetupActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            val tap = PendingIntent.getActivity(context, NOTIFICATION_ASK, open, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
            NotificationManagerCompat.from(context).notify(
                NOTIFICATION_ASK,
                NotificationCompat.Builder(context, NotificationHelper.Channels.REQUESTS)
                    .setSmallIcon(R.drawable.ic_notification)
                    .setContentTitle(title)
                    .setContentText(text)
                    .setStyle(NotificationCompat.BigTextStyle().bigText(text))
                    .setContentIntent(tap)
                    .setAutoCancel(true)
                    .addAction(0, context.getString(R.string.remote_control_turn_on), tap)
                    .build(),
            )
        }
    }
}
