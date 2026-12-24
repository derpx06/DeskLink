/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.plugins.permissions

import android.Manifest
import android.app.Activity
import android.content.Intent
import android.os.Build
import android.provider.Settings
import androidx.core.content.ContextCompat
import androidx.core.content.edit
import androidx.preference.PreferenceManager
import org.desklink.mobile.helpers.BatteryExemption
import org.desklink.mobile.helpers.NotificationAccessRoute
import org.desklink.mobile.helpers.OemBackground
import org.desklink.mobile.helpers.PermissionRecovery
import org.desklink.mobile.helpers.SystemSettingsOpener
import org.desklink.mobile.plugins.desksettings.Asks
import org.desklink.mobile.plugins.mousereceiver.AccessibilitySetupActivity

/**
 * The closed table behind `fix` names (docs/HEALTH.md section 2): each name this phone can show maps to ONE page or prompt of its
 * own. Nothing a peer sends ever picks an Intent: it picks a row. A name with no row here is [plan] null, answered `unsupported`.
 * Every row only opens something where the person changes it; none changes a setting itself.
 */
object FixTargets {
    enum class Target { ACCESSIBILITY, LISTENER, NOTIFICATIONS, BATTERY, AUTOSTART, DND, RUNTIME, SWITCH }

    /** [permissions]: what [Target.RUNTIME] asks Android for; [feature]: the per-desk switch a [Target.SWITCH] row turns on (through the consent screen). */
    data class Plan(val target: Target, val permissions: List<String> = emptyList(), val feature: Asks.Feature? = null)

    /** The row for [fix] on a phone or tablet; null when this device cannot show it (a desk-only fix, or nothing here to open). */
    fun plan(fix: Health.Fix): Plan? = when (fix) {
        Health.Fix.OPEN_ACCESSIBILITY -> Plan(Target.ACCESSIBILITY)
        Health.Fix.OPEN_LISTENER -> Plan(Target.LISTENER)
        Health.Fix.OPEN_NOTIFICATIONS -> Plan(Target.NOTIFICATIONS)
        Health.Fix.OPEN_BATTERY -> Plan(Target.BATTERY)
        Health.Fix.OPEN_AUTOSTART -> Plan(Target.AUTOSTART)
        Health.Fix.OPEN_DND -> Plan(Target.DND)
        Health.Fix.GRANT_CONTACTS -> Plan(Target.RUNTIME, Asks.Feature.CONTACTS.permissions())
        Health.Fix.GRANT_CALLS -> Plan(Target.RUNTIME, Asks.Feature.CALLS.permissions())
        Health.Fix.GRANT_CAMERA -> Plan(Target.RUNTIME, listOf(Manifest.permission.CAMERA))
        Health.Fix.GRANT_AUDIO -> Plan(Target.RUNTIME, listOf(Manifest.permission.RECORD_AUDIO))
        // A neutral switch this phone hosts is the same ask as `settings.request`: the consent screen, then Android's part.
        Health.Fix.SWITCH_GLIDE, Health.Fix.SWITCH_CONTACTS, Health.Fix.SWITCH_CALLS, Health.Fix.SWITCH_MEDIA, Health.Fix.SWITCH_NOTIFICATIONS,
        Health.Fix.SWITCH_DND, Health.Fix.SWITCH_PHOTOS, Health.Fix.SWITCH_CLIPBOARD, Health.Fix.SWITCH_CONTROL ->
            Asks.Feature.of(fix.wire.removePrefix("switch:"))?.let { Plan(Target.SWITCH, feature = it) }
        // Media and screen consent have no page of their own here (the share asks each time); the rest is the computer's.
        else -> null
    }

    /** The row for a named fix; null for a name outside the closed list or one with no row here. */
    fun plan(name: String?): Plan? = Health.Fix.of(name)?.let(::plan)

    /** Whether Allow on this fix must be confirmed in the app, never taken straight from the shade. */
    fun sensitive(fix: Health.Fix): Boolean = fix.sensitive

    /**
     * Opens the page or prompt of [plan] from [activity]. [launch] asks Android for runtime permissions (the activity's own
     * launcher). Returns whether something was opened or asked; [Target.SWITCH] is not run here (its consent screen is).
     */
    fun run(activity: Activity, plan: Plan, onDeclined: () -> Unit = {}, launch: (Array<String>) -> Unit): Boolean = runCatching {
        when (plan.target) {
            Target.ACCESSIBILITY -> { AccessibilitySetupActivity.open(activity); true }
            Target.LISTENER -> { NotificationAccessRoute.open(activity); true }
            Target.NOTIFICATIONS ->
                if (Build.VERSION.SDK_INT >= 33 && ContextCompat.checkSelfPermission(activity, Manifest.permission.POST_NOTIFICATIONS) != android.content.pm.PackageManager.PERMISSION_GRANTED) {
                    PermissionRecovery.requestOrExplain(activity, arrayOf(Manifest.permission.POST_NOTIFICATIONS), onDeclined = onDeclined, launch = launch)
                } else {
                    SystemSettingsOpener.open(activity, Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).putExtra(Settings.EXTRA_APP_PACKAGE, activity.packageName))
                }
            Target.BATTERY -> { BatteryExemption.request(activity); true }
            Target.AUTOSTART -> {
                // No signal exists for autostart: the visit is the only thing remembered (the Settings row does the same).
                PreferenceManager.getDefaultSharedPreferences(activity).edit { putBoolean(org.desklink.mobile.ui.compose.screen.settings.KEY_OEM_VISITED, true) }
                OemBackground.open(activity, Build.MANUFACTURER)
            }
            Target.DND -> SystemSettingsOpener.open(activity, Intent(Settings.ACTION_NOTIFICATION_POLICY_ACCESS_SETTINGS))
            Target.RUNTIME -> PermissionRecovery.requestOrExplain(activity, plan.permissions.toTypedArray(), onDeclined = onDeclined, launch = launch)
            Target.SWITCH -> false
        }
    }.getOrDefault(false)
}
