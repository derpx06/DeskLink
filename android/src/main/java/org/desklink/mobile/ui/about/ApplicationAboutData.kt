/*
 * SPDX-FileCopyrightText: 2021 Maxim Leshchenko <cnmaks90@gmail.com>
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.ui.about

import android.content.Context
import android.os.Build
import org.desklink.mobile.BuildConfig
import org.desklink.mobile.DeskLinkApplication
import org.desklink.mobile.R

fun getApplicationAboutData(context: Context): AboutData = AboutData(
    name = context.getString(R.string.app_name),
    icon = R.drawable.app_icon_mark_color,
    versionName = BuildConfig.VERSION_NAME.removeSuffix("-debug"),
    build = "${BuildConfig.VERSION_CODE} · ${BuildConfig.BUILD_TYPE}",
    developer = context.getString(R.string.about_developer),
    developerURL = context.getString(R.string.about_developer_url),
    bugURL = context.getString(R.string.about_issues_url),
    sourceCodeURL = context.getString(R.string.source_code_url),
    contributeURL = context.getString(R.string.contribute_url),
    privacyURL = context.getString(R.string.privacy_policy_url),
)

/**
 * The lines "Copy details" puts on the clipboard for a bug report: the app's version and build, Android's version,
 * the phone model and how many computers are paired. No names, addresses, ids or keys.
 */
fun aboutReportDetails(about: AboutData, pairedComputers: Int = pairedComputerCount()): String = listOf(
    "${about.name} ${about.versionName} (build ${about.build})",
    "Android ${Build.VERSION.RELEASE} (API ${Build.VERSION.SDK_INT})",
    "Phone: ${Build.MANUFACTURER} ${Build.MODEL}",
    "Paired computers: $pairedComputers",
).joinToString("\n")

private fun pairedComputerCount(): Int = DeskLinkApplication.getInstance().devices.values.count { it.isPaired }
