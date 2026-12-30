/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.helpers

import android.Manifest
import android.app.AlarmManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import org.desklink.mobile.BackgroundService
import org.desklink.mobile.R

/**
 * Any OEM may stop [BackgroundService]. The service marks itself wanted when it starts; a cheap inexact alarm (no permission,
 * no wake-up of its own) looks every [INTERVAL_MS] and, when the service is wanted but gone, posts one "tap to reopen"
 * notification. Tapping opens the app, which starts the service. Nothing here starts a foreground service from the background.
 */
object ServiceWatchdog {
    const val INTERVAL_MS = 15 * 60_000L
    private const val NOTIFICATION_ID = 1741
    private const val PREFS = "service_watchdog"

    /** Notify only once per stop: wanted, not alive, not already told. */
    fun shouldNotify(wanted: Boolean, alive: Boolean, told: Boolean) = wanted && !alive && !told

    /** "Keeps stopping": the system stopped the service at least [KEEPS] times in [WINDOW_MS]. Pure. */
    fun keepsStopping(stops: List<Long>, now: Long, dismissedCount: Int = 0): Boolean {
        val recent = stops.count { now - it in 0..WINDOW_MS }
        return recent >= KEEPS && stops.size > dismissedCount
    }

    const val KEEPS = 2
    const val WINDOW_MS = 7 * 24 * 3600_000L

    fun stops(c: Context): List<Long> = prefs(c).getString("stops", "").orEmpty().split(',').mapNotNull { it.toLongOrNull() }

    /** What Home's banner asks: stopped twice this week and not dismissed since. */
    fun bannerDue(c: Context, now: Long = System.currentTimeMillis()) = keepsStopping(stops(c), now, prefs(c).getInt("dismissed", 0))

    /** "Not now": the banner stays away until the next stop. */
    fun dismissBanner(c: Context) {
        prefs(c).edit().putInt("dismissed", stops(c).size).apply()
        changes.intValue++
    }

    /** Read by the screen that shows the banner: a dismissal bumps it, so the card goes at once instead of at the next refresh. */
    val changes = androidx.compose.runtime.mutableIntStateOf(0)

    private fun recordStop(c: Context, now: Long = System.currentTimeMillis()) {
        val kept = (stops(c).filter { now - it in 0..WINDOW_MS } + now).takeLast(20)
        prefs(c).edit().putString("stops", kept.joinToString(",")).putInt("dismissed", minOf(prefs(c).getInt("dismissed", 0), kept.size - 1)).apply()
    }

    private fun prefs(c: Context) = c.getSharedPreferences(PREFS, Context.MODE_PRIVATE)

    /** The service is up: wanted again, the next stop will be told, and the check is (re)armed. */
    fun onServiceStarted(c: Context) {
        // A start that finds "running" still set, in the same boot, follows a death nobody reported (the system killed the process and
        // sticky-restarted the service before the alarm looked, or the alarm was removed): recorded, so Home's "keeps stopping" can show.
        val boot = bootCount(c)
        val p = prefs(c)
        if (diedUncleanly(p.getBoolean("running", false), p.getInt("boot", -1), boot) && !stoppedOnPurpose(c)) recordStop(c)
        p.edit().putBoolean("running", true).putInt("boot", boot).putLong("since", System.currentTimeMillis()).apply()
        prefs(c).edit().putBoolean("wanted", true).putBoolean("told", false).putBoolean("untold", false).apply()
        NotificationManagerCompat.from(c).cancel(NOTIFICATION_ID)
        schedule(c)
    }

    /** The service ended in an orderly way (its onDestroy ran): the next start is not the sequel of a kill. */
    fun clearRunning(c: Context) = prefs(c).edit().putBoolean("running", false).apply()

    /** [running] was left set by the last start, in the boot that is still going: that start never ended in an onDestroy. Pure. */
    fun diedUncleanly(running: Boolean, bootThen: Int, bootNow: Int) = running && bootThen == bootNow

    private fun bootCount(c: Context) = runCatching { android.provider.Settings.Global.getInt(c.contentResolver, android.provider.Settings.Global.BOOT_COUNT, 0) }.getOrDefault(0)

    /** A process end that was asked for (force-stop from Settings, an app update), not the system killing DeskLink. Pure. */
    fun deliberate(exitReason: Int?) = exitReason == android.app.ApplicationExitInfo.REASON_USER_REQUESTED ||
        exitReason == android.app.ApplicationExitInfo.REASON_PACKAGE_UPDATED ||
        exitReason == android.app.ApplicationExitInfo.REASON_PACKAGE_STATE_CHANGE

    /** The service's end was [deliberate]; one from before it started ([since]) says nothing about this end. Pure. */
    fun onPurpose(exitReason: Int?, exitAt: Long, since: Long) = deliberate(exitReason) && exitAt >= since

    /** The process end since the service started was [deliberate] (API 30+ says why): not counted. */
    private fun stoppedOnPurpose(c: Context): Boolean = Build.VERSION.SDK_INT >= Build.VERSION_CODES.R && runCatching {
        val last = c.getSystemService(android.app.ActivityManager::class.java)
            ?.getHistoricalProcessExitReasons(c.packageName, 0, 1)?.firstOrNull()
        onPurpose(last?.reason, last?.timestamp ?: 0, prefs(c).getLong("since", 0))
    }.getOrDefault(false)

    /** The system stopped it while the process lives: say so at once. */
    fun onServiceStopped(c: Context) = check(c, alive = false)

    fun check(c: Context, alive: Boolean = BackgroundService.instance != null) {
        val p = prefs(c)
        // Stopped and recorded, but the notice could not be posted then (notifications off): said now if that was fixed since.
        if (!alive && p.getBoolean("wanted", false) && p.getBoolean("told", false) && p.getBoolean("untold", false)) {
            if (notifyStopped(c)) p.edit().putBoolean("untold", false).apply()
            schedule(c)
            return
        }
        if (!shouldNotify(p.getBoolean("wanted", false), alive, p.getBoolean("told", false))) {
            if (alive) schedule(c)
            return
        }
        // Counted here: the start that follows must not count the same stop again.
        p.edit().putBoolean("told", true).putBoolean("running", false).apply()
        // Told either way, as it is not running; but an update is not Android stopping it.
        if (!stoppedOnPurpose(c)) recordStop(c)
        if (!notifyStopped(c)) p.edit().putBoolean("untold", true).apply()
        schedule(c) // keep looking: a later start clears "told", a still-dead service stays told (no repeat)
    }

    private fun schedule(c: Context) {
        runCatching {
            val am = c.getSystemService(AlarmManager::class.java) ?: return
            am.setAndAllowWhileIdle(AlarmManager.ELAPSED_REALTIME, android.os.SystemClock.elapsedRealtime() + INTERVAL_MS, pending(c))
        }
    }

    private fun pending(c: Context) = PendingIntent.getBroadcast(
        c, 0, Intent(c, ServiceWatchdogReceiver::class.java), PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
    )

    /** True when the notice was posted. */
    private fun notifyStopped(c: Context): Boolean {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
            ContextCompat.checkSelfPermission(c, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
        ) return false
        val open = c.packageManager.getLaunchIntentForPackage(c.packageName) ?: return false
        val tap = PendingIntent.getActivity(c, NOTIFICATION_ID, open, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
        NotificationManagerCompat.from(c).notify(
            NOTIFICATION_ID,
            NotificationCompat.Builder(c, NotificationHelper.Channels.REQUESTS)
                .setSmallIcon(R.drawable.ic_notification)
                .setContentTitle(c.getString(R.string.watchdog_stopped_title))
                .setContentText(c.getString(R.string.watchdog_stopped_text))
                .setContentIntent(tap)
                .setAutoCancel(true)
                .build(),
        )
        return true
    }
}

class ServiceWatchdogReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent?) {
        ServiceWatchdog.check(context)
        // A process the system killed and brought back reads "not ready" in a fresh draw; without this the widgets kept the picture of the one before.
        runCatching { org.desklink.mobile.ui.surfaces.DeskWidgetProvider.updateAll(context) }
        runCatching { org.desklink.mobile.ui.surfaces.widgets.DeskWidgets.updateAll(context) }
    }
}
