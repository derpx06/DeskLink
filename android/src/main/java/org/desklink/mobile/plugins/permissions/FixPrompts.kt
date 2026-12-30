/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.plugins.permissions

import android.app.Notification
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.util.Log
import androidx.compose.runtime.mutableStateListOf
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import org.desklink.mobile.DeskLinkApplication
import org.desklink.mobile.Device
import org.desklink.mobile.R
import org.desklink.mobile.helpers.NotificationHelper
import org.desklink.mobile.plugins.desksettings.Asks

/**
 * A peer's `desklink.fix.request` on this phone (docs/HEALTH.md sections 4 to 6): a notification "<computer> asks to <words>"
 * with Fix and Not now, and the same prompt as a banner in the app (so notifications turned off still reach the person once it
 * is open). Nothing is changed by the request; Fix opens the one page or prompt of [FixTargets] where the person does it.
 */
object FixPrompts {
    private const val TAG = "DeskLink/FixPrompts"
    private const val NOTICE_ID = 4419

    /** A prompt waiting for the person. The words come from [fix], never from the peer. */
    data class Incoming(val deskId: String, val deskName: String, val fix: Health.Fix, val feature: String, val id: String, val at: Long, val nonce: Long = 0)

    val incoming = mutableStateListOf<Incoming>()

    internal val gate = FixPromptGate()

    fun tag(deskId: String, feature: String, id: String) = "fix-$feature-$id-$deskId"

    /** The prompts still waiting: younger than the asker's own wait. */
    fun waiting(now: Long = System.currentTimeMillis()): List<Incoming> = synchronized(incoming) { incoming.filter { now - it.at < Asks.WAIT_MS } }

    /** What became of a request. */
    enum class Handled { UNSUPPORTED, ALREADY_FINE, REPEAT, CAPPED, PROMPTED }

    /**
     * [r] from [device]: the prompt goes up, or the reason it did not is returned (and logged; the report says `unsupported`).
     * [unmet] is [LocalHealth.req]'s ids now; [switchOn] reads a per-desk switch.
     */
    fun onRequest(context: Context, device: Device, r: FixRequest, unmet: Set<String>, switchOn: (Asks.Feature) -> Boolean, now: Long = System.currentTimeMillis()): Handled {
        val fix = r.fix
        when (FixRequest.decide(r, unmet, switchOn)) {
            FixRequest.Companion.Verdict.UNSUPPORTED -> {
                Log.w(TAG, "${device.deviceId}: a fix request this phone cannot show (${r.fixName} for ${r.feature}/${r.id})")
                return Handled.UNSUPPORTED
            }
            FixRequest.Companion.Verdict.ALREADY_FINE -> {
                forget(context, device.deviceId, r.feature, r.id)
                return Handled.ALREADY_FINE
            }
            FixRequest.Companion.Verdict.PROMPT -> Unit
        }
        when (gate.admit(device.deviceId, r.feature, r.id)) {
            FixPromptGate.Verdict.REPEAT -> return Handled.REPEAT
            FixPromptGate.Verdict.CAPPED -> {
                Log.w(TAG, "${device.deviceId} asked too often: no more prompts this hour")
                return Handled.CAPPED
            }
            FixPromptGate.Verdict.SHOW -> Unit
        }
        fix!!
        synchronized(incoming) {
            incoming.removeAll { it.deskId == device.deviceId && it.feature == r.feature && it.id == r.id }
            incoming += Incoming(device.deviceId, device.name, fix, r.feature, r.id, now, r.nonce)
        }
        Log.i(TAG, "${device.deviceId} asks for ${fix.wire} (${r.feature}/${r.id})")
        // Blocked notifications are themselves a blocker (os.notifications): the banner in the app still shows the prompt.
        runCatching { post(context, NotificationManagerCompat.from(context), tag(device.deviceId, r.feature, r.id), notice(context, device.deviceId, device.name, fix, r.feature, r.id, r.nonce)) }
            .onFailure { Log.w(TAG, "The prompt could not be shown (${it.javaClass.simpleName})") }
        return Handled.PROMPTED
    }

    @android.annotation.SuppressLint("MissingPermission")
    private fun post(context: Context, manager: NotificationManagerCompat, tag: String, n: Notification) = manager.notify(tag, NOTICE_ID, n)

    /** The prompt and banner go: answered, fixed another way, or the peer gone. */
    fun forget(context: Context, deskId: String, feature: String, id: String) {
        runCatching { NotificationManagerCompat.from(context).cancel(tag(deskId, feature, id), NOTICE_ID) }
        synchronized(incoming) { incoming.removeAll { it.deskId == deskId && it.feature == feature && it.id == id } }
    }

    fun forgetAll(context: Context, deskId: String) {
        val mine = synchronized(incoming) { incoming.filter { it.deskId == deskId } }
        mine.forEach { forget(context, deskId, it.feature, it.id) }
        gate.forget(deskId)
    }

    const val ACTION_NOT_NOW = "org.desklink.mobile.fix.NOT_NOW"
    const val EXTRA_DESK = "deskId"
    const val EXTRA_FEATURE = "feature"
    const val EXTRA_ID = "id"
    const val EXTRA_NONCE = "n"
    const val EXTRA_FIX = "fix"
    const val EXTRA_NOW = "now"

    /** The problem is on THIS phone (nobody asked): Not now there is only "close". */
    const val EXTRA_LOCAL = "local"

    /** Opens [FixActivity]: [now] acts at once (the Fix button, after unlock); otherwise it first asks the person to confirm. */
    fun fixIntent(context: Context, deskId: String, fix: Health.Fix, feature: String, id: String, now: Boolean, local: Boolean = false, nonce: Long = 0): Intent =
        Intent(context, FixActivity::class.java)
            .putExtra(EXTRA_DESK, deskId).putExtra(EXTRA_FIX, fix.wire).putExtra(EXTRA_FEATURE, feature).putExtra(EXTRA_ID, id).putExtra(EXTRA_NOW, now).putExtra(EXTRA_LOCAL, local).putExtra(EXTRA_NONCE, nonce)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)

    fun notice(context: Context, deskId: String, deskName: String, fix: Health.Fix, feature: String, id: String, nonce: Long = 0): Notification {
        val tag = tag(deskId, feature, id)
        val flags = PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        // A body tap always confirms in the app; the Fix button acts at once, except for the fixes that must be confirmed there.
        val open = PendingIntent.getActivity(context, tag.hashCode(), fixIntent(context, deskId, fix, feature, id, now = false, nonce = nonce), flags)
        val notNow = PendingIntent.getBroadcast(
            context, tag.hashCode() + 1,
            Intent(context, Receiver::class.java).setAction(ACTION_NOT_NOW).putExtra(EXTRA_DESK, deskId).putExtra(EXTRA_FEATURE, feature).putExtra(EXTRA_ID, id).putExtra(EXTRA_NONCE, nonce),
            flags,
        )
        val public = NotificationCompat.Builder(context, NotificationHelper.Channels.REQUESTS)
            .setSmallIcon(R.drawable.ic_notification)
            .setContentTitle(context.getString(R.string.ask_public_title))
            .setContentText(context.getString(R.string.ask_public_text))
            .build()
        val text = context.getString(R.string.health_prompt_text)
        return NotificationCompat.Builder(context, NotificationHelper.Channels.REQUESTS)
            .setSmallIcon(R.drawable.ic_notification)
            .setContentTitle(context.getString(R.string.ask_prompt, deskName, fix.words))
            .setContentText(text)
            .setStyle(NotificationCompat.BigTextStyle().bigText(text))
            .setPriority(NotificationCompat.PRIORITY_HIGH)
            .setSilent(org.desklink.mobile.ui.MainActivity.shown)
            .setCategory(NotificationCompat.CATEGORY_RECOMMENDATION)
            .setVisibility(NotificationCompat.VISIBILITY_PRIVATE)
            .setPublicVersion(public)
            .setContentIntent(open)
            .apply {
                if (!FixTargets.sensitive(fix)) {
                    val doIt = PendingIntent.getActivity(context, tag.hashCode() + 2, fixIntent(context, deskId, fix, feature, id, now = true, nonce = nonce), flags)
                    // Never from the lock screen: unlock first.
                    addAction(NotificationCompat.Action.Builder(0, context.getString(R.string.health_fix), doIt).setAuthenticationRequired(true).build())
                }
            }
            .addAction(0, context.getString(R.string.ask_not_now), notNow)
            .setAutoCancel(true)
            .setTimeoutAfter(Asks.WAIT_MS)
            .build()
    }

    private fun device(deskId: String): Device? = runCatching { DeskLinkApplication.getInstance().getDevice(deskId) }.getOrNull()

    /** Not now (the notification, the banner or the confirm screen): the asker hears `declined` in this phone's next report. */
    fun notNow(context: Context, deskId: String, feature: String, id: String, nonce: Long = 0) {
        forget(context, deskId, feature, id)
        val device = device(deskId) ?: return
        org.desklink.mobile.helpers.ThreadHelper.execute {
            runCatching { device.getPlugin(PermissionsPlugin::class.java)?.answer(FixAnswer(feature, id, FixAnswer.Answer.DECLINED, nonce)) }
        }
    }

    /** Not now on the prompt. Not exported: no other app may answer for the person. */
    class Receiver : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            if (intent.action != ACTION_NOT_NOW) return
            val desk = intent.getStringExtra(EXTRA_DESK) ?: return
            val feature = intent.getStringExtra(EXTRA_FEATURE) ?: return
            val id = intent.getStringExtra(EXTRA_ID) ?: return
            notNow(context, desk, feature, id, intent.getLongExtra(EXTRA_NONCE, 0))
        }
    }
}
