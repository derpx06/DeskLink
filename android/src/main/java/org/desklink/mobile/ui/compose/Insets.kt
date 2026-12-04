/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose

import org.desklink.mobile.ui.compose.screenTopPadding
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.union
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp

/** The least gap above a screen's content: a floating or freeform window has no status bar, and content must not touch its edge. */
val MinTopGap = 16.dp

/** The status bar, or [MinTopGap] when it is shorter (a floating window, a tablet with a hidden bar). One place, every screen. */
val ScreenTopInsets: WindowInsets
    @Composable get() = WindowInsets.statusBars.union(WindowInsets(top = MinTopGap))

/** Use this instead of `screenTopPadding()`: the same in full screen, a 16 dp gap in a floating window. */
@Composable
fun Modifier.screenTopPadding(): Modifier = windowInsetsPadding(ScreenTopInsets)
