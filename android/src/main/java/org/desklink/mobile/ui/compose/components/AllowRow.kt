/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.components

import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.SecondaryButton

/**
 * A feature is on but Android has not granted what it needs: say so where the feature is, with one button. Once Android will not ask
 * for [permissions] again the button says "Open settings" (the request then opens the app's permission page).
 */
@Composable
fun AllowRow(title: String, summary: String, permissions: List<String> = emptyList(), onAllow: () -> Unit) {
    val blocked = permissions.isNotEmpty() && org.desklink.mobile.helpers.PermissionRecovery.blocked(LocalContext.current, permissions).isNotEmpty()
    GroupRow(title, icon = R.drawable.sym_info, subtitle = summary) {
        SecondaryButton(stringResource(if (blocked) R.string.perm_open_settings else R.string.settings_allow), onAllow, tonal = true, height = 48.dp, modifier = Modifier.padding(start = 4.dp))
    }
}
