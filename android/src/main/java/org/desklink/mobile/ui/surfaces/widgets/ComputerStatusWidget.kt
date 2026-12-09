/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.ui.surfaces.widgets

import android.content.Context
import android.util.SizeF
import android.widget.RemoteViews
import org.desklink.mobile.R

class ComputerStatusWidget : FamilyWidget() {
    override val sizes = listOf(SizeF(110f, 40f), SizeF(180f, 40f), SizeF(250f, 40f))

    override fun render(context: Context, facts: ComputerFacts?, size: SizeF): RemoteViews {
        val v = views(context, R.layout.widget_status)
        val status = WidgetRules.status(facts)
        // Up to 3 cells: the short words ("Connected · Relay"); 4 cells: the full ones, as Home's header says them. Spoken: always the full ones.
        // 2 cells wide has no room for "Connected · Wi-Fi": it says "Connected" whole (the path is in the spoken text).
        val words = context.getString(when { size.width < 180f && status.tone == Tone.OK -> WidgetStatus.CONNECTED.label; size.width < 250f -> shortLabel(status); else -> status.label })
        val now = System.currentTimeMillis()
        // Home's line: the state, then the delay and this computer's battery, in one mono line ("Connected · 84% · 12 ms").
        val battery = facts?.takeIf { it.ready }?.let { DeskWidgets.batteryText(context, it) }
        val rtt = facts?.takeIf { it.ready }?.rttMs?.let { context.getString(R.string.home_meta_rtt, it) }
        val time = when {
            facts == null -> null
            facts.ready -> null
            else -> facts.lastSeen?.let { context.getString(R.string.widget_status_last_seen, DeskWidgets.clock(context, it)) }
        }
        val batterySpoken = facts?.takeIf { it.ready }?.batteryPercent?.let {
            context.getString(if (facts.charging) R.string.widget_pc_battery_charging_spoken else R.string.widget_pc_battery_spoken, it)
        }
        val detail = listOfNotNull(battery.takeIf { size.width >= 180f }, rtt.takeIf { size.width >= 250f }, time.takeIf { size.width >= 250f }).takeIf { it.isNotEmpty() }?.joinToString(" · ")
        DeskWidgets.header(context, v, facts?.name, status.tone, words, tap = null, detail = detail)
        // One target, read as one sentence: what a tap does, then the state in full words (never only the short ones).
        val hint = if (facts == null) context.getString(R.string.widget_not_paired_hint) else null
        val spoken = listOfNotNull(DeskWidgets.named(context, R.string.widget_cd_open, R.string.widget_cd_open_app, facts?.name), context.getString(status.label), batterySpoken, rtt, time, hint)
        v.setContentDescription(android.R.id.background, spoken.joinToString(". "))
        v.setOnClickPendingIntent(android.R.id.background, DeskWidgets.openApp(context, facts?.id))
        return v
    }

    private fun shortLabel(status: WidgetStatus): Int = when (status) {
        WidgetStatus.WIFI -> R.string.home_short_wifi
        WidgetStatus.TURN -> R.string.home_short_relay
        WidgetStatus.INTERNET -> R.string.home_short_internet
        WidgetStatus.NO_COMPUTER -> R.string.widget_not_paired_short
        else -> status.label
    }
}

