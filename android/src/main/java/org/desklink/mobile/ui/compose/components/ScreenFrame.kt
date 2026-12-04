/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.components

import org.desklink.mobile.ui.compose.screenTopPadding
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.widthIn
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import org.desklink.mobile.ui.compose.tokens

/**
 * The frame of a pushed screen that has its own activity (address list, networks, notification apps, share target): the page colour,
 * the system bars' room, Back and a [title] on top, and the content kept to 720 dp (840 on an expanded window, so a tablet or an unfolded foldable is not a phone column) and centred. [overlay] sits over the content
 * (a floating button, a snackbar host).
 */
@Composable
fun DeskScreenFrame(
    title: String,
    onBack: () -> Unit,
    modifier: Modifier = Modifier,
    actions: @Composable RowScope.() -> Unit = {},
    overlay: @Composable BoxScope.() -> Unit = {},
    content: @Composable ColumnScope.() -> Unit,
) {
    Box(modifier.fillMaxSize().background(tokens.bg), contentAlignment = Alignment.TopCenter) {
        org.desklink.mobile.ui.compose.Atmosphere()
        Box(Modifier.widthIn(max = if (rememberWidthClass() == WidthClass.Expanded) 840.dp else 720.dp).fillMaxSize().screenTopPadding().navigationBarsPadding().windowInsetsPadding(androidx.compose.foundation.layout.WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal)).imePadding()) {
            Column(Modifier.fillMaxSize()) {
                ScreenHeader(onBack, title = title, actions = actions)
                content()
            }
            overlay()
        }
    }
}
