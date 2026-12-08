/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.plugins.permissions

import android.content.Context
import android.os.Build
import androidx.preference.PreferenceManager
import org.desklink.mobile.helpers.BatteryExemption
import org.desklink.mobile.helpers.NotificationHelper
import org.desklink.mobile.helpers.RequestReach
import org.desklink.mobile.plugins.permissions.Health.Reported

/** The device-wide facts behind the requirements of docs/HEALTH.md that [LocalFacts] does not already hold. */
data class HealthFacts(
    /** DeskLink is exempt from battery optimisation. */
    val batteryExempt: Boolean = true,
    /** This maker has an autostart page and the person has not been to it (Android has no signal for it, so unseen reads unmet). */
    val autostartUnseen: Boolean = false,
    /** Notifications can reach the person: the permission, the app switch and the requests channel. This is what an ask needs. */
    val notificationsOk: Boolean = true,
)

/** What THIS device lacks for each feature, as the closed requirement ids of [Health.REQUIREMENTS]. Pure over [LocalFacts]. */
object LocalHealth {
    /** The `req` list of the report: every unmet requirement of a feature that is on or needs only the OS, then the device-wide ones. */
    fun req(f: LocalFacts): List<Reported> = buildList {
        fun add(id: String, feature: String?) {
            Health.requirement(id)?.let { add(Reported.of(it, feature)) }
        }
        if (!f.accessibility) {
            add("service.accessibility", Neutral.CONTROL)
            if (f.glide) add("service.accessibility", Neutral.GLIDE)
        }
        if (f.notifications && !f.notificationListener) add("os.listener", Neutral.NOTIFICATIONS)
        if (f.media && !f.notificationListener) add("os.listener", Neutral.MEDIA)
        if (f.contacts && !f.contactsPermission) add("os.contacts", Neutral.CONTACTS)
        if (f.calls && !f.callsPermission) add("os.calls", Neutral.CALLS)
        if (!f.dndAccess) add("os.dnd", Neutral.DND)
        if (!f.health.notificationsOk) add("os.notifications", null)
        if (!f.health.batteryExempt) add("power.battery", null)
        if (f.health.autostartUnseen) add("power.autostart", null)
    }

    /** What is unmet here for [key] alone (the device-wide ones are not what stops a single feature). */
    fun here(f: LocalFacts, key: String): List<Health.Requirement> =
        req(f).filter { it.feature == key }.mapNotNull { Health.requirement(it.id) }

    /** [key]'s first unmet requirement here, or null: what a notification "<Feature> can't work" is made from. */
    fun firstFor(f: LocalFacts, key: String): Reported? = req(f).firstOrNull { it.feature == key }

    fun read(context: Context): HealthFacts {
        val prefs = PreferenceManager.getDefaultSharedPreferences(context)
        val verdict = runCatching { RequestReach.check(context, NotificationHelper.Channels.REQUESTS, inFront = false) }.getOrNull()
        return HealthFacts(
            batteryExempt = runCatching { BatteryExemption.isExempt(context) }.getOrDefault(true),
            autostartUnseen = org.desklink.mobile.ui.compose.screen.settings.needsOemBackgroundSetting(Build.MANUFACTURER) &&
                !prefs.getBoolean(org.desklink.mobile.ui.compose.screen.settings.KEY_OEM_VISITED, false),
            // Outside the app an ask needs a notification the person sees: off is a blocker with its own fix (docs/HEALTH.md 6).
            notificationsOk = verdict != RequestReach.Verdict.NOTIFICATIONS_OFF,
        )
    }
}
