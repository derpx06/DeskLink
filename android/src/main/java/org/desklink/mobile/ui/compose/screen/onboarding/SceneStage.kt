/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.ui.compose.screen.onboarding

import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.unit.Density
import org.desklink.mobile.ui.compose.DeskLinkShape
import org.desklink.mobile.ui.compose.components.glass
import org.desklink.mobile.ui.compose.components.rememberReducedMotion

/** The welcome's drawn scene on a glass card, scaled to fit whatever room the caller gives it (up to [maxScale]). Decorative; it keeps its size at any system font. */
@Composable
fun SceneStage(modifier: Modifier = Modifier, maxScale: Float = 1.4f, pairing: Boolean = false) {
    val reduced = rememberReducedMotion()
    Box(modifier.clip(DeskLinkShape.hero).glass(DeskLinkShape.hero).clearAndSetSemantics { }) {
        CompositionLocalProvider(LocalDensity provides Density(LocalDensity.current.density, 1f)) {
            BoxWithConstraints(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                val k = minOf(maxWidth.value / SceneWidth, maxHeight.value / SceneHeight).coerceIn(0.4f, maxScale)
                OnboardingScene(reduced, Modifier.graphicsLayer { scaleX = k; scaleY = k }, pairing)
            }
        }
    }
}
