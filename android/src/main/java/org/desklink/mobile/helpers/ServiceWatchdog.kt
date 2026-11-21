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

    private fun prefs(c: Context) = c.getSharedPreferences(PREFS, Context.MODE_PRIVATE)

    /** The service is up: wanted again, the next stop will be told, and the check is (re)armed. */
    fun onServiceStarted(c: Context) {
        prefs(c).edit().putBoolean("wanted", true).putBoolean("told", false).apply()
        NotificationManagerCompat.from(c).cancel(NOTIFICATION_ID)
        schedule(c)
    }

    /** The system stopped it while the process lives: say so at once. */
    fun onServiceStopped(c: Context) = check(c, alive = false)

    fun check(c: Context, alive: Boolean = BackgroundService.instance != null) {
        val p = prefs(c)
        if (!shouldNotify(p.getBoolean("wanted", false), alive, p.getBoolean("told", false))) {
            if (alive) schedule(c)
            return
        }
        p.edit().putBoolean("told", true).apply()
        notifyStopped(c)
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

    private fun notifyStopped(c: Context) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
            ContextCompat.checkSelfPermission(c, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
        ) return
        val open = c.packageManager.getLaunchIntentForPackage(c.packageName) ?: return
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
    }
}

class ServiceWatchdogReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent?) = ServiceWatchdog.check(context)
}
