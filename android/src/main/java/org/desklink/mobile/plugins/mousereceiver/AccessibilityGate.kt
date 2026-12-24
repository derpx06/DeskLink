/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.mousereceiver

import android.content.ComponentName
import android.content.Context
import android.content.pm.PackageManager
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.provider.Settings
import android.util.Log
import androidx.core.content.ContextCompat
import androidx.preference.PreferenceManager

/**
 * Keeps DeskLink's accessibility service out of Android's enabled list while nothing needs it. Some payment and banking
 * apps refuse to run while any non-system accessibility service is on, so this is the honest footprint cut: the service
 * is listed only while a control session, Glide, typing or locking uses it, and switched off again after [IDLE_MS] idle
 * (at once when a session ends). It is visible to every app exactly like a service the person switched on by hand; nothing
 * is hidden or spoofed.
 *
 * Only what the gate switched on is switched off again ([AccessibilitySetupActivity.gateOwns]): a service the person switched on in
 * Android's Settings stays on.
 *
 * Needs `WRITE_SECURE_SETTINGS`, which a sideloaded install can be given once over adb
 * (`adb shell pm grant org.desklink.mobile android.permission.WRITE_SECURE_SETTINGS`). Without it (or without the person's
 * consent, or with the setting off) nothing here acts and everything works as it always did.
 */
object AccessibilityGate {
    const val KEY_KEEP_OFF = "accessibility_keep_off"
    const val IDLE_MS = 60_000L
    private const val SWEEP_MS = 10_000L
    private const val SESSION_END_MS = 1_000L
    private const val BIND_POLL_MS = 50L
    private const val TAG = "AccessibilityGate"

    // ---- pure logic (unit tested) ----

    /** [list] (the ':' separated setting) with [flat] added once, the others kept in order. */
    fun withService(list: String?, flat: String): String =
        (entries(list) + flat).distinct().joinToString(":")

    /** [list] without [flat] only (compared as component names, so a short form of ours goes too). */
    fun withoutService(list: String?, flat: String): String {
        val ours = ComponentName.unflattenFromString(flat)
        return entries(list).filter { it != flat && ComponentName.unflattenFromString(it) != ours }.joinToString(":")
    }

    /** `ACCESSIBILITY_ENABLED`: 1 while any service remains listed. */
    fun enabledFlag(list: String): Int = if (list.isEmpty()) 0 else 1

    fun contains(list: String?, flat: String): Boolean {
        val ours = ComponentName.unflattenFromString(flat)
        return entries(list).any { it == flat || ComponentName.unflattenFromString(it) == ours }
    }

    private fun entries(list: String?) = list.orEmpty().split(':').filter { it.isNotBlank() }

    /** The gate acts only with the permission, the person's consent and the setting on. */
    fun managed(canSelfToggle: Boolean, disclosureAccepted: Boolean, keepOff: Boolean) = canSelfToggle && disclosureAccepted && keepOff

    /** Idle clock: off only when nothing is busy and [IDLE_MS] have passed since the last use. */
    class Idle(private val clock: () -> Long, private val idleMs: Long = IDLE_MS) {
        @Volatile private var lastUse = clock()
        fun touch() { lastUse = clock() }
        fun shouldTurnOff(busy: Boolean): Boolean {
            if (busy) { touch(); return false }
            return clock() - lastUse >= idleMs
        }
    }

    /** Writes the setting. [beforeOff] runs before any removal so our own switch-off is never read as Android's. */
    class Toggler(
        private val flat: String,
        private val read: () -> String?,
        private val write: (list: String, enabled: Int) -> Unit,
        private val beforeOff: () -> Unit,
        private val afterOn: () -> Unit = {},
    ) {
        /** False when the system refused (no permission after all). [afterOn] only when this is what put it in the list. */
        fun on(): Boolean = guarded {
            val list = read()
            if (!contains(list, flat)) { write(withService(list, flat), 1); afterOn() }
        }

        /**
         * Listed but not running (an update, a force-stop or a crash leaves it so): Android binds it again only when the entry goes
         * and comes back. [pause] between the two, or the system sees one unchanged list. Whose it is stays as it was.
         */
        fun rebind(pause: () -> Unit): Boolean = guarded {
            val list = read()
            val without = withoutService(list, flat)
            write(without, enabledFlag(without))
            try { pause() } finally { write(withService(read(), flat), 1) }
        }

        fun off(): Boolean = guarded {
            val list = read()
            if (contains(list, flat)) {
                beforeOff()
                withoutService(list, flat).let { write(it, enabledFlag(it)) }
            }
        }

        private fun guarded(block: () -> Unit) = try { block(); true } catch (e: SecurityException) { Log.w(TAG, "write refused: ${e.message}"); false }
    }

    // ---- Android side ----

    private val idle = Idle(SystemClock::elapsedRealtime)
    private val main by lazy { Handler(Looper.getMainLooper()) }
    @Volatile private var sweeping = false

    /** Test hook: what counts as a session in use (control granted, Glide). */
    @Volatile internal var busyProbe: () -> Boolean = ::busyNow

    internal fun resetForTest() { sweeping = false; busyProbe = ::busyNow; bindFailed = false; writtenAt = 0L }

    /** Listed, given its full wait and still not running: no longer called available, so the screens and the desk say so. */
    @Volatile internal var bindFailed = false

    /** When the gate last listed the service: a bind may still be on its way, and is not started over. */
    @Volatile private var writtenAt = 0L
    private const val BIND_GRACE_MS = 3_000L
    private const val REBIND_PAUSE_MS = 300L
    private const val OWN_BIND_MS = 700L
    private const val FULL_WAIT_MS = 2_000L

    private fun busyNow(): Boolean {
        if (org.desklink.mobile.plugins.inputdevicesreceiver.Glide.activeDesk != null) return true
        // Glide armed for a linked desk: bound already, so the first crossing finds the service up (a cold bind missed the desk's 1 s).
        if (org.desklink.mobile.plugins.inputdevicesreceiver.Glide.anyArmed()) return true
        return runCatching {
            org.desklink.mobile.DeskLinkApplication.getInstance().devices.keys.any {
                org.desklink.mobile.DeskLinkApplication.getInstance().webRtcCoordinator(it)?.remoteSessionSnapshot()?.hasControlLease == true
            }
        }.getOrDefault(false)
    }

    /** The service just bound: every live share that was denied control only for want of it is answered ([WebRtcSessionCoordinator.onAccessibilityConnected]). */
    @JvmStatic
    fun serviceConnected() {
        bindFailed = false
        runCatching {
            val app = org.desklink.mobile.DeskLinkApplication.getInstance()
            app.devices.keys.forEach { app.webRtcCoordinator(it)?.onAccessibilityConnected() }
        }
    }

    fun canSelfToggle(context: Context) =
        ContextCompat.checkSelfPermission(context, android.Manifest.permission.WRITE_SECURE_SETTINGS) == PackageManager.PERMISSION_GRANTED

    fun keepOff(context: Context) = PreferenceManager.getDefaultSharedPreferences(context).getBoolean(KEY_KEEP_OFF, true)

    fun managed(context: Context) =
        managed(canSelfToggle(context), AccessibilitySetupActivity.disclosureAccepted(context), keepOff(context))

    /** Usable now or switched on by the gate when needed: what the screens call "accessibility is on". */
    fun available(context: Context) = MouseReceiverService.instance != null || (managed(context) && !bindFailed)

    private fun toggler(context: Context): Toggler {
        val app = context.applicationContext
        val resolver = app.contentResolver
        return Toggler(
            flat = ComponentName(app, MouseReceiverService::class.java).flattenToString(),
            read = { Settings.Secure.getString(resolver, Settings.Secure.ENABLED_ACCESSIBILITY_SERVICES) },
            write = { list, enabled ->
                Settings.Secure.putString(resolver, Settings.Secure.ENABLED_ACCESSIBILITY_SERVICES, list)
                Settings.Secure.putInt(resolver, Settings.Secure.ACCESSIBILITY_ENABLED, enabled)
            },
            beforeOff = { AccessibilitySetupActivity.markSwitchedOff(app) },
            afterOn = { writtenAt = SystemClock.elapsedRealtime(); AccessibilitySetupActivity.markGateOwns(app) },
        )
    }

    /**
     * The service, switched on first when the gate manages it and waiting up to [waitMs] for it to bind (never on the main
     * thread, which the binding itself needs). Null as before when it is not running and cannot be switched on.
     */
    @JvmOverloads
    fun acquire(context: Context, waitMs: Long = FULL_WAIT_MS): MouseReceiverService? {
        MouseReceiverService.instance?.let { idle.touch(); return it }
        if (!managed(context)) return null
        idle.touch()
        if (!toggler(context).on()) return null
        scheduleSweep(context)
        if (Looper.myLooper() == Looper.getMainLooper()) return MouseReceiverService.instance
        val start = SystemClock.elapsedRealtime()
        // Android's own bind (at app start, or of the entry just written) gets its moment first.
        awaitBound(start + minOf(waitMs, OWN_BIND_MS))
        // Only with the full wait: a pointer at the edge has under a second (its refusal starts a full one in the background).
        if (waitMs >= FULL_WAIT_MS) rebindIfStuck(context)
        awaitBound(start + waitMs)
        if (MouseReceiverService.instance == null && waitMs >= FULL_WAIT_MS) bindFailed = true
        return MouseReceiverService.instance
    }

    private fun awaitBound(until: Long) {
        while (MouseReceiverService.instance == null && SystemClock.elapsedRealtime() < until) Thread.sleep(BIND_POLL_MS)
    }

    @Synchronized
    private fun rebindIfStuck(context: Context) {
        val now = SystemClock.elapsedRealtime()
        if (MouseReceiverService.instance != null || (writtenAt != 0L && now - writtenAt < BIND_GRACE_MS)) return
        writtenAt = now
        Log.i(TAG, "listed but not running: listed again")
        toggler(context).rebind { Thread.sleep(REBIND_PAUSE_MS) }
    }

    /** A control session or Glide ended: off a moment later unless another is in use (a late packet is not cut off). */
    fun sessionEnded(context: Context) {
        if (!managed(context)) return
        val app = context.applicationContext
        main.postDelayed({ turnOffIfIdle(app, ignoreClock = true) }, SESSION_END_MS)
    }

    /** "Keep it off when not in use" was just switched on: that is said of the service listed now too, whoever switched it on. */
    fun keepOffNow(context: Context) {
        AccessibilitySetupActivity.markGateOwns(context)
        released(context)
    }

    /** The link dropped while Glide was armed: it is usually back in seconds, so the idle clock runs and nothing is cut at once. */
    fun released(context: Context) {
        if (!managed(context)) return
        idle.touch()
        scheduleSweep(context)
    }

    /** At app start: a service left on by a process that died is looked after too. */
    fun onAppStart(context: Context) {
        if (managed(context) && AccessibilitySetupActivity.enabled(context)) scheduleSweep(context)
    }

    private fun turnOffIfIdle(context: Context, ignoreClock: Boolean = false): Boolean {
        if (!managed(context) || !AccessibilitySetupActivity.gateOwns(context)) return true
        val busy = busyProbe()
        if (busy) { idle.touch(); return false }
        if (!ignoreClock && !idle.shouldTurnOff(false)) return false
        toggler(context).off()
        return true
    }

    private fun scheduleSweep(context: Context) {
        if (sweeping) return
        sweeping = true
        val app = context.applicationContext
        main.postDelayed(object : Runnable {
            override fun run() {
                val done = !AccessibilitySetupActivity.enabled(app) || turnOffIfIdle(app)
                if (done) sweeping = false else main.postDelayed(this, SWEEP_MS)
            }
        }, SWEEP_MS)
    }
}
