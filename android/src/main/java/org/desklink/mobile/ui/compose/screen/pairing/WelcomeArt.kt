/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.ui.compose.screen.pairing

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.desklink.mobile.ui.compose.tokens

private const val ArtW = 290
private const val ArtH = 250

/** The first-screen picture: a laptop card and a phone, tilted a few degrees against each other over a soft accent glow. Decorative; drawn from tokens, so it follows the theme. */
@Composable
internal fun WelcomeArt(modifier: Modifier = Modifier) {
    val t = tokens
    BoxWithConstraints(modifier.clearAndSetSemantics { }, contentAlignment = Alignment.Center) {
        // A large font or a short screen can leave this slot almost no height: the picture shrinks to fit, or is left out.
        if (maxHeight < (ArtH * 0.3f).dp) return@BoxWithConstraints
        val k = minOf(maxWidth.value / ArtW, maxHeight.value / ArtH).coerceIn(0.3f, 1.2f)
        // An illustration, not text: it keeps its size at any system font.
        CompositionLocalProvider(LocalDensity provides Density(LocalDensity.current.density, 1f)) {
            Box(Modifier.requiredSize(ArtW.dp, ArtH.dp).graphicsLayer { scaleX = k; scaleY = k }) {
                Box(
                    Modifier.fillMaxSize().drawBehind {
                        drawCircle(Brush.radialGradient(listOf(t.accent.copy(alpha = 0.28f), Color.Transparent), center = center, radius = size.width * 0.75f), radius = size.width * 0.75f)
                    },
                )
                val gradient = Brush.linearGradient(listOf(t.accent, t.accent.copy(alpha = 0.72f)))
                Column(
                    Modifier.offset(0.dp, 30.dp).rotate(-5f).size(200.dp, 130.dp)
                        .shadow(24.dp, RoundedCornerShape(22.dp), ambientColor = t.accent, spotColor = t.accent)
                        .background(t.surface, RoundedCornerShape(22.dp)).border(1.dp, t.hairline, RoundedCornerShape(22.dp)).padding(14.dp),
                ) {
                    Box(Modifier.size(70.dp, 10.dp).background(t.accentContainer, RoundedCornerShape(5.dp)))
                    Box(Modifier.padding(top = 12.dp).fillMaxWidth().height(56.dp).background(gradient, RoundedCornerShape(14.dp)))
                }
                Column(
                    Modifier.align(Alignment.TopEnd).rotate(4f).size(112.dp, 220.dp)
                        .shadow(28.dp, RoundedCornerShape(30.dp))
                        .background(org.desklink.mobile.ui.compose.DeskLinkFixed.scanBg, RoundedCornerShape(30.dp)).padding(8.dp),
                ) {
                    Column(Modifier.fillMaxSize().background(t.bg, RoundedCornerShape(23.dp)).padding(horizontal = 10.dp, vertical = 14.dp)) {
                        Text("desk", fontSize = 15.sp, fontWeight = FontWeight.Medium, color = t.text)
                        Box(Modifier.padding(top = 10.dp).fillMaxWidth().height(46.dp).background(gradient, RoundedCornerShape(14.dp)))
                        Row(Modifier.padding(top = 8.dp)) {
                            Box(Modifier.weight(1f).height(30.dp).background(t.surface2, RoundedCornerShape(10.dp)))
                            Box(Modifier.width(6.dp))
                            Box(Modifier.weight(1f).height(30.dp).background(t.surface2, RoundedCornerShape(10.dp)))
                        }
                    }
                }
            }
        }
    }
}
