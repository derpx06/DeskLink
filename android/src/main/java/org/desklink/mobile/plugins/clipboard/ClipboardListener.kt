/*
 * SPDX-FileCopyrightText: 2014 Albert Vaca Cintora <albertvaka@gmail.com>
 * SPDX-FileCopyrightText: 2021 Ilmaz Gumerov <ilmaz1309@gmail.com>
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
*/
package org.desklink.mobile.plugins.clipboard

import org.desklink.mobile.ui.compose.components.DeskToast
import android.Manifest
import android.app.Activity
import android.app.Application
import android.content.ClipData
import android.content.ClipDescription
import android.content.ClipboardManager
import android.content.Context
import android.content.pm.PackageManager
import android.graphics.PixelFormat
import android.hardware.display.DisplayManager
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.provider.Settings
import android.util.Log
import android.view.Display
import android.view.View
import android.view.WindowManager
import androidx.annotation.MainThread
import androidx.annotation.VisibleForTesting
import androidx.core.content.ContextCompat
import androidx.preference.PreferenceManager
import org.desklink.mobile.BuildConfig
import org.desklink.mobile.helpers.ThreadHelper.execute
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

/**
 * The phone's clipboard, as far as Android lets an app see it.
 *
 * Android 10+ hands the clipboard only to the app whose window has focus. So the phone's copies go
 * out (a) at once while DeskLink is in front, (b) whenever a DeskLink window gains focus, (c) from
 * the explicit paths (Home, the tile, the notification action, the widget), and (d) with
 * "Automatic sync (advanced)": READ_LOGS granted over adb lets us see the system refuse our
 * listener, and a 1-px focusable overlay then reads the new copy.
 */
class ClipboardListener private constructor(ctx: Context) {
    interface ClipboardObserver {
        /** [copiedAt]: when the person copied it (Unix ms, this phone's clock), not when it is sent; 0 when unknown. */
        fun clipboardChanged(content: String, copiedAt: Long = 0L)

        /** An image copy, already a PNG (contract C3). Called off the main thread. */
        fun clipboardImage(png: ByteArray, copiedAt: Long = 0L) {}
    }

    // Concurrent: registerObserver runs on the packet-dispatch thread while
    // the listener iterates on the main thread.
    private val observers: MutableSet<ClipboardObserver> =
        java.util.concurrent.ConcurrentHashMap.newKeySet()

    private val context: Context = ctx.applicationContext
    private val main = Handler(Looper.getMainLooper())
    private val cm: ClipboardManager = ContextCompat.getSystemService(context, ClipboardManager::class.java)!!

    /** The clipboard's text as DeskLink last saw it; null while the copy is an image (that goes as a file, never as text). */
    @Volatile var currentContent: String? = null
        private set

    /** The current image copy ("image:<uri>"), so the same image is not sent twice; never sent or shown as text. */
    @Volatile private var currentImage: String? = null
    @Volatile var updateTimestamp: Long = 0
        private set

    /** When something was last copied on this phone, read or not (a background copy cannot be read, but it is newer than the desk's). */
    @Volatile var copiedAt: Long = 0
        private set

    /** The last [sync] found the copy too large for one message (so the caller can say so, not "nothing to send"). */
    @Volatile var lastRefusedTooLarge: Boolean = false
        private set

    /**
     * The text DeskLink last saw on this clipboard, for a one-line preview on Home; null when the current copy is marked sensitive
     * (a password manager's). It reads only the description: no clipboard access toast.
     */
    fun preview(): String? {
        // Home asks every second: the binder call is repeated at most every 2 s, and not at all
        // after a copy changed (that resets the stamp, so a sensitive copy is never shown).
        val now = SystemClock.elapsedRealtime()
        if (now - sensitiveCheckedAt >= PREVIEW_CHECK_MS || sensitiveCheckedAt == 0L) {
            val description = try { cm.primaryClipDescription } catch (_: Exception) { null }
            previewSensitive = description != null && isSensitive(description)
            sensitiveCheckedAt = now
        }
        return if (previewSensitive) null else currentContent
    }

    @Volatile private var sensitiveCheckedAt = 0L
    @Volatile private var previewSensitive = false

    /** The newest time this phone holds a copy of its own. */
    fun newestLocalCopy(): Long = maxOf(updateTimestamp, copiedAt)

    /** The system's stamp of the last clip looked at, so a refocus reads (and toasts) only new copies. */
    private var lastClipStamp = 0L
    /** When the desk's copy last landed here: the system's denial of our own write is not a phone copy. */
    @Volatile private var remoteSetAt = 0L
    private var lastAutoRead = 0L
    private var lastSyncAt = 0L
    private var pacedSync = false
    private var logcat: Process? = null

    init {
        // A binder call: off the main thread (the change callback still arrives on it).
        execute { cm.addPrimaryClipChangedListener { onPrimaryClipChanged() } }
        // Deliberately no automatic-sync start here: running logcat is what makes Android 13+ ask "Allow
        // DeskLink to access all device logs?", and that question belongs to the person turning the
        // setting on, never to a cold start.
    }

    /**
     * When this clip was copied: the system's stamp on it (API 26+), else the time the change callback saw it, else now; never in
     * the future. The computer orders copies by this, so a copy that waited to be sent cannot replace a newer one made there.
     */
    private fun copyTime(description: ClipDescription): Long {
        val now = System.currentTimeMillis()
        val stamp = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) description.timestamp else 0L
        return CopyTime.of(stamp, copiedAt, now, lastCopiedAtSent).also { lastCopiedAtSent = it }
    }

    /** The copy time of text that was not on the clipboard (a selection sent from the text menu): now, never behind one already sent. */
    @Synchronized
    fun nextCopyTime(): Long = CopyTime.of(0L, 0L, System.currentTimeMillis(), lastCopiedAtSent).also { lastCopiedAtSent = it }

    /** The newest copiedAt this process has sent: copy times never go backwards, even if the system clock is set back. */
    @Volatile
    var lastCopiedAtSent: Long = 0L
        private set

    /** Something was copied (the system says THAT, not what). In front: read and sync now. Behind: only an offer, never a read. */
    @MainThread
    private fun onPrimaryClipChanged() {
        sensitiveCheckedAt = 0L
        // Something was copied here (we may not be allowed to read it): the computer's older copy must not overwrite it on reconnect.
        if (remoteSetAt == 0L || SystemClock.elapsedRealtime() - remoteSetAt >= 2_000) copiedAt = System.currentTimeMillis()
        val inFront = runCatching {
            androidx.lifecycle.ProcessLifecycleOwner.get().lifecycle.currentState.isAtLeast(androidx.lifecycle.Lifecycle.State.STARTED)
        }.getOrDefault(false)
        val own = remoteSetAt != 0L && SystemClock.elapsedRealtime() - remoteSetAt < 2_000
        // Before Android 10 a copy may be read from behind too.
        if (inFront || Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) {
            execute { org.desklink.mobile.helpers.AppLog.event("clipboard", if (inFront) "copy seen, app in front" else "copy seen, app behind") }
            ClipboardOffer.cancel(context)
            sync(force = false)
            return
        }
        // Behind: the clip's description (a binder call), the preferences and the log are the disk's and Android's business, not the main thread's.
        execute {
            org.desklink.mobile.helpers.AppLog.event("clipboard", "copy seen, app behind")
            val description = try { cm.primaryClipDescription } catch (_: Exception) { null }
            val names = offerTargets()
            val reason = ClipboardOffer.skipReason(false, own, description != null && isSensitive(description), names.size, watching)
            if (reason == null) {
                ClipboardOffer.show(context, ClipboardOffer.target(names, context.getString(org.desklink.mobile.R.string.clipboard_many_computers)))
            } else {
                org.desklink.mobile.helpers.AppLog.event("clipboard", "no offer: $reason")
            }
        }
    }

    /** Names of the computers that have clipboard sharing on and want the offer. */
    private fun offerTargets(): List<String> = runCatching {
        val key = org.desklink.mobile.plugins.Plugin.getPluginKey(ClipboardPlugin::class.java)
        org.desklink.mobile.DeskLinkApplication.getInstance().devices.values
            .filter { ClipboardOffer.eligible(it.isPaired, it.isPluginEnabled(key), it.hasActiveWebRtcFeatureTransport, ClipboardOffer.enabled(context, it.deviceId)) }
            // A computer that has clipboard sharing off would ignore the copy: it is not offered.
            .filter { it.getPlugin(ClipboardPlugin::class.java)?.deskIgnoresClipboard() != true }
            .map { it.name }
    }.getOrDefault(emptyList())

    fun registerObserver(observer: ClipboardObserver) {
        observers.add(observer)
    }

    fun removeObserver(observer: ClipboardObserver) {
        observers.remove(observer)
    }

    /** Kept for callers of the old name: a changed clip goes out, an unchanged one does not. */
    fun onClipboardChanged() {
        sync(force = false)
    }

    /**
     * Reads the clipboard (a DeskLink window must have focus on Android 10+) and returns its text,
     * or null when it holds none or Android refused. Remembers it as the phone's current copy.
     */
    @MainThread
    fun readNow(): String? {
        val content = try {
            cm.primaryClip?.takeIf { it.itemCount > 0 }?.let { clip ->
                val item = clip.getItemAt(0)
                // A picture or file copied by URI is no text: coerceToText would hand over the content:// string (CLIPBOARD-6).
                if (item.text == null && item.uri != null && !clip.description.hasMimeType("text/*")) null
                else item.coerceToText(context)?.toString()
            }
        } catch (e: Exception) {
            Log.w(TAG, "clipboard: unreadable (${e.javaClass.simpleName})")
            null
        }
        if (content.isNullOrEmpty()) return null
        fromPeer = runCatching { cm.primaryClipDescription?.label?.toString() == PEER_LABEL }.getOrDefault(false)
        currentContent = content
        currentSensitive = runCatching { cm.primaryClipDescription?.let(::isSensitive) }.getOrNull() == true
        currentImage = null
        // When the copy was made, not when it was read: every app start reads the clipboard, and a connect packet
        // stamped "now" made the phone's old copy look newer than the laptop's, which it then replaced.
        updateTimestamp = readStamp(
            stamp = try { if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) cm.primaryClipDescription?.timestamp ?: 0L else 0L } catch (_: Exception) { 0L },
            seenAt = copiedAt,
            now = System.currentTimeMillis(),
        )
        return content
    }

    /**
     * Hands the clipboard to every desk with clipboard sync: only a new copy, or any text when
     * [force]d (an explicit "Send clipboard"). Returns whether text went to at least one desk.
     */
    @MainThread
    @JvmOverloads
    fun sync(force: Boolean, only: ClipboardObserver? = null): Boolean {
        lastRefusedTooLarge = false // set only by this call, for the caller that reads it next
        if (observers.isEmpty() || (only != null && only !in observers)) {
            if (force) Log.i(TAG, "clipboard: no desk has clipboard sync on")
            return false
        }
        // At most one send in 500 ms: a burst of copies (a selection being adjusted) goes out once, the last, a moment later.
        if (!force) {
            val wait = SendPacing.waitMs(lastSyncAt, SystemClock.elapsedRealtime())
            if (wait > 0) {
                if (!pacedSync) { pacedSync = true; main.postDelayed({ pacedSync = false; sync(force = false) }, wait) }
                return false
            }
        }
        lastSyncAt = SystemClock.elapsedRealtime()
        val description = try { cm.primaryClipDescription } catch (_: Exception) { null } ?: return false
        val stamp = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) description.timestamp else 0L
        if (!force && stamp != 0L && stamp == lastClipStamp) return false
        lastClipStamp = stamp
        // Password managers mark their copies sensitive: never sent unless asked for.
        if (!force && isSensitive(description)) return false
        if (description.hasMimeType("image/*")) return syncImage(force, only)
        val previous = currentContent
        // Unreadable now (no focus on Android 10+): forget the stamp so the same copy is tried again when focus comes.
        val content = readNow() ?: run { lastClipStamp = 0L; return false }
        if (!force && content == previous) return false
        // One computer's copy is never handed to another by itself (nor, after a restart, read back and re-sent).
        if (!force && fromPeer) return false
        // A fresh process on Android 7 knows no copy time: this is what was there before the app started, not a new copy.
        // Sent as one "made now", it replaced a newer copy made on the computer.
        if (!force && !autoSendable(previous, stamp, copiedAt)) return false
        // One message carries the whole copy: a larger one is said to be too large, never "sent".
        if (!ClipboardPlugin.fitsWire(content)) {
            lastRefusedTooLarge = true
            Log.w(TAG, "clipboard: ${content.length} chars is too large for one message, not sent")
            if (!force) main.post { DeskToast.show(context, org.desklink.mobile.R.string.clipboard_too_large) }
            return false
        }
        lastRefusedTooLarge = false
        Log.i(TAG, "clipboard: ${content.length} chars to ${observers.size} desk(s) (${if (force) "asked" else "new copy"})")
        ClipboardOffer.cancel(context)
        val targets = observers.filter { only == null || it === only }
        // Off the main thread: sizing and queueing a megabyte of text is not the UI's work.
        val at = copyTime(description)
        execute { targets.forEach { it.clipboardChanged(content, at) } }
        return true
    }

    /** An image copy goes as a PNG file transfer; decoding happens off the main thread. */
    @MainThread
    private fun syncImage(force: Boolean, only: ClipboardObserver? = null): Boolean {
        val uri = try { cm.primaryClip?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.uri } catch (_: Exception) { null } ?: run { lastClipStamp = 0L; return false }
        val at = cm.primaryClipDescription?.let { copyTime(it) } ?: System.currentTimeMillis()
        val key = "image:$uri"
        if (!force && key == currentImage) return false
        // As for text: a computer's picture, read back after a restart, goes to no other computer by itself.
        fromPeer = runCatching { cm.primaryClipDescription?.label?.toString() == PEER_LABEL }.getOrDefault(false)
        currentImage = key
        if (!force && fromPeer) return false
        currentContent = null
        updateTimestamp = at
        val targets = observers.filter { only == null || it === only }
        ClipboardOffer.cancel(context)
        Log.i(TAG, "clipboard: image to ${targets.size} desk(s) (${if (force) "asked" else "new copy"})")
        execute {
            val png = ClipboardImages.encodePng(context, uri)
            if (png == null) {
                main.post { DeskToast.show(context, org.desklink.mobile.R.string.clipboard_picture_failed) }
                return@execute
            }
            targets.forEach { it.clipboardImage(png, at) }
        }
        return true
    }

    /** The desk's image copy (a content URI of ours): on this phone's clipboard, never sent back. */
    fun setImage(uri: android.net.Uri) {
        remoteSetAt = SystemClock.elapsedRealtime()
        updateTimestamp = System.currentTimeMillis()
        fromPeer = true
        currentImage = "image:$uri"
        currentContent = null
        cm.setPrimaryClip(ClipData.newUri(context.contentResolver, PEER_LABEL, uri))
    }

    /** The clipboard holds what a computer sent: it goes to another only when the person asks ("Send clipboard"). */
    @Volatile var fromPeer = false
        private set

    /** [currentContent] is a password (its manager marked it): it is never passed on by itself, to any computer. */
    @Volatile var currentSensitive = false
        private set

    /** The text the desk last put on this clipboard: the same text arriving again is not put again. */
    private var lastRemoteText: String? = null

    /**
     * The desk's copy: put on this phone's clipboard, and never sent back. The same text again (a resend after a reconnect, a
     * repeated copy) is left alone: setting the clip again made the keyboard's clipboard strip and Android's paste notice show
     * it again and again.
     */
    fun setText(text: String?) {
        if (text == null) return
        if (text == lastRemoteText && text == currentContent) return
        // Soak probe (featsoak.py): length and String.hashCode only, never the text.
        if (BuildConfig.DEBUG) Log.i("DeskLink/Clipboard", "[DL-CLIP] from desk len=${text.length} h=${text.hashCode()}")
        lastRemoteText = text
        remoteSetAt = SystemClock.elapsedRealtime()
        updateTimestamp = System.currentTimeMillis()
        currentContent = text
        currentImage = null
        fromPeer = true
        cm.setPrimaryClip(ClipData.newPlainText(PEER_LABEL, text))
    }

    /** Whether the logcat watch is running now (and so whether the person's phone copies sync by themselves). */
    val watching: Boolean get() = logcat != null

    /**
     * "Automatic sync (advanced)", the one place that may start the logcat watch: the person turned it on
     * (or off) in Settings. Needs the READ_LOGS grant; without it nothing runs and nothing is asked.
     */
    @Synchronized
    fun setAutoSync(on: Boolean) {
        val want = shouldWatch(Build.VERSION.SDK_INT, readLogsGranted(context), requestedByPerson = on)
        if (want == (logcat != null)) return
        if (!want) {
            logcat?.destroy()
            logcat = null
            Log.i(TAG, "clipboard: automatic sync off")
            return
        }
        val since = SimpleDateFormat("yyyy-MM-dd HH:mm:ss.SSS", Locale.US).format(Date())
        val filter = if (Build.VERSION.SDK_INT > Build.VERSION_CODES.VANILLA_ICE_CREAM) "E ClipboardService" else "ClipboardService:E"
        val process = try {
            Runtime.getRuntime().exec(arrayOf("logcat", "-T", since, filter, "*:S"))
        } catch (e: Exception) {
            Log.w(TAG, "clipboard: logcat unavailable", e)
            return
        }
        logcat = process
        Log.i(TAG, "clipboard: automatic sync on")
        execute {
            try {
                process.inputStream.bufferedReader().forEachLine { line ->
                    if (deniesPackage(line, context.packageName)) main.post(::readInBackground)
                }
            } catch (_: Exception) {
            }
            synchronized(this) { if (logcat === process) logcat = null }
        }
    }

    /** Someone copied while DeskLink was behind: take focus for a moment and read it. */
    @MainThread
    private fun readInBackground() {
        val now = SystemClock.elapsedRealtime()
        // The desk's own copy is refused to our listener too, and one copy logs several lines.
        if (now - remoteSetAt < 2_000 || now - lastAutoRead < 1_000 || observers.isEmpty()) return
        lastAutoRead = now
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) return
        if (!Settings.canDrawOverlays(context)) {
            // Without "Display over other apps" only the activity can try (Android may block it).
            runCatching { context.startActivity(ClipboardFloatingActivity.getIntent(context, false)) }
            return
        }
        // A window context: WindowManager from the application context is the wrong visual context.
        val window = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            val display = ContextCompat.getSystemService(context, DisplayManager::class.java)?.getDisplay(Display.DEFAULT_DISPLAY) ?: return
            context.createDisplayContext(display).createWindowContext(WindowManager.LayoutParams.TYPE_APPLICATION_OVERLAY, null)
        } else {
            context
        }
        val wm = ContextCompat.getSystemService(window, WindowManager::class.java) ?: return
        val view = object : View(window) {
            var done = false
            override fun onWindowFocusChanged(hasWindowFocus: Boolean) {
                super.onWindowFocusChanged(hasWindowFocus)
                if (hasWindowFocus && !done) {
                    done = true
                    sync(force = false)
                    runCatching { wm.removeView(this) }
                }
            }
        }
        val params = WindowManager.LayoutParams(
            1, 1,
            WindowManager.LayoutParams.TYPE_APPLICATION_OVERLAY,
            WindowManager.LayoutParams.FLAG_NOT_TOUCH_MODAL or WindowManager.LayoutParams.FLAG_NOT_TOUCHABLE,
            PixelFormat.TRANSPARENT,
        )
        runCatching { wm.addView(view, params) }.onFailure { return }
        // Focus never came: do not leave a window behind.
        main.postDelayed({ if (!view.done) { view.done = true; runCatching { wm.removeView(view) } } }, 1_500)
    }

    @VisibleForTesting
    fun clipChangedForTest() = onPrimaryClipChanged()

    @VisibleForTesting
    fun resetPacing() { lastSyncAt = 0L; pacedSync = false }

    object CopyTime {
        /** The best known copy time: the clip's own stamp, else when the change was seen; clamped to [now]; [now] when neither is known. */
        fun of(clipStamp: Long, seenAt: Long, now: Long, lastSent: Long = 0L): Long =
            (clipStamp.takeIf { it > 0 } ?: seenAt.takeIf { it > 0 } ?: now).coerceAtMost(now).coerceAtLeast(lastSent)
    }

    /**
     * The stamp a read copy carries in the connect packet: the clip's own stamp, else when the change was seen, else
     * 0 (unknown), which the desk never takes as newer than its own clipboard. Never the read time.
     */
    @VisibleForTesting
    internal fun readStamp(stamp: Long, seenAt: Long, now: Long): Long =
        if (stamp > 0 || seenAt > 0) CopyTime.of(stamp, seenAt, now) else 0L

    /** Whether a read that was not asked for may go out: not the first one of a process that knows no copy time. */
    @VisibleForTesting
    internal fun autoSendable(previous: String?, stamp: Long, seenAt: Long): Boolean = previous != null || stamp > 0 || seenAt > 0

    /** The 500 ms pacing, pure for the test. */
    object SendPacing {
        const val MIN_GAP_MS = 500L
        fun waitMs(lastAt: Long, now: Long): Long = if (lastAt == 0L) 0L else (MIN_GAP_MS - (now - lastAt)).coerceIn(0L, MIN_GAP_MS)
    }

    companion object {
        /** The clip label of a copy that came from a computer: it survives a restart of this app. */
        const val PEER_LABEL = "DeskLink peer"

        private const val PREVIEW_CHECK_MS = 2_000L
        private const val TAG = "DeskLink/Clipboard"
        /** The old stored switch: it made a grant alone start the watch at launch. Removed quietly (see RemovedFeatures). */
        const val KEY_AUTO_SYNC = "clipboard_auto_sync"

        private var _instance: ClipboardListener? = null

        @JvmStatic
        @Synchronized
        fun instance(context: Context): ClipboardListener =
            // Synchronized: two listeners meant two logcat readers and every copy sent twice.
            _instance ?: ClipboardListener(context).also { _instance = it }

        /** Whether this build declares the permission the workaround needs (only hand-installed debug builds do). */
        fun workaroundDeclared(context: Context): Boolean = runCatching {
            context.packageManager.getPackageInfo(context.packageName, PackageManager.GET_PERMISSIONS).requestedPermissions
                .orEmpty().contains(Manifest.permission.READ_LOGS)
        }.getOrDefault(false)

        fun readLogsGranted(context: Context): Boolean =
            ContextCompat.checkSelfPermission(context, Manifest.permission.READ_LOGS) == PackageManager.PERMISSION_GRANTED

        /** "Automatic sync (advanced)" is on when the watch is actually running: asked for by the person, this run. */
        fun autoSyncActive(context: Context): Boolean = _instance?.watching == true

        /**
         * The logcat watch runs only for Android 10+, with the READ_LOGS grant, when the person asked for it.
         * Never because the grant exists (a cold start must not trigger the system's log-access question).
         */
        @VisibleForTesting
        fun shouldWatch(sdk: Int, readLogsGranted: Boolean, requestedByPerson: Boolean): Boolean =
            sdk >= Build.VERSION_CODES.Q && readLogsGranted && requestedByPerson

        /** The one-line grant, for the package actually installed (debug builds end in .debug). */
        fun grantCommand(context: Context) = "adb shell pm grant ${context.packageName} android.permission.READ_LOGS"

        /** ClipboardService refusing [pkg] itself, not a package whose name merely starts the same. */
        @VisibleForTesting
        fun deniesPackage(line: String, pkg: String): Boolean =
            Regex("(^|[^\\w.])" + Regex.escape(pkg) + "($|[^\\w.])").containsMatchIn(line)

        private fun isSensitive(description: ClipDescription): Boolean =
            Build.VERSION.SDK_INT >= Build.VERSION_CODES.N &&
                description.extras?.getBoolean("android.content.extra.IS_SENSITIVE") == true

        /** Every DeskLink window gaining focus reads the clipboard: the phone's copies go out on open. */
        fun followForeground(app: Application) {
            app.registerActivityLifecycleCallbacks(object : Application.ActivityLifecycleCallbacks {
                override fun onActivityCreated(activity: Activity, savedInstanceState: Bundle?) {
                    if (activity is ClipboardFloatingActivity) return
                    activity.window.decorView.viewTreeObserver.addOnWindowFocusChangeListener { focused ->
                        if (focused) instance(activity).sync(force = false)
                    }
                }
                override fun onActivityStarted(activity: Activity) {}
                override fun onActivityResumed(activity: Activity) {}
                override fun onActivityPaused(activity: Activity) {}
                override fun onActivityStopped(activity: Activity) {}
                override fun onActivitySaveInstanceState(activity: Activity, outState: Bundle) {}
                override fun onActivityDestroyed(activity: Activity) {}
            })
        }
    }
}
