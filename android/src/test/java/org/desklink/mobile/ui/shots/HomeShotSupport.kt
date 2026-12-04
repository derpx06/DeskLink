/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.shots

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import org.desklink.mobile.ui.compose.screen.home.HomeActions
import org.desklink.mobile.ui.compose.screen.home.HomeScreen
import org.desklink.mobile.ui.compose.screen.home.HomeState
import org.desklink.mobile.ui.compose.shell.AppTab
import org.desklink.mobile.ui.compose.shell.TabBadges
import org.desklink.mobile.ui.compose.shell.TabNav
import org.desklink.mobile.ui.compose.shell.TabsShell

/**
 * Home as the app shows it: inside the shell (page, glow, floating bar or rail), with the page running under the bar as MainActivity
 * sets it up. A bare [HomeScreen] has no background or glow of its own.
 */
@Composable
fun HomePage(state: HomeState, actions: HomeActions, finishSetup: (@Composable () -> Unit)? = null) {
    TabsShell(
        TabNav(AppTab.HOME), TabBadges(state.connection, settingsAttention = true), onQuickAction = {},
        contentBehindBar = setOf(AppTab.HOME),
    ) { tab -> if (tab == AppTab.HOME) HomeScreen(state, actions, finishSetup) else Box(Modifier.fillMaxSize()) }
}
