/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.components

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.systemBars
import androidx.compose.foundation.layout.union
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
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
    /** The hairline between the panes; the redesign's glass detail pane needs none. */
    divider: Boolean = true,
    /** The list's share of the width (the design's split is .82fr : 1.18fr = 0.41); null = [listWidth], at most 42 %. */
    listFraction: Float? = null,
) {
    if (rememberWidthClass() == WidthClass.Compact) {
        Box(modifier.fillMaxSize()) { if (showDetail) detail() else list() }
    } else {
        // The list never takes more than 42 % of the window: a 600 dp window keeps a detail pane wide enough to use.
        androidx.compose.foundation.layout.BoxWithConstraints(modifier.fillMaxSize()) {
        val paneWidth = if (listFraction != null) maxWidth * listFraction else minOf(listWidth, maxWidth * 0.42f)
        Row(Modifier.fillMaxSize()) {
            Box(Modifier.width(paneWidth).fillMaxHeight()) { list() }
            if (divider) Box(Modifier.width(1.dp).fillMaxHeight().background(tokens.hairline))
            Box(Modifier.weight(1f).fillMaxHeight()) { detail() }
        }
        }
    }
}

/**
 * The sides a notch or a rounded corner covers in landscape or on a fold, plus the system bars' sides: a full-screen route keeps its
 * content out of them (the top and bottom stay with each screen's own status and navigation bar padding).
 */
@Composable
fun Modifier.safeContentHorizontal(): Modifier = windowInsetsPadding(
    WindowInsets.displayCutout.union(WindowInsets.systemBars).only(WindowInsetsSides.Horizontal),
)

/** A pushed route's width: [max] wide at most, centred, so nothing stretches across a tablet. */
fun Modifier.pageWidth(max: Dp = 720.dp): Modifier = widthIn(max = max)
