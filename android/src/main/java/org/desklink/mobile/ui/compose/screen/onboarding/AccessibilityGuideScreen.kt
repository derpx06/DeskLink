/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.ui.compose.screen.onboarding

import org.desklink.mobile.ui.compose.cardEdge
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.Atmosphere
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.MonoFamily
import org.desklink.mobile.ui.compose.PrimaryButton
import org.desklink.mobile.ui.compose.SecondaryButton
import org.desklink.mobile.ui.compose.components.rememberReducedMotion
import org.desklink.mobile.ui.compose.components.safeContentHorizontal
import org.desklink.mobile.ui.compose.screenTopPadding
import org.desklink.mobile.ui.compose.tokens

/**
 * "Let a computer take control": the three steps in one grouped surface, a hint for the switch Android greys out, and a primary button
 * that glows (still under "Remove animations"). [restart]: the service is on in Settings but Android has not started it, so the steps say off and on again.
 */
@Composable
fun AccessibilityGuideScreen(restart: Boolean, onOpenSettings: () -> Unit, onAppInfo: () -> Unit, onClose: () -> Unit, restrictedHint: Boolean = true) {
    val t = tokens
    val steps = if (restart) listOf(R.string.access_guide_step1, R.string.access_guide_restart2, R.string.access_guide_restart3)
    else listOf(R.string.access_guide_step1, R.string.access_guide_step2, R.string.access_guide_step3)
    Box(Modifier.fillMaxSize().background(t.bg).safeContentHorizontal(), contentAlignment = Alignment.TopCenter) {
        Atmosphere()
        Column(Modifier.widthIn(max = 640.dp).fillMaxSize().screenTopPadding().navigationBarsPadding().padding(horizontal = 24.dp)) {
            IconButton(onClick = onClose, modifier = Modifier.size(48.dp).background(t.surface, CircleShape).cardEdge(CircleShape)) {
                Icon(painterResource(R.drawable.sym_close), contentDescription = stringResource(R.string.cancel), tint = t.text)
            }
            Column(Modifier.weight(1f).verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(16.dp)) {
                Spacer(Modifier.height(4.dp))
                Eyebrow(stringResource(R.string.access_guide_eyebrow))
                SerifHeadline(stringResource(R.string.access_guide_title_a), stringResource(R.string.access_guide_title_b), size = 46.sp)
                Text(stringResource(R.string.access_guide_body), style = DeskLinkType.lede, color = t.textDim)
                val shape = RoundedCornerShape(24.dp)
                Column(Modifier.fillMaxWidth().background(t.surface, shape).cardEdge(shape)) {
                    steps.forEachIndexed { i, s ->
                        Row(Modifier.padding(16.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                            Box(Modifier.size(34.dp).background(if (i == 0) t.accent else t.accentContainer, CircleShape).clearAndSetSemantics { }, contentAlignment = Alignment.Center) {
                                Text("${i + 1}", style = TextStyle(fontFamily = MonoFamily, fontSize = 13.sp, fontWeight = FontWeight.Medium), color = if (i == 0) t.onAccent else t.onAccentContainer)
                            }
                            Text(stringResource(s), style = DeskLinkType.rowTitle, color = t.text, modifier = Modifier.weight(1f))
                        }
                        if (i < steps.lastIndex) Box(Modifier.padding(start = 64.dp).fillMaxWidth().height(1.dp).background(t.hairline))
                    }
                }
                if (restrictedHint) Row(Modifier.fillMaxWidth().background(t.accentContainer, RoundedCornerShape(20.dp)).padding(horizontal = 16.dp, vertical = 14.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    Icon(painterResource(R.drawable.sym_info), null, tint = t.onAccentContainer, modifier = Modifier.size(20.dp))
                    Text(stringResource(R.string.access_guide_hint), style = DeskLinkType.meta, color = t.onAccentContainer, modifier = Modifier.weight(1f))
                }
                Text(stringResource(R.string.accessibility_setup_payment_note), style = DeskLinkType.meta, color = t.textDim)
            }
            Column(Modifier.fillMaxWidth().padding(vertical = 16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                GlowingPrimary(stringResource(R.string.accessibility_setup_open), onOpenSettings)
                SecondaryButton(stringResource(R.string.accessibility_setup_app_info), onAppInfo, Modifier.fillMaxWidth(), tonal = true, height = 52.dp)
            }
        }
    }
}

/** The primary button with a soft halo that breathes out from it; nothing moves under "Remove animations". */
@Composable
private fun GlowingPrimary(text: String, onClick: () -> Unit) {
    val t = tokens
    val reduced = rememberReducedMotion()
    val p by rememberInfiniteTransition(label = "glow").animateFloat(0f, 1f, infiniteRepeat(), label = "p")
    Box(
        Modifier.fillMaxWidth().drawBehind {
            if (!reduced) {
                val grow = 8.dp.toPx() * p
                drawRoundRect(t.accent.copy(alpha = 0.35f * (1f - p)), Offset(-grow, -grow), Size(size.width + 2 * grow, size.height + 2 * grow), CornerRadius(size.height / 2 + grow))
            }
        },
    ) { PrimaryButton(text, onClick, Modifier.fillMaxWidth()) }
}

private fun infiniteRepeat() = infiniteRepeatable<Float>(tween(2400), RepeatMode.Restart)
