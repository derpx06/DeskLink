/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.components

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import org.desklink.mobile.ui.compose.tokens

/** Material's three width classes (compact under 600 dp, medium under 840, expanded from 840). Our own: the windowsizeclass artifact is not a dependency. */
enum class WidthClass { Compact, Medium, Expanded }

fun widthClassOf(widthDp: Float) = when {
    widthDp < 600f -> WidthClass.Compact
    widthDp < 840f -> WidthClass.Medium
    else -> WidthClass.Expanded
}

/** The class of the window, which follows a folded or split-screen window rather than the device. */
@Composable
fun rememberWidthClass(): WidthClass = widthClassOf(LocalConfiguration.current.screenWidthDp.toFloat())

/** List and detail side by side from [WidthClass.Medium] up; below that only [detail] when [showDetail], else [list]. */
@Composable
fun TwoPane(
    list: @Composable () -> Unit,
    detail: @Composable () -> Unit,
    modifier: Modifier = Modifier,
    showDetail: Boolean = false,
    listWidth: Dp = 360.dp,
) {
    if (rememberWidthClass() == WidthClass.Compact) {
        Box(modifier.fillMaxSize()) { if (showDetail) detail() else list() }
    } else {
        // The list never takes more than 42 % of the window: a 600 dp window keeps a detail pane wide enough to use.
        androidx.compose.foundation.layout.BoxWithConstraints(modifier.fillMaxSize()) {
        val paneWidth = minOf(listWidth, maxWidth * 0.42f)
        Row(Modifier.fillMaxSize()) {
            Box(Modifier.width(paneWidth).fillMaxHeight()) { list() }
            Box(Modifier.width(1.dp).fillMaxHeight().background(tokens.hairline))
            Box(Modifier.weight(1f).fillMaxHeight()) { detail() }
        }
        }
    }
}
