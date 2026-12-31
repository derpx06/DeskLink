/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.helpers

import android.app.AppOpsManager
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.os.PowerManager
import android.provider.Settings
import android.service.notification.NotificationListenerService
import androidx.core.app.NotificationManagerCompat

/** Notification access: whether Allow goes to the guided steps or straight to Android's page. */
object NotificationAccessRoute {
    enum class Route { ALREADY_ON, SYSTEM_PAGE, GUIDED_STEPS }

    /**
     * [restricted] is what AppOps says (null = unreadable). Android 13+ greys the switch of a sideloaded app until
     * "Allow restricted settings", so unknown counts as restricted there; an explicit false goes straight to the page.
     */
    fun decide(enabled: Boolean, restricted: Boolean?, sdk: Int): Route = when {
        enabled -> Route.ALREADY_ON
        sdk < Build.VERSION_CODES.TIRAMISU -> Route.SYSTEM_PAGE
        restricted == false -> Route.SYSTEM_PAGE
        else -> Route.GUIDED_STEPS
    }

    /** OP_ACCESS_RESTRICTED_SETTINGS (hidden API, 33+): true = restricted, null = cannot be read. Never throws. */
    fun restricted(context: Context): Boolean? {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return false
        return runCatching {
            val ops = context.getSystemService(AppOpsManager::class.java)
            val op = AppOpsManager::class.java.getField("OPSTR_ACCESS_RESTRICTED_SETTINGS").get(null) as String
            val mode = ops.unsafeCheckOpNoThrow(op, android.os.Process.myUid(), context.packageName)
            mode != AppOpsManager.MODE_ALLOWED
        }.getOrNull()
    }

    fun enabled(context: Context) = NotificationManagerCompat.getEnabledListenerPackages(context).contains(context.packageName)

    /** What an Allow button calls: the steps when the switch will be greyed out, else Android's own page. */
    fun open(context: Context) {
        when (decide(enabled(context), restricted(context), Build.VERSION.SDK_INT)) {
            Route.ALREADY_ON -> Unit
            Route.SYSTEM_PAGE -> SystemSettingsOpener.open(context, Intent(Settings.ACTION_NOTIFICATION_LISTENER_SETTINGS))
            Route.GUIDED_STEPS -> context.startActivity(
                Intent(context, org.desklink.mobile.plugins.notifications.NotificationAccessSetupActivity::class.java)
                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
            )
        }
    }
}

/** Asks Android to bind the notification listener again (it can stay unbound after a crash or OEM kill). Rate limited. */
object ListenerRebind {
    const val MIN_INTERVAL_MS = 30_000L
    private var last = 0L

    /** At most once per [MIN_INTERVAL_MS]; only when access is on but the listener is not connected. */
    fun shouldRebind(now: Long, lastAt: Long, accessGranted: Boolean, connected: Boolean) =
        accessGranted && !connected && (lastAt == 0L || now - lastAt >= MIN_INTERVAL_MS)

    /** Still unbound this long after the first request: the component is switched off and on, the one thing some OEMs need after a force stop or an update. */
    const val HARD_AFTER_MS = 15_000L
    private const val HARD_EVERY_MS = 3_600_000L
    private var firstAt = 0L
    private var lastHard = 0L

    /** True when the listener is allowed but Android has not bound it: what Settings calls "Allowed, not running". */
    fun allowedButUnbound(context: Context) = NotificationAccessRoute.enabled(context) &&
        !org.desklink.mobile.plugins.notifications.NotificationReceiver.isListenerConnected()

    /** Android binds the listener a moment after access is given: "not running" is said only of one that stayed unbound for this long. */
    const val STUCK_AFTER_MS = 5_000L

    /** Pure: [firstAt] is when it was first found unbound (0: not yet). */
    fun stuck(unbound: Boolean, firstAt: Long, now: Long) = unbound && firstAt != 0L && now - firstAt >= STUCK_AFTER_MS

    @Synchronized
    fun stuck(context: Context) = stuck(allowedButUnbound(context), firstAt, android.os.SystemClock.elapsedRealtime())

    @Synchronized
    fun requestIfNeeded(context: Context, connected: Boolean = org.desklink.mobile.plugins.notifications.NotificationReceiver.isListenerConnected()): Boolean {
        val now = android.os.SystemClock.elapsedRealtime()
        if (connected || !NotificationAccessRoute.enabled(context)) { firstAt = 0L; return false }
        if (firstAt == 0L) firstAt = now
        val component = ComponentName(context, org.desklink.mobile.plugins.notifications.NotificationReceiver::class.java)
        if (now - firstAt >= HARD_AFTER_MS && (lastHard == 0L || now - lastHard >= HARD_EVERY_MS)) {
            lastHard = now
            runCatching {
                val pm = context.packageManager
                pm.setComponentEnabledSetting(component, PackageManager.COMPONENT_ENABLED_STATE_DISABLED, PackageManager.DONT_KILL_APP)
                pm.setComponentEnabledSetting(component, PackageManager.COMPONENT_ENABLED_STATE_ENABLED, PackageManager.DONT_KILL_APP)
            }
        }
        if (!shouldRebind(now, last, true, connected)) return false
        last = now
        return runCatching { NotificationListenerService.requestRebind(component) }.isSuccess
    }
}

/** Per-OEM places to keep the service alive, tried in order; the first an app resolves is opened. */
object OemBackground {
    /** Xiaomi, Redmi and POCO (MIUI, HyperOS): their own autostart and battery saver pages. */
    fun isXiaomi(manufacturer: String) = manufacturer.lowercase() in setOf("xiaomi", "redmi", "poco")

    fun candidates(manufacturer: String, pkg: String): List<Intent> {
        val m = manufacturer.lowercase()
        val xiaomi = m in setOf("xiaomi", "redmi", "poco")
        return buildList {
            if (xiaomi) {
                add(Intent().setClassName("com.miui.securitycenter", "com.miui.permcenter.autostart.AutoStartManagementActivity"))
                add(Intent("miui.intent.action.POWER_HIDE_MODE_APP_LIST").addCategory(Intent.CATEGORY_DEFAULT))
                add(Intent().setClassName("com.miui.powerkeeper", "com.miui.powerkeeper.ui.HiddenAppsConfigActivity").putExtra("package_name", pkg).putExtra("package_label", pkg))
            }
            if (m in setOf("oppo", "realme", "oneplus")) {
                add(Intent().setClassName("com.oplus.battery", "com.oplus.startupapp.view.StartupAppListActivity"))
            }
            if (m == "samsung") {
                // One UI's Battery page (Device care), where Background usage limits → Never sleeping apps is.
                add(Intent().setClassName("com.samsung.android.lool", "com.samsung.android.sm.battery.ui.BatteryActivity"))
            }
            add(Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS))
        }
    }

    /** Xiaomi's own app-op for "Autostart" (MIUIOP 10008). */
    private const val OP_XIAOMI_AUTOSTART = 10008

    /** Whether Autostart is on, where the system says so (Xiaomi, Redmi, POCO); null elsewhere: no signal exists. */
    fun autostartAllowed(context: Context, manufacturer: String = android.os.Build.MANUFACTURER): Boolean? {
        if (!isXiaomi(manufacturer)) return null
        return runCatching {
            val int = Int::class.javaPrimitiveType
            val check = android.app.AppOpsManager::class.java.getMethod("checkOpNoThrow", int, int, String::class.java)
            val mode = check.invoke(context.getSystemService(android.app.AppOpsManager::class.java), OP_XIAOMI_AUTOSTART, android.os.Process.myUid(), context.packageName) as Int
            mode == android.app.AppOpsManager.MODE_ALLOWED
        }.getOrNull()
    }

    /** Nothing left to do about autostart: it is on, or (no signal) the person has been to its page. */
    fun settled(context: Context, visited: Boolean): Boolean = autostartAllowed(context) ?: visited

    /** The first candidate that [resolves]; null when none do. */
    fun pick(candidates: List<Intent>, resolves: (Intent) -> Boolean): Intent? = candidates.firstOrNull(resolves)

    /** Whichever button leads here, the visit is remembered: where Android has no signal for autostart it is all there is to go by. */
    fun open(context: Context, manufacturer: String): Boolean {
        androidx.preference.PreferenceManager.getDefaultSharedPreferences(context).edit()
            .putBoolean(org.desklink.mobile.ui.compose.screen.settings.KEY_OEM_VISITED, true).apply()
        // Started in order, not pre-checked: resolveActivity is null for another app's page on API 30+ without <queries>.
        val candidates = candidates(manufacturer, context.packageName)
        if (candidates.any { SystemSettingsOpener.tryStart(context, it) }) return true
        return SystemSettingsOpener.open(context, Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, android.net.Uri.fromParts("package", context.packageName, null)))
    }
}

/** Battery optimisation exemption: the request dialog, else the list screen. */
object BatteryExemption {
    fun isExempt(context: Context) = context.getSystemService(PowerManager::class.java)?.isIgnoringBatteryOptimizations(context.packageName) == true

    /** The intent to launch: the dialog when something resolves it, else the optimisation list. */
    fun intent(requestResolves: Boolean, pkg: String): Intent =
        if (requestResolves) Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS, android.net.Uri.parse("package:$pkg"))
        else Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS)

    fun request(context: Context) {
        val dialog = intent(true, context.packageName)
        val launch = if (context is android.app.Activity) dialog else Intent(dialog).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        if (runCatching { context.startActivity(launch) }.isSuccess) return
        SystemSettingsOpener.open(context, intent(false, context.packageName))
    }
}

/** The LAN listener (ROB-1): which state the UI shows. */
object LanListener {
    /** Down only when a provider exists and could not open a port; no provider yet is not a failure. */
    fun failed(providerExists: Boolean, tcpUp: Boolean) = providerExists && !tcpUp

    fun failed(): Boolean {
        val p = org.desklink.mobile.backends.lan.LanLinkProvider.instance
        return failed(p != null, p == null || !p.isTcpListenerFailed)
    }

    /** Retries the bind (the same path a network change takes). */
    fun retry() { runCatching { org.desklink.mobile.backends.lan.LanLinkProvider.instance?.retryTcpListener() } }
}
