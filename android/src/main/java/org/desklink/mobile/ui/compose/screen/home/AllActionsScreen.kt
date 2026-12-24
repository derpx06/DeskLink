/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.screen.home

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalResources

/**
 * "All actions" as its own full-screen route (the tab bar is hidden, Back returns to Home): every feature and action the app has,
 * once each, in six groups, with a search over the same things Home's "Find anything" always searched. A row does what its row
 * on Home did: opens, runs its one step, looks again, or says why not. [searchFirst]: opened from Home's search button, so
 * the keyboard is already up.
 */
@Composable
fun AllActionsScreen(state: HomeState, actions: HomeActions, onBack: () -> Unit, searchFirst: Boolean = false) {
    var linkDialog by rememberSaveable { mutableStateOf(false) }
    var soundSheet by rememberSaveable { mutableStateOf(false) }
    var playerOpen by rememberSaveable { mutableStateOf(false) }
    val cardArt = remember { mutableStateOf<androidx.compose.ui.geometry.Rect?>(null) }
    val resources = LocalResources.current
    val host = FeatureHost(openPlayer = { playerOpen = true }, openSound = { soundSheet = true }, openLink = { linkDialog = true }, leave = onBack)
    Box(Modifier.fillMaxSize()) {
        PaletteScreen(
            state, actions, onClose = onBack, onSendLink = { linkDialog = true },
            onFeature = { f -> runFeature(f, Everything.status(f, state), state, actions, resources, host) },
            all = true, focusSearch = searchFirst,
        )
        NowPlayingOverlay(state.media, actions, cardArt, playerOpen && state.media != null) { playerOpen = false }
    }
    if (soundSheet) SoundSheet(state) { soundSheet = false }
    if (linkDialog) SendLinkDialog(onDismiss = { linkDialog = false }) { url -> linkDialog = false; actions.onSendLink(url); onBack() }
}
