/*
 * SPDX-FileCopyrightText: 2026 Albert Vaca Cintora <albertvaka@gmail.com>
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */
package org.desklink.mobile.plugins.notifications

import android.app.Activity
import android.app.KeyguardManager
import android.app.Notification
import android.app.PendingIntent
import android.app.RemoteInput
import android.content.Context
import android.content.Intent
import android.content.SharedPreferences
import android.content.pm.PackageManager
import android.content.res.Resources
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.drawable.Drawable
import android.graphics.drawable.Icon
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.Message
import android.service.notification.StatusBarNotification
import android.text.SpannableString
import android.text.TextUtils
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.fragment.app.DialogFragment
import org.json.JSONArray
import org.json.JSONObject
import org.desklink.mobile.NetworkPacket
import org.desklink.mobile.helpers.AppsHelper.appNameLookup
import org.desklink.mobile.plugins.Plugin
import org.desklink.mobile.plugins.PluginFactory.LoadablePlugin
import org.desklink.mobile.ui.MainActivity
import org.desklink.mobile.ui.StartActivityAlertDialogFragment
import org.desklink.mobile.R
import java.io.ByteArrayOutputStream
import java.security.MessageDigest
import java.util.Locale
import androidx.core.graphics.createBitmap
import org.desklink.mobile.protocol.desklinkv9.DeskLinkProtocol
import org.desklink.mobile.webrtc.SyncDigest

@LoadablePlugin
class NotificationsPlugin : Plugin(), NotificationReceiver.NotificationListener {
    private lateinit var appDatabase: AppDatabase
    /** The keys the desk has (sent and acknowledged); the only ones it may dismiss. */
    @androidx.annotation.VisibleForTesting
    internal val currentNotifications = mutableSetOf<String>()
    // Here we will map every notification to it's icon(hash)
    /**
     * Delivery callbacks run on DeskLink's outbound worker, while Android
     * notification callbacks run on the main thread. Keep synchronization
     * bookkeeping coherent across those two boundaries.
     */
    private val notificationDeliveryLock = Any()
    private val postedNotifications = mutableSetOf<String>()
    private val pendingIntents = PendingReplies<RepliableNotification>(MAX_PENDING_REPLIES)
    private val pendingActions = PendingActions<Pair<String, Notification.Action>>()
    private var serviceReady = false
    private lateinit var sharedPreferences: SharedPreferences
    private val keyguardManager: KeyguardManager by lazy { context.getSystemService(Context.KEYGUARD_SERVICE) as KeyguardManager }
    private lateinit var mainHandler: Handler
    private val postedNotificationsLock = Any()
    private val dedupe = NotificationDedupe()
    /** The app icons the desk was sent (and acknowledged) on this connection, by hash: cleared on every feature-ready. */
    private val iconsSent: MutableSet<String> = java.util.concurrent.ConcurrentHashMap.newKeySet()

    /** The notifying app's icon; replaced by a test. */
    @androidx.annotation.VisibleForTesting
    internal var appIconOf: (String) -> AppIcon? = { packageName -> AppIcons.forPackage(context, packageName) }

    override val displayName: String
        get() = context.getString(R.string.pref_plugin_notifications)

    override val description: String
        get() = context.getString(R.string.pref_plugin_notifications_desc)

    /** Which apps' notifications are shared: its own screen (Settings → Notifications → Choose apps). */
    fun openAppFilter(activity: Activity) {
        val intent = Intent(activity, NotificationFilterActivity::class.java)
        intent.putExtra(PREFERENCE_KEY, this.sharedPreferencesName)
        activity.startActivity(intent)
    }

    override fun checkRequiredPermissions(): Boolean {
        return NotificationReceiver.hasReadNotificationsPermission(context)
    }

    /** Holds notifications until the per-app settings are in memory (and retries a failed load); see [NotificationGate]. */
    private val gate: NotificationGate<Pair<StatusBarNotification, Boolean>> by lazy {
        NotificationGate(
            load = { appDatabase.preload() },
            runWorker = { task -> org.desklink.mobile.helpers.ThreadHelper.execute(Runnable { task() }) },
            postLater = { delay, task -> mainHandler.postDelayed({ task() }, delay) },
            onReady = { held ->
                mainHandler.post {
                    // What was held back goes out now, by the user's settings; and the snapshot is sent again if one was asked for meanwhile.
                    held.forEach { (sbn, preexisting) -> sendNotification(sbn, preexisting) }
                    if (resyncWhenReady) {
                        resyncWhenReady = false
                        NotificationReceiver.WithService(context) { service -> if (service.isConnected) sendCurrentNotifications(service, resync = true) }
                    }
                }
            },
        )
    }
    @Volatile private var resyncWhenReady = false

    /** Off until the person says yes on the first-run question (an existing pairing keeps what it had). */
    override val isEnabledByDefault: Boolean = false

    override fun onCreate(): Boolean {
        appDatabase = AppDatabase.getInstance(context)
        // The per-app tables into memory, off the main thread: the listener asks about every notification there.
        sharedPreferences = context.getSharedPreferences(sharedPreferencesName, Context.MODE_PRIVATE)
        mainHandler = Handler(Looper.getMainLooper())
        NotificationReceiver.WithService(context) { service ->
            service.addListener(this@NotificationsPlugin)
            serviceReady = service.isConnected
        }
        gate.start() // the per-app settings into memory, off the main thread
        // Choose apps, Hide contents or "Show private content" changed while linked: the desk's copies are made right again now.
        AppDatabase.addChangeListener(settingsChanged)
        sharedPrefs().registerOnSharedPreferenceChangeListener(prefsChanged)
        return true
    }

    private fun sharedPrefs() = androidx.preference.PreferenceManager.getDefaultSharedPreferences(context)

    private val settingsChanged = Runnable {
        if (serviceReady && isDeviceInitialized && appDatabase.isReady()) {
            NotificationReceiver.WithService(context) { service -> if (service.isConnected) sendCurrentNotifications(service) }
        }
    }

    private val prefsChanged = SharedPreferences.OnSharedPreferenceChangeListener { _, key ->
        if (key == NotificationPrivacy.key(device.deviceId)) settingsChanged.run()
    }

    override fun onDestroy() {
        snapshotGeneration++
        AppDatabase.removeChangeListener(settingsChanged)
        sharedPrefs().unregisterOnSharedPreferenceChangeListener(prefsChanged)
        gate.stop()
        synchronized(notificationDeliveryLock) {
            currentNotifications.clear()
        }
        dedupe.clear()
        pendingIntents.clear()
        pendingActions.clear()

        synchronized(postedNotificationsLock) {
            mainHandler.removeCallbacksAndMessages(null)
            postedNotifications.clear()
        }

        NotificationReceiver.WithService(context) { service ->
            service.removeListener(this@NotificationsPlugin)
        }
    }

    override fun onListenerConnected(service: NotificationReceiver?) {
        serviceReady = true
        if (!appDatabase.isReady()) {
            resyncWhenReady = true
            gate.start()
            return
        }
        if (service != null && isDeviceInitialized) {
            // Listener reconnection is a synchronization boundary. Re-send
            // the active set so desktop state does not depend on missed post
            // callbacks while Android was reconnecting the listener.
            sendCurrentNotifications(service)
        }
    }

    /** Access taken away in Android's settings: the desk drops what it shows. A listener only unbound for a moment comes back. */
    override fun onListenerDisconnected() {
        if (accessGranted()) return
        serviceReady = false
        onTurnedOff()
    }

    /**
     * Feature-ready: the full snapshot (contract S1). The ids first, so the desk drops whatever was
     * dismissed while the link was down (no retried cancellations needed), then each body silent.
     */
    override fun onFeatureReady() {
        // A new connection: the desk may be a restarted one, so each app's icon goes once more.
        iconsSent.clear()
        if (!appDatabase.isReady()) {
            resyncWhenReady = true // the snapshot lists only what is mirrored: sent when the settings are known
            gate.start()
            return
        }
        if (!isDeviceInitialized || !NotificationReceiver.hasReadNotificationsPermission(context)) {
            sendSnapshot(emptyList(), resync = true)
            return
        }
        NotificationReceiver.WithService(context) { service ->
            serviceReady = service.isConnected
            if (serviceReady) sendCurrentNotifications(service, resync = true)
        }
    }

    /** Turned off: the desk drops every notification it shows from this phone. */
    override fun onTurnedOff() { snapshotGeneration++; sendSnapshot(emptyList()) }

    /** [resync]: a new link, where the desk may already hold exactly this set. */
    private fun sendSnapshot(ids: List<String>, resync: Boolean = false) {
        if (resync) {
            device.sendSnapshot(SyncDigest.NOTIFICATIONS, snapshotRev(ids.map { it to 0L }) + accessRevSuffix(), listOf(snapshotPacket(ids, accessGranted())))
        } else {
            device.sendPacket(snapshotPacket(ids, accessGranted()))
        }
    }

    override fun onNotificationRemoved(statusBarNotification: StatusBarNotification?) {
        if (statusBarNotification == null) {
            Log.w(TAG, "onNotificationRemoved: notification is null")
            return
        }

        val id = getNotificationKeyCompat(statusBarNotification)
        snapshotGeneration++

        synchronized(postedNotificationsLock) {
            postedNotifications.remove(id)
            cancelDelayedNotification(id)
        }

        pendingActions.remove(id)
        pendingIntents.removeKey(id)
        dedupe.forget(id)
        delivered[device.deviceId]?.remove(id)

        if (appDatabase.isReady() && !appDatabase.isEnabled(statusBarNotification.packageName)) {
            // An app switched off while the desk shows its card: the cancel still goes (it carries no content).
            val shown = synchronized(notificationDeliveryLock) { currentNotifications.remove(id) }
            if (shown) sendNotificationCancellation(id)
            return
        }

        // (A cancellation carries no content: sent even while the settings are still loading.)
        sendNotificationCancellation(id)
        synchronized(notificationDeliveryLock) {
            currentNotifications.remove(id)
        }
    }

    override fun onNotificationPosted(statusBarNotification: StatusBarNotification) {
        val key = getNotificationKeyCompat(statusBarNotification)
        synchronized(postedNotificationsLock) {
            postedNotifications.add(key)
        }

        // Ongoing, foreground-service, summary and DeskLink's own notifications are never mirrored: a media or download
        // notification reposted every second costs no label lookup thread and no timer (an older pending send of it goes).
        if (neverMirrored(statusBarNotification)) {
            synchronized(postedNotificationsLock) { cancelDelayedNotification(key) }
            return
        }

        // The label and the app's icon (a disk read and a PNG compress) are loaded now, off the main thread, into their caches
        // (AppIcons keeps 64); the send a moment later finds them there. If a send comes first it loads inline, as before,
        // and an icon that cannot be loaded is sent without one (mirrorNotification), never a dropped notification.
        val pkg = statusBarNotification.packageName
        org.desklink.mobile.helpers.ThreadHelper.execute {
            appNameLookup(context, pkg)
            runCatching { appIconOf(pkg) }.onFailure { Log.w(TAG, "icon of $pkg not warmed", it) }
        }

        val sendOnlyIfLocked = sharedPreferences.getBoolean(PREF_NOTIFICATION_SCREEN_OFF, false)
        val isLocked = keyguardManager.isKeyguardLocked
        if (!sendOnlyIfLocked || isLocked) {
            sendNotificationWithDelay(statusBarNotification)
        }
    }

    private fun sendNotificationWithDelay(statusBarNotification: StatusBarNotification) {
        val key = getNotificationKeyCompat(statusBarNotification)
        synchronized(postedNotificationsLock) {
            cancelDelayedNotification(key)
            if (!postedNotifications.contains(key)) {
                return
            }
            val delayedNotification = Message.obtain(mainHandler, Runnable {
                synchronized(postedNotificationsLock) {
                    if (!postedNotifications.contains(key)) {
                        return@Runnable
                    }
                }
                sendNotification(statusBarNotification, false)
            })
            delayedNotification.obj = key
            mainHandler.sendMessageDelayed(delayedNotification, NOTIFICATION_SYNC_DELAY_MS)
        }
    }

    private fun cancelDelayedNotification(key: String) {
        mainHandler.removeCallbacksAndMessages(key)
    }

    /** Never mirrored, whatever the settings say: decided from the notification alone. */
    @androidx.annotation.VisibleForTesting
    internal fun neverMirrored(statusBarNotification: StatusBarNotification): Boolean {
        val flags = statusBarNotification.notification.flags
        val packageName = statusBarNotification.packageName
        return (flags and Notification.FLAG_FOREGROUND_SERVICE) != 0
            || (flags and Notification.FLAG_ONGOING_EVENT) != 0
            || (flags and Notification.FLAG_LOCAL_ONLY) != 0
            || (flags and NotificationCompat.FLAG_GROUP_SUMMARY) != 0
            || "org.desklink.mobile" == packageName || "org.desklink.mobile.debug" == packageName
    }

    /** Whether [sendNotification] would mirror it: also what the snapshot's `ids` list. */
    private fun isMirrored(statusBarNotification: StatusBarNotification): Boolean {
        val notification = statusBarNotification.notification
        if (neverMirrored(statusBarNotification)) return false
        // The desk keeps at most 240 characters of an id, so a longer key could never be dismissed from there.
        if (getNotificationKeyCompat(statusBarNotification).length > MAX_ID_CHARS) return false
        val packageName = statusBarNotification.packageName
        if (!appDatabase.isEnabled(packageName)) return false
        // Android's own "secret" mark: never copied (one-time codes, banking).
        if (privacyOf(statusBarNotification) == NotificationPrivacy.Mirror.SKIP) return false
        if ("com.android.systemui" == packageName) {
            if ("low_battery" == statusBarNotification.tag) return false
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && "MediaOngoingActivity" == notification.channelId) return false
        }
        // T3: who is calling reaches the desk only with "Show caller on <desk>"; the dialer's
        // call and missed-call notifications would otherwise tell it anyway.
        if (isCallNotification(statusBarNotification) &&
            !org.desklink.mobile.plugins.telephony.TelephonyPlugin.showCaller(context, device.deviceId)
        ) {
            return false
        }
        return true
    }

    /** The channel's own lock-screen setting for a notification; replaced by a test. */
    @androidx.annotation.VisibleForTesting
    internal var channelVisibilityOf: (StatusBarNotification) -> Int = NotificationReceiver::channelLockscreenVisibility

    @androidx.annotation.VisibleForTesting
    internal fun privacyOf(sbn: StatusBarNotification): NotificationPrivacy.Mirror = NotificationPrivacy.decide(
        sbn.notification.visibility, keyguardManager.isKeyguardSecure, NotificationPrivacy.showPrivate(context, device.deviceId),
        NotificationPrivacy.systemAllowsPrivate(context), channelVisibilityOf(sbn),
    )

    /** Whether Android lets this phone read notifications; reported with every snapshot so the computer can say why none come. */
    private fun accessGranted() = NotificationReceiver.hasReadNotificationsPermission(context)

    /** A change of the access flips the revision, so a snapshot with the new state is never skipped as "already held". */
    private fun accessRevSuffix() = if (accessGranted()) "+a" else "-a"

    private fun isCallNotification(statusBarNotification: StatusBarNotification): Boolean {
        val category = statusBarNotification.notification.category
        if (category == Notification.CATEGORY_CALL || category == "missed_call") return true
        val dialer = runCatching {
            context.getSystemService(android.telecom.TelecomManager::class.java)?.defaultDialerPackage
        }.getOrNull()
        return dialer != null && dialer == statusBarNotification.packageName
    }

    // isPreexisting is true for notifications that we are sending in response to a request command
    // and that we want to send with the "silent" flag set
    /**
     * A single malformed third-party notification (extras that throw while read: MessagingStyle, a bad parcelable) is
     * skipped, never fatal: two of the callers run on the main looper with nothing around them.
     */
    private fun sendNotification(statusBarNotification: StatusBarNotification, isPreexisting: Boolean, refillOnly: Boolean = false) {
        try {
            mirrorNotification(statusBarNotification, isPreexisting, refillOnly)
        } catch (error: Exception) {
            Log.w(TAG, "Skipping notification (${error.javaClass.simpleName})")
        }
    }

    private fun mirrorNotification(
        statusBarNotification: StatusBarNotification,
        isPreexisting: Boolean,
        refillOnly: Boolean = false,
    ) {
        val notification = statusBarNotification.notification
        // One filter for what is mirrored and what the snapshot lists.
        // Settings not in memory yet: nothing is mirrored on a guess. It is held and sent once they are.
        if (!appDatabase.isReady()) {
            gate.hold(statusBarNotification to isPreexisting)
            return
        }
        if (!isMirrored(statusBarNotification)) return
        val packageName = statusBarNotification.packageName

        val key = getNotificationKeyCompat(statusBarNotification)
        val np = NetworkPacket(PACKET_TYPE_NOTIFICATION)
        // The app's launcher icon goes as a field (not a payload, which the transport strips): rendered once per app per
        // process ([AppIcons]), and its picture sent once per app per connection.

        val messagingStyle = NotificationCompat.MessagingStyle.extractMessagingStyleFromNotification(notification)

        val isConversation = messagingStyle != null
        val isGroupConversation = isConversation && messagingStyle.isGroupConversation() && messagingStyle.conversationTitle != null

        // Android 15+ redacts a sensitive notification (a one-time code) for a listener: its text replaced, every button blanked.
        val redacted = extractText(notification) == redactedMessage
        np["actions"] = extractActions(notification, key, redacted)

        np["id"] = key
        np["isClearable"] = statusBarNotification.isClearable
        val appName = appNameLookup(context, packageName)
        np["appName"] = appName ?: packageName
        np["time"] = statusBarNotification.postTime.toString()

        val hideContents = privacyOf(statusBarNotification) == NotificationPrivacy.Mirror.HIDDEN
        if (hideContents) {
            // PRIVATE on a secured lock screen: what the lock screen itself shows (the public version), else only the app.
            // Nothing but the app when the person blocked this app's contents; no buttons or reply either.
            val shown = notification.publicVersion.takeIf { !appDatabase.getPrivacy(packageName, AppDatabase.PrivacyOptions.BLOCK_CONTENTS) }
            np["actions"] = org.json.JSONArray()
            np["title"] = shown?.let { extractStringFromExtra(it.extras, NotificationCompat.EXTRA_TITLE) } ?: (appName ?: packageName)
            np["text"] = shown?.let { extractText(it) } ?: context.getString(R.string.notification_private_hidden)
        } else if (!appDatabase.getPrivacy(packageName, AppDatabase.PrivacyOptions.BLOCK_CONTENTS)) {
            val rn = extractRepliableNotification(statusBarNotification, key).takeUnless { redacted }
            if (rn != null) {
                np["requestReplyId"] = rn.id
                pendingIntents.put(key, rn.id, rn)
            }

            np["ticker"] = getTickerText(notification)

            // even if it's a conversation, we set `title` and `text` for compatibility.
            if (isGroupConversation) {
                val groupName = messagingStyle.conversationTitle.toString()
                // FIXME: When there're more than one message in group conversation and the user didn't reply, the number of messages appears between "()" next to the name of the group
                // We don't want to show them because Android doesn't show them.
                // HACK: To differentiate between groups messages and DMs, we set `title` to be the group name and `text` to be `<sender>: <message>`.
                np["title"] = groupName
                val (sender, content) = getMessageAt(messagingStyle, messagingStyle.messages.size - 1)
                np["text"] = "$sender: $content"
            } else {
                val title = extractStringFromExtra(notification.extras, NotificationCompat.EXTRA_TITLE)
                if (title != null) {
                    np["title"] = title
                }
                val text = extractText(notification)
                if (text != null) {
                    np["text"] = text
                }
            }
        }
        fitToWire(np)
        // The same content again (an app re-posting on a timer) or the same words under a second key is not sent twice.
        if (refillOnly) {
            // The desk already holds this set (its rev matched): only the maps its dismiss, buttons and reply need are refilled.
            synchronized(notificationDeliveryLock) { currentNotifications.add(key) }
            return
        }
        val signature = contentSignature(np)
        val words = "$packageName|${np.getStringOrNull("title")}|${np.getStringOrNull("text") ?: np.getStringOrNull("ticker")}"
        if (!dedupe.shouldSend(key, packageName, signature, isPreexisting, words)) {
            Log.d(TAG, "not sent again: $key (unchanged or a twin)")
            return
        }
        val icon = runCatching { appIconOf(packageName) }.getOrNull()
        // Counted as sent at once (so a burst from one app carries it once), and forgotten again if this send fails.
        val fresh = icon != null && iconsSent.add(icon.hash)
        val iconGoes = icon != null && AppIcons.addTo(np, icon, deskHas = !fresh)
        if (fresh && !iconGoes && icon != null) iconsSent.remove(icon.hash) // too big for this packet: the next one tries
        val deskHas = delivered.getOrPut(device.deviceId) { java.util.concurrent.ConcurrentHashMap() }
        np["silent"] = isPreexisting && resyncIsSilent(deskHas[key], signature, statusBarNotification.postTime, PROCESS_START_MS)
        // `sendPacket` only queues work. Its return cannot prove that the
        // authenticated WebRTC event channel accepted the notification. Mark
        // it synchronized only from the completion callback so a failed
        // handover/channel write remains eligible for the next resync.
        device.sendPacket(np, object : org.desklink.mobile.Device.SendPacketStatusCallback() {
            override fun onSuccess() {
                deskHas[key] = signature
                synchronized(notificationDeliveryLock) {
                    currentNotifications.add(key)
                }
            }

            override fun onFailure(e: Throwable) {
                dedupe.forget(key)
                if (iconGoes && icon != null) iconsSent.remove(icon.hash)
                synchronized(notificationDeliveryLock) {
                    currentNotifications.remove(key)
                }
                Log.w(TAG, "Unable to synchronize notification $key; it will be retried on resync", e)
            }
        })
    }

    /** Best effort: a dismissal lost while the link is down is corrected by the next snapshot. */
    private fun sendNotificationCancellation(id: String) {
        if (id.isBlank()) return
        val packet = NetworkPacket(PACKET_TYPE_NOTIFICATION)
        packet["id"] = id
        packet["isCancel"] = true
        device.sendPacket(packet)
    }

    private fun extractText(notification: Notification): String? {
        val extras = notification.extras
        // An app can choose the long form and leave it empty: its ordinary text is then what the phone shows.
        return extractStringFromExtra(extras, NotificationCompat.EXTRA_BIG_TEXT)?.takeIf { it.isNotBlank() }
            ?: extractStringFromExtra(extras, NotificationCompat.EXTRA_TEXT)
    }

    private fun getMessageAt(
        messagingStyle: NotificationCompat.MessagingStyle,
        index: Int
    ): Pair<String, String> {
        val message = messagingStyle.messages.getOrNull(index)
        val sender = message?.person?.name?.toString() ?: context.getString(R.string.unknown_sender)
        val content = message?.text?.toString() ?: ""
        return Pair(sender, content)
    }

    private fun extractActions(notification: Notification, key: String, redacted: Boolean): JSONArray? {
        val kept = PendingActions.sendable(
            notification.actions.orEmpty().filterNotNull(), redacted, { it.title },
            { it.actionIntent != null && it.remoteInputs.isNullOrEmpty() }, // a reply action goes as requestReplyId
        )
        // An update replaces the actions of the key, it does not add to them (none left keeps none of the old ones).
        pendingActions.replace(key, kept)
        return if (kept.isEmpty()) null else JSONArray(kept.map { it.first })
    }

    /** Android's own text for a redacted notification ("Sensitive notification content hidden"), in the phone's language. */
    private val redactedMessage: String by lazy {
        val res = Resources.getSystem()
        @android.annotation.SuppressLint("DiscouragedApi") // an internal resource: it has no R constant to use instead
        val id = res.getIdentifier("redacted_notification_message", "string", "android")
        if (id != 0) runCatching { res.getString(id) }.getOrNull() ?: REDACTED_MESSAGE else REDACTED_MESSAGE
    }

    /**
     * Sent as DeskLink, which is in the background when the desk asks: since Android 14 an app's activity intent sent by another
     * app starts only if the sender opts in to lending its own background-start privilege.
     */
    @Suppress("DEPRECATION") // MODE_BACKGROUND_ACTIVITY_START_ALLOWED is what Android 14 and 15 take
    private fun sendFromBackground(intent: PendingIntent, fillIn: Intent? = null) {
        val options = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            android.app.ActivityOptions.makeBasic().setPendingIntentBackgroundActivityStartMode(
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.BAKLAVA) android.app.ActivityOptions.MODE_BACKGROUND_ACTIVITY_START_ALLOW_ALWAYS
                else android.app.ActivityOptions.MODE_BACKGROUND_ACTIVITY_START_ALLOWED
            ).toBundle()
        } else null
        intent.send(context, 0, fillIn, null, null, null, options)
    }

    private fun replyToNotification(id: String, message: String) {
        val repliableNotification = pendingIntents.get(id)
        if (repliableNotification == null) {
            Log.e(TAG, "No such notification")
            // The card on the desk is for a notification that is gone: it is taken down, never left to fail silently.
            // (Its card is known by the notification's key, not by this reply id.)
            synchronized(notificationDeliveryLock) { currentNotifications.firstOrNull { RepliableNotification.idFor(it) == id } }
                ?.let(::sendNotificationCancellation)
            tellReplyNotSent(message)
            return
        }
        val remoteInputs = arrayOfNulls<RemoteInput>(repliableNotification.remoteInputs.size)

        val localIntent = Intent()
        localIntent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        val localBundle = Bundle()
        repliableNotification.remoteInputs.forEachIndexed { i, remoteInput ->
            remoteInputs[i] = remoteInput
            localBundle.putCharSequence(remoteInput.resultKey, message)
        }
        RemoteInput.addResultsToIntent(remoteInputs, localIntent, localBundle)

        try {
            sendFromBackground(repliableNotification.pendingIntent, localIntent)
        } catch (e: PendingIntent.CanceledException) {
            Log.e(TAG, "replyToNotification error (" + e.javaClass.getSimpleName() + ")")
            // The app cancelled the reply handle (the conversation was dismissed): the desk's card goes, as for any other action.
            sendNotificationCancellation(repliableNotification.key)
            tellReplyNotSent(message)
        }
        // Not taken: the card stays open and a second reply goes through the same handle (removal drops it).
    }

    /** The words typed at the computer come back to it: nothing else there says they never went. */
    private fun tellReplyNotSent(message: String) {
        device.sendPacket(NetworkPacket(PACKET_TYPE_NOTIFICATION).apply {
            this["id"] = "desklink:reply-not-sent"
            this["isClearable"] = true
            this["appName"] = context.getString(R.string.app_name)
            this["title"] = context.getString(R.string.notification_reply_not_sent)
            this["text"] = message
            this["time"] = System.currentTimeMillis().toString()
        })
    }

    private fun extractRepliableNotification(statusBarNotification: StatusBarNotification, key: String): RepliableNotification? {
        val notiActions = statusBarNotification.notification.actions
            ?: return null

        for (action in notiActions) {
            if (action != null && action.remoteInputs != null && action.actionIntent != null) {
                // Is a reply
                return RepliableNotification(
                    id = RepliableNotification.idFor(key),
                    key = key,
                    pendingIntent = action.actionIntent,
                    remoteInputs = action.remoteInputs.toList(),
                    packageName = statusBarNotification.packageName,
                )
            }
        }

        return null
    }

    /**
     * Returns the the title and text of the notification.
     */
    private fun getTickerText(notification: Notification): String {
        var ticker = ""

        try {
            val extras = notification.extras
            val extraTitle = extractStringFromExtra(extras, NotificationCompat.EXTRA_TITLE)
            val extraText = extractStringFromExtra(extras, NotificationCompat.EXTRA_TEXT)

            if (extraTitle != null && !TextUtils.isEmpty(extraText)) {
                ticker = "$extraTitle: $extraText"
            } else if (extraTitle != null) {
                ticker = extraTitle
            } else if (extraText != null) {
                ticker = extraText
            }
        } catch (e: Exception) {
            Log.e(TAG, "problem parsing notification extras", e)
        }

        if (ticker.isEmpty()) {
            ticker = if (notification.tickerText != null) notification.tickerText.toString() else ""
        }

        return ticker
    }

    /**
     * The active notifications are asked of Android (a binder call) and their app labels looked up off the main thread; the sending
     * itself comes back to it, so it stays in order with the posts and removals the listener delivers there.
     */
    /** Bumped by every removal and when the plugin ends: a set read before it is out of date. */
    @Volatile private var snapshotGeneration = 0

    private fun sendCurrentNotifications(service: NotificationReceiver, resync: Boolean = false) {
        if (!NotificationReceiver.hasReadNotificationsPermission(context)) {
            return
        }
        val generation = snapshotGeneration
        org.desklink.mobile.helpers.ThreadHelper.execute {
            val notifications = try {
                service.getActiveNotifications()
            } catch (_: SecurityException) {
                return@execute
            }
            if (notifications == null) return@execute // Can happen only on API 23 and lower
            notifications.map { it.packageName }.toSet().forEach { appNameLookup(context, it) }
            mainHandler.post {
                when {
                    // Turned off or destroyed meanwhile: nothing is sent after the empty snapshot.
                    !device.isPluginEnabled(getPluginKey(NotificationsPlugin::class.java)) -> Unit
                    // A removal came in between: the set read is stale, so it is read again (it would bring the removed one back).
                    generation != snapshotGeneration -> sendCurrentNotifications(service, resync)
                    else -> sendCurrentNotifications(notifications, resync)
                }
            }
        }
    }

    @androidx.annotation.VisibleForTesting
    internal fun sendCurrentNotifications(notifications: Array<StatusBarNotification>, resync: Boolean) {
        val mirrored = notifications.filter { runCatching { isMirrored(it) }.getOrDefault(false) }
        // The ids first: the desk drops every other notification it holds from this phone.
        val ids = mirrored.map(::getNotificationKeyCompat)
        // What the desk was sent for notifications dismissed while the link was down goes too (it held their text).
        forgetGone(device.deviceId, ids)
        if (resync) {
            // A new link where the desk already holds this exact set (same ids, same post times): nothing to send.
            // The rev as sent (with the access suffix): that is what the desk echoes in its `have`.
            val rev = snapshotRev(mirrored.map { getNotificationKeyCompat(it) to it.postTime }) + accessRevSuffix()
            if (!device.sync.shouldSend(SyncDigest.NOTIFICATIONS, rev)) {
                // Nothing goes out, but a new plugin instance's maps (what the desk may dismiss, buttons, reply handles) are empty.
                for (notification in mirrored) sendNotification(notification, true, refillOnly = true)
                return
            }
            device.sendSnapshot(SyncDigest.NOTIFICATIONS, rev, listOf(snapshotPacket(ids, accessGranted())))
        } else {
            sendSnapshot(ids)
        }
        // "Only while the screen is locked": a reconnect does not send the bodies that option withholds (the ids above still go).
        val withheld = sharedPreferences.getBoolean(PREF_NOTIFICATION_SCREEN_OFF, false) && !keyguardManager.isKeyguardLocked
        // Withheld, what the desk still shows must work: dismiss, reply and the buttons need this instance's maps.
        for (notification in mirrored) {
            sendNotification(notification, true, refillOnly = withheld)
        }
    }

    /**
     * Routes strictly on `np.type`.
     *
     * This used to be a chain of body-field tests with only the first arm
     * type-checked, so the action taken had nothing to do with the packet type
     * declared. A `desklink.notification.request` carrying `requestReplyId` and
     * `message` **sent a reply** — firing a messaging app's reply intent — and a
     * `desklink.notification.reply` carrying `cancel` dismissed a notification.
     * A peer picked which side effect to trigger purely by choosing body keys.
     */
    override fun onPacketReceived(np: NetworkPacket): Boolean {
        when (np.type) {
            PACKET_TYPE_NOTIFICATION_ACTION -> triggerNotificationAction(np)

            // A request either asks for a full resync or dismisses one
            // notification; both spellings have always arrived on this type.
            PACKET_TYPE_NOTIFICATION_REQUEST -> when {
                np.has("cancel") -> dismissNotification(np.getString("cancel"))
                np.getBoolean("request") -> if (serviceReady) {
                    NotificationReceiver.WithService(context) { service ->
                        this.sendCurrentNotifications(service)
                    }
                }
            }

            PACKET_TYPE_NOTIFICATION_REPLY -> {
                if (np.has("requestReplyId") && np.has("message")) {
                    replyToNotification(np.getString("requestReplyId"), np.getString("message"))
                }
            }
        }

        return true
    }

    private fun triggerNotificationAction(np: NetworkPacket) {
        val key = np.getString("key")
        val label = PendingActions.label(np.getStringOrNull("action"))
        // Found by the label this phone sent for this key (unique per notification; see PendingActions.sendable).
        val intent = pendingActions.find(key) { it.first == label }?.second?.actionIntent
        if (intent == null) {
            Log.w(TAG, "Notification action not found (the notification was updated or removed)")
            // The desk is told, so it drops a card that does nothing (NOTIF-4c).
            key?.let(::sendNotificationCancellation)
            return
        }
        try {
            sendFromBackground(intent)
        } catch (e: PendingIntent.CanceledException) {
            Log.w(TAG, "Notification action failed: its app cancelled it", e)
            // As for one not found: the computer drops a card whose buttons do nothing.
            key.let(::sendNotificationCancellation)
        }
    }

    private fun dismissNotification(dismissedId: String) {
        // Only a notification this phone mirrored: a desk must not clear another app's (an excluded app's code) by its key.
        val mirrored = synchronized(notificationDeliveryLock) { currentNotifications.remove(dismissedId) }
        if (!mirrored) {
            // Not (or no longer) mirrored: the desk drops its card instead of keeping a dead one (NOTIF-4c).
            sendNotificationCancellation(dismissedId)
            return
        }
        NotificationReceiver.WithService(context) { service ->
            service.cancelNotification(dismissedId)
        }
    }

    override val permissionExplanationDialog: DialogFragment
        get() = StartActivityAlertDialogFragment.Builder()
            .setTitle(R.string.pref_plugin_notifications)
            .setMessage(R.string.no_permissions)
            .setPositiveButton(R.string.open_settings)
            .setNegativeButton(R.string.cancel)
            .setIntentAction("android.settings.ACTION_NOTIFICATION_LISTENER_SETTINGS")
            .setStartForResult(true)
            .setRequestCode(MainActivity.RESULT_NEEDS_RELOAD)
            .create()

    override val supportedPacketTypes = arrayOf(
            PACKET_TYPE_NOTIFICATION_REQUEST,
            PACKET_TYPE_NOTIFICATION_REPLY,
            PACKET_TYPE_NOTIFICATION_ACTION
        )

    override val outgoingPacketTypes = arrayOf(PACKET_TYPE_NOTIFICATION)


    companion object {
        private const val MAX_ID_CHARS = 240

        /**
         * What each desk was sent and acknowledged (device id → key → [contentSignature]), for the life of the process: the plugin
         * is destroyed whenever the phone stops being reachable, and its [NotificationDedupe] with it.
         */
        private val delivered = java.util.concurrent.ConcurrentHashMap<String, java.util.concurrent.ConcurrentHashMap<String, String>>()

        /** Keeps only [active] in what [deviceId]'s desk was sent: the snapshot is the whole live set. */
        @androidx.annotation.VisibleForTesting
        internal fun forgetGone(deviceId: String, active: Collection<String>) {
            delivered[deviceId]?.keys?.retainAll(active.toSet())
        }

        @androidx.annotation.VisibleForTesting
        internal fun deliveredFor(deviceId: String): MutableMap<String, String> =
            delivered.getOrPut(deviceId) { java.util.concurrent.ConcurrentHashMap() }

        /** When this process started, on the wall clock of `postTime`. */
        private val PROCESS_START_MS by lazy {
            System.currentTimeMillis() - (android.os.SystemClock.elapsedRealtime() - android.os.Process.getStartElapsedRealtime())
        }

        /**
         * Whether a resync sends a notification `silent` (no banner on the desk). Only when the desk already has these words, or
         * the notification is older than this process (an earlier one may have delivered it). A notification posted while the
         * link was down, or whose send expired in the queue, reached the desk only now: it is news, and banners. Sending all of
         * them silent was why a phone that had dropped its link (often) never announced what arrived meanwhile.
         */
        @androidx.annotation.VisibleForTesting
        internal fun resyncIsSilent(deskHas: String?, signature: String, postTime: Long, processStart: Long): Boolean =
            deskHas == signature || postTime < processStart

        /** `desklink.notification {snapshot: true, ids}` (contract S1). */
        /** A notification's longest texts are cut so its packet crosses the data channel (wire size fix). */
        const val MAX_TEXT_CHARS = 4_000

        fun fitToWire(np: NetworkPacket) {
            fun fits() = np.serialize().toByteArray().size <= org.desklink.mobile.webrtc.WebRtcEnvelope.FEATURE_PACKET_BUDGET
            if (fits()) return
            for (key in listOf("text", "ticker", "title")) {
                np.getStringOrNull(key)?.takeIf { it.length > MAX_TEXT_CHARS }?.let { np[key] = it.take(MAX_TEXT_CHARS) + "…" }
            }
        }

        /** What the desk shows for a notification: its words, buttons and reply; never its post time or silent flag. */
        fun contentSignature(np: NetworkPacket): String = listOf(
            "title", "text", "ticker", "actions", "requestReplyId", "isClearable",
        ).joinToString("\u0000") { np.getString(it) }

        /** The snapshot's rev: the ids with their post times (an update re-posts, so it changes the rev). */
        fun snapshotRev(entries: List<Pair<String, Long>>): String =
            SyncDigest.rev(entries.sortedBy { it.first }.map { "${it.first}@${it.second}" })

        /** S1: every posted id. Ids past [SNAPSHOT_BUDGET] are left out (a packet must cross the data channel). */
        fun snapshotPacket(ids: List<String>, accessGranted: Boolean? = null) = NetworkPacket(DeskLinkProtocol.PACKET_TYPE_NOTIFICATION).apply {
            this["snapshot"] = true
            // W7 "notification access state": whether Android lets this phone read notifications at all (optional, additive).
            accessGranted?.let { this["accessGranted"] = it }
            var size = 0
            this["ids"] = org.json.JSONArray(ids.takeWhile { id -> (size + org.json.JSONObject.quote(id).length + 1).also { size = it } <= SNAPSHOT_BUDGET })
        }

        /** The snapshot's ids, serialized (about 400 notifications; Android keeps far fewer). */
        const val SNAPSHOT_BUDGET = org.desklink.mobile.webrtc.WebRtcEnvelope.FEATURE_PACKET_BUDGET - 1024

        private const val PACKET_TYPE_NOTIFICATION = DeskLinkProtocol.PACKET_TYPE_NOTIFICATION
        private const val PACKET_TYPE_NOTIFICATION_REQUEST = DeskLinkProtocol.PACKET_TYPE_NOTIFICATION_REQUEST
        private const val PACKET_TYPE_NOTIFICATION_REPLY = DeskLinkProtocol.PACKET_TYPE_NOTIFICATION_REPLY
        private const val PACKET_TYPE_NOTIFICATION_ACTION = DeskLinkProtocol.PACKET_TYPE_NOTIFICATION_ACTION
        const val PREFERENCE_KEY = "prefKey"
        const val MAX_PENDING_REPLIES = 200
        const val PREF_NOTIFICATION_SCREEN_OFF = "pref_notification_screen_off"
        private const val NOTIFICATION_SYNC_DELAY_MS = 50L
        /** `android:string/redacted_notification_message` in English, when the phone's own copy cannot be read. */
        private const val REDACTED_MESSAGE = "Sensitive notification content hidden"

        private const val TAG = "DeskLink/NotificationsPlugin"

        private fun extractStringFromExtra(extras: Bundle, key: String): String? {
            val extra = extras.get(key)
            return when (extra) {
                null -> null
                is String -> extra
                is SpannableString -> extra.toString()
                else -> {
                    Log.e(TAG, "Don't know how to extract text from extra of type: " + extra.javaClass.getCanonicalName())
                    null
                }
            }
        }

        private fun getNotificationKeyCompat(statusBarNotification: StatusBarNotification): String {
            // first check if it's one of our remoteIds
            val tag = statusBarNotification.tag
            return if (tag != null && tag.startsWith("kdeconnectId:")) {
                statusBarNotification.id.toString()
            } else {
                statusBarNotification.key
            }
        }

    }
}
