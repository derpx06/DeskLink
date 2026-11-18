/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.screen.home

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.components.ScreenHeader
import org.desklink.mobile.ui.compose.tokens

/** "All actions" as its own full-screen route. The list comes with the Home slice; for now it is the header alone. */
@Composable
fun AllActionsScreen(onBack: () -> Unit) {
    Column(Modifier.fillMaxSize().background(tokens.bg).statusBarsPadding()) {
        ScreenHeader(onBack = onBack, title = stringResource(R.string.home_all_actions))
    }
}
