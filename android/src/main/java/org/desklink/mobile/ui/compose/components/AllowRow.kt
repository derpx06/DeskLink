/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.components

import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import org.desklink.mobile.R
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics

/**
 * A feature is on but Android has not granted what it needs: say so where the feature is, with one button. Once Android will not ask
 * for [permissions] again the button says "Open settings" (the request then opens the app's permission page).
 */
@Composable
fun AllowRow(title: String, summary: String, permissions: List<String> = emptyList(), label: String? = null, onAllow: () -> Unit) {
    val blocked = permissions.isNotEmpty() && org.desklink.mobile.helpers.PermissionRecovery.blocked(LocalContext.current, permissions).isNotEmpty()
    GroupRow(title, icon = R.drawable.sym_info, subtitle = summary) {
        AllowButton(label ?: stringResource(if (blocked) R.string.perm_open_settings else R.string.settings_allow), title, onAllow)
    }
}

/** The accent pill of an Allow row. It says which permission it is for ("Allow Notification access") to a screen reader and gives a tick of touch feedback. */
@Composable
fun AllowButton(label: String, forWhat: String, onClick: () -> Unit, modifier: Modifier = Modifier) {
    val haptics = rememberDeskHaptics()
    val named = stringResource(R.string.allow_missing_named, forWhat).takeIf { label == stringResource(R.string.settings_allow) } ?: "$label $forWhat"
    org.desklink.mobile.ui.compose.StadiumButton(
        label, { haptics.perform(Haptic.TICK); onClick() },
        modifier.padding(start = 4.dp).semantics { contentDescription = named }, height = 48.dp,
    )
}
