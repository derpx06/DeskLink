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
import androidx.annotation.StringRes
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import org.desklink.mobile.DeskLinkApplication
import org.desklink.mobile.Device
import org.desklink.mobile.R
import org.desklink.mobile.helpers.LifecycleHelper
import org.desklink.mobile.helpers.NotificationHelper
import org.desklink.mobile.plugins.desksettings.Asks
import org.desklink.mobile.plugins.desksettings.DeskSettingsPlugin
import org.desklink.mobile.protocol.desklinkv9.DeskLinkProtocol

/**
 * Once per `(device, feature, requirement)` a problem notification is allowed, and again only after the requirement cleared
 * and came back, or after [REASK_MS] (docs/HEALTH.md section 6). Pure; [now] is injected.
 */
class ProblemGate(private val now: () -> Long = System::currentTimeMillis) {
    private val last = HashMap<String, Long>()

    @Synchronized
    fun admit(key: String): Boolean {
        val t = now()
        val before = last[key]
        if (before != null && t - before in 0 until REASK_MS) return false
        last[key] = t
        return true
    }

    /** The requirement cleared (or the device went): the next time is a new problem. */
    @Synchronized
    fun cleared(key: String) {
        last.remove(key)
    }

    @Synchronized
    fun keys(): Set<String> = last.keys.toSet()

    companion object {
        const val REASK_MS = Asks.REASK_MS
    }
}

/**
 * The notifications of docs/HEALTH.md section 6 besides the incoming ask ([FixPrompts]):
 * - a problem on this phone for a feature the person used or tried: "<Feature> can't work: <reason>" with Fix here (or Ask <computer>),
 * - "Waiting for <computer>" after an ask made from the shade, and the answer ("<computer> allowed ...", "said not now") replacing it.
 * They carry only words built locally from the closed tables, never a string a peer sent.
 */
object FixNotices {
    private const val TAG = "DeskLink/FixNotices"
    private const val NOTICE_ID = 4420
    private const val ANSWER_KEEP_MS = 300_000L

    internal val gate = ProblemGate()

    /** The tags of the "Waiting" notifications up now: an answer replaces them even with the app in front. */
    private val waiting = java.util.concurrent.ConcurrentHashMap.newKeySet<String>()

    fun tag(deskId: String, feature: String, id: String) = "health-$feature-$id-$deskId"
    private fun gateKey(deskId: String, feature: String, id: String) = "$deskId|$feature|$id"

    @StringRes
    fun featureName(key: String?): Int = when (key) {
        Neutral.SCREEN -> R.string.health_feature_screen
        Neutral.CONTROL -> R.string.health_feature_control
        Neutral.NOTIFICATIONS -> R.string.health_feature_notifications
        Neutral.CLIPBOARD -> R.string.health_feature_clipboard
        Neutral.FILES -> R.string.health_feature_files
        Neutral.TERMINALS -> R.string.health_feature_terminals
        Neutral.GLIDE -> R.string.health_feature_glide
        Neutral.UNLOCK -> R.string.health_feature_unlock
        Neutral.PHOTOS -> R.string.health_feature_photos
        Neutral.CONTACTS -> R.string.health_feature_contacts
        Neutral.CALLS -> R.string.health_feature_calls
        Neutral.MEDIA -> R.string.health_feature_media
        Neutral.DND -> R.string.health_feature_dnd
        Neutral.KEEP_AWAKE -> R.string.health_feature_keepawake
        else -> R.string.health_feature_device
    }

    /** The feature a packet type is the use of, when this phone hosts it: what a peer "tried" (null: none of the per-feature ones). */
    fun featureOf(packetType: String): String? = when (packetType) {
        DeskLinkProtocol.PACKET_TYPE_NOTIFICATION_REQUEST, DeskLinkProtocol.PACKET_TYPE_NOTIFICATION_ACTION, DeskLinkProtocol.PACKET_TYPE_NOTIFICATION_REPLY -> Neutral.NOTIFICATIONS
        DeskLinkProtocol.PACKET_TYPE_CONTACTS_REQUEST_ALL_UIDS_TIMESTAMPS, DeskLinkProtocol.PACKET_TYPE_CONTACTS_REQUEST_VCARDS_BY_UIDS -> Neutral.CONTACTS
        DeskLinkProtocol.PACKET_TYPE_TELEPHONY_REQUEST -> Neutral.CALLS
        DeskLinkProtocol.PACKET_TYPE_MPRIS_REQUEST -> Neutral.MEDIA
        DeskLinkProtocol.PACKET_TYPE_SHARE_INPUT_DEVICES, DeskLinkProtocol.PACKET_TYPE_SHARE_INPUT_DEVICES_REQUEST -> Neutral.GLIDE
        DeskLinkProtocol.PACKET_TYPE_MOUSEPAD_REQUEST -> Neutral.CONTROL
        else -> null
    }

    /**
     * A peer used [packetType] and no plugin of this phone took it. When what stops it is an OS requirement here (a permission, a
     * service), the person is told; a switch the person left off is their choice and says nothing.
     */
    fun peerTried(context: Context, device: Device, packetType: String) {
        val key = featureOf(packetType) ?: return
        // In front, the app's own rows say it; this is for the person who is somewhere else.
        if (org.desklink.mobile.ui.MainActivity.shown) return
        runCatching {
            val facts = LocalPermissions.facts(context, device)
            LocalHealth.firstFor(facts, key) ?: return
            val blocker = Health.evaluate(key, Health.Negotiated.YES, LocalHealth.here(facts, key), Health.PeerState(grant = Grant.ON)) ?: return
            problem(context, device, key, blocker)
        }.onFailure { Log.w(TAG, "Could not tell about a problem (${it.javaClass.simpleName})") }
    }

    /** "<Feature> can't work: <reason>", once per (feature, requirement) until it clears. */
    fun problem(context: Context, device: Device, feature: String, b: Health.Blocker): Boolean {
        if (!gate.admit(gateKey(device.deviceId, feature, b.id))) return false
        val name = if (b.side == Health.Side.HERE) context.getString(R.string.health_this_phone) else device.name
        val line = context.getString(R.string.health_problem, context.getString(featureName(feature)), b.reason.words(name).replaceFirstChar { it.lowercase() })
        val builder = base(context)
            .setContentTitle(line)
            .setStyle(NotificationCompat.BigTextStyle().bigText(line))
            .setContentIntent(openApp(context, device.deviceId, tag(device.deviceId, feature, b.id).hashCode()))
        val flags = PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        val tag = tag(device.deviceId, feature, b.id)
        val fix = b.fix
        when {
            fix != null && b.action != Health.Action.ASK && b.action != Health.Action.NONE ->
                builder.addAction(
                    0, context.getString(R.string.health_fix_here),
                    PendingIntent.getActivity(context, tag.hashCode() + 2, FixPrompts.fixIntent(context, device.deviceId, fix, feature, b.id, now = true, local = true), flags),
                )
            fix != null && b.action == Health.Action.ASK ->
                builder.addAction(
                    0, context.getString(R.string.health_ask_device, device.name),
                    PendingIntent.getBroadcast(
                        context, tag.hashCode() + 3,
                        Intent(context, Receiver::class.java).setAction(ACTION_ASK).putExtra(FixPrompts.EXTRA_DESK, device.deviceId).putExtra(FixPrompts.EXTRA_FEATURE, feature).putExtra(FixPrompts.EXTRA_ID, b.id),
                        flags,
                    ),
                )
        }
        post(context, tag, builder.build())
        return true
    }

    /** What the problem's own requirement cleared: its notification goes and the next time is a new problem. */
    fun reconcile(context: Context, device: Device, unmetHere: List<Health.Reported>) {
        val live = unmetHere.map { "${it.feature ?: "*"}|${it.id}" }.toSet()
        val prefix = device.deviceId + "|"
        for (key in gate.keys()) {
            if (!key.startsWith(prefix)) continue
            val (feature, id) = key.removePrefix(prefix).split("|", limit = 2).let { it[0] to it.getOrElse(1) { "" } }
            // A peer-side problem clears with the peer's report, not with this phone's.
            if (isHereSide(id) && "$feature|$id" !in live) {
                gate.cleared(key)
                cancel(context, tag(device.deviceId, feature, id))
            }
        }
    }

    private fun isHereSide(id: String) = id.startsWith("os.") || id.startsWith("service.") || id.startsWith("power.")

    /** The ask went out from the shade: the problem notification becomes "Waiting for <computer>". */
    fun asked(context: Context, device: Device, r: FixRequest, fix: Health.Fix) {
        val tag = tag(device.deviceId, r.feature, r.id)
        // From inside the app the row says "Waiting"; a notification is for the person who left it.
        if (LifecycleHelper.isInForeground && tag !in activeTags(context)) return
        waiting += tag
        post(
            context, tag,
            base(context).setSilent(true).setPriority(NotificationCompat.PRIORITY_LOW)
                .setContentTitle(context.getString(R.string.settings_waiting_for, device.name))
                .setContentText(context.getString(R.string.ask_prompt, context.getString(R.string.health_you), fix.words))
                .setContentIntent(openApp(context, device.deviceId, tag.hashCode()))
                .setTimeoutAfter(Asks.WAIT_MS)
                .build(),
        )
    }

    /** The computer's answer, in place of "Waiting": allowed (its requirement is gone), said not now, or cannot do that. */
    fun answered(context: Context, device: Device, feature: String, id: String, allowed: Boolean, answer: FixAnswer.Answer?) {
        val tag = tag(device.deviceId, feature, id)
        gate.cleared(gateKey(device.deviceId, feature, id))
        val replacing = waiting.remove(tag)
        if (org.desklink.mobile.ui.MainActivity.shown && !replacing) return
        val fix = Health.requirement(id)?.fix
        val title = when {
            allowed && fix != null -> context.getString(if (fix.words.startsWith("allow ")) R.string.health_allowed else R.string.health_did, device.name, fix.words.removePrefix("allow "))
            allowed -> context.getString(R.string.health_did_it, device.name)
            answer == FixAnswer.Answer.UNSUPPORTED -> context.getString(R.string.health_cant, device.name)
            answer == FixAnswer.Answer.LIMITED -> context.getString(R.string.health_limited, device.name)
            else -> context.getString(R.string.ask_declined, device.name)
        }
        post(context, tag, base(context).setContentTitle(title).setContentIntent(openApp(context, device.deviceId, tag.hashCode())).setTimeoutAfter(ANSWER_KEEP_MS).build())
    }

    fun forgetAll(context: Context, deskId: String) {
        gate.keys().filter { it.startsWith("$deskId|") }.forEach { key ->
            gate.cleared(key)
            val (feature, id) = key.removePrefix("$deskId|").split("|", limit = 2).let { it[0] to it.getOrElse(1) { "" } }
            cancel(context, tag(deskId, feature, id))
        }
    }

    private fun base(context: Context) = NotificationCompat.Builder(context, NotificationHelper.Channels.REQUESTS)
        .setSmallIcon(R.drawable.ic_notification)
        .setCategory(NotificationCompat.CATEGORY_STATUS)
        .setVisibility(NotificationCompat.VISIBILITY_PRIVATE)
        .setPublicVersion(
            NotificationCompat.Builder(context, NotificationHelper.Channels.REQUESTS).setSmallIcon(R.drawable.ic_notification)
                .setContentTitle(context.getString(R.string.health_public_title)).build(),
        )
        .setAutoCancel(true)

    private fun openApp(context: Context, deskId: String, code: Int): PendingIntent = PendingIntent.getActivity(
        context, code,
        Intent(context, org.desklink.mobile.ui.MainActivity::class.java).putExtra(org.desklink.mobile.ui.MainActivity.EXTRA_DEVICE_ID, deskId)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_REORDER_TO_FRONT),
        PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
    )

    private fun activeTags(context: Context): Set<String> = runCatching {
        context.getSystemService(android.app.NotificationManager::class.java)?.activeNotifications?.filter { it.id == NOTICE_ID }?.mapNotNull { it.tag }?.toSet()
    }.getOrNull().orEmpty()

    @android.annotation.SuppressLint("MissingPermission")
    private fun post(context: Context, tag: String, n: Notification) {
        // Notifications blocked is itself a blocker (os.notifications): reported, and the app's rows say it.
        runCatching { NotificationManagerCompat.from(context).notify(tag, NOTICE_ID, n) }
            .onFailure { Log.w(TAG, "A notification could not be shown (${it.javaClass.simpleName})") }
    }

    private fun cancel(context: Context, tag: String) {
        waiting -= tag
        runCatching { NotificationManagerCompat.from(context).cancel(tag, NOTICE_ID) }
    }

    const val ACTION_ASK = "org.desklink.mobile.health.ASK"

    /** Ask <computer> on a problem notification. Not exported. */
    class Receiver : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            if (intent.action != ACTION_ASK) return
            val desk = intent.getStringExtra(FixPrompts.EXTRA_DESK) ?: return
            val feature = intent.getStringExtra(FixPrompts.EXTRA_FEATURE) ?: return
            val id = intent.getStringExtra(FixPrompts.EXTRA_ID) ?: return
            val device = runCatching { DeskLinkApplication.getInstance().getDevice(desk) }.getOrNull() ?: return
            val row = Health.requirement(id) ?: return
            org.desklink.mobile.helpers.ThreadHelper.execute {
                runCatching {
                    val fix = row.fix
                    if (fix != null && fix.wire.startsWith("switch:")) {
                        // A setting at the computer is the older, settings-based ask.
                        device.getPlugin(DeskSettingsPlugin::class.java)?.askDesk(fix.wire.removePrefix("switch:"))
                    } else {
                        val blocker = Health.Blocker(id, Health.Side.PEER, row.kind, row.reason, fix, Health.Action.ASK)
                        device.getPlugin(PermissionsPlugin::class.java)?.askFix(feature.takeIf { it != "*" }, blocker)
                    }
                }
            }
        }
    }
}
