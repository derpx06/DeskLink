/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.ui.compose.screen.pairing

import androidx.annotation.DrawableRes
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.LinearOutSlowInEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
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
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathMeasure
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.Atmosphere
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.PrimaryButton
import org.desklink.mobile.ui.compose.SecondaryButton
import org.desklink.mobile.ui.compose.components.rememberReducedMotion
import org.desklink.mobile.ui.compose.components.safeContentHorizontal
import org.desklink.mobile.ui.compose.screen.onboarding.Eyebrow
import org.desklink.mobile.ui.compose.screen.onboarding.SerifHeadline
import org.desklink.mobile.ui.compose.screenTopPadding
import org.desklink.mobile.ui.compose.tokens

/** The page every pairing step stands on: the page ground and glow, one 640 dp column, a round back button when there is a way back. */
@Composable
internal fun PairingPage(onBack: (() -> Unit)?, content: @Composable androidx.compose.foundation.layout.ColumnScope.() -> Unit) {
    val t = tokens
    Box(Modifier.fillMaxSize().background(t.bg).safeContentHorizontal(), contentAlignment = Alignment.TopCenter) {
        Atmosphere()
        Column(Modifier.widthIn(max = 640.dp).fillMaxSize().screenTopPadding().navigationBarsPadding().padding(horizontal = 24.dp)) {
            if (onBack != null) {
                IconButton(onClick = onBack, modifier = Modifier.size(48.dp).background(t.surface, CircleShape).border(1.dp, t.hairline, CircleShape)) {
                    Icon(painterResource(R.drawable.sym_arrow_back), contentDescription = stringResource(R.string.ob_back), tint = t.text)
                }
            }
            content()
        }
    }
}

// Solid colours: through a translucent fill the card's own shadow shows as a rectangle.
@Composable
private fun accentGradient(): Brush = tokens.let { Brush.linearGradient(listOf(it.accent, it.accent.copy(alpha = 0.72f).compositeOver(it.bg))) }

// ---- 28: choose how --------------------------------------------------------------------------------------

/** "Pair your computer": one gradient card for the camera (a ring pings on it), two tonal cards for the other ways. */
@Composable
fun PairChooseScreen(
    onScan: () -> Unit,
    onType: () -> Unit,
    onShowCode: () -> Unit,
    onBack: () -> Unit,
    nearby: List<NearbyComputer> = emptyList(),
    onPairNearby: (String) -> Unit = {},
) {
    val t = tokens
    PairingPage(onBack) {
        Column(Modifier.weight(1f).verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(16.dp)) {
            Spacer(Modifier.height(8.dp))
            Eyebrow(stringResource(R.string.pair_choose_step))
            SerifHeadline(stringResource(R.string.pair_choose_title_a), stringResource(R.string.pair_choose_title_b), size = 48.sp)
            Text(stringResource(R.string.pair_choose_body), style = DeskLinkType.lede, color = t.textDim)
            Column(Modifier.padding(top = 8.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                ScanCard(onScan)
                OptionCard(R.drawable.sym_keyboard, stringResource(R.string.pair_choose_type), stringResource(R.string.pair_choose_type_sub), onType)
                OptionCard(R.drawable.sym_qr_code_scanner, stringResource(R.string.welcome_show_code), stringResource(R.string.pair_choose_show_sub), onShowCode)
                nearby.forEach { computer ->
                    OptionCard(computer.type.toDrawableId(), stringResource(R.string.scan_pair_named, computer.name), stringResource(R.string.scan_on_this_network)) { onPairNearby(computer.id) }
                }
            }
        }
        Text(stringResource(R.string.pair_choose_foot), style = DeskLinkType.meta, color = t.textDim, textAlign = TextAlign.Center, modifier = Modifier.fillMaxWidth().padding(vertical = 16.dp))
    }
}

@Composable
private fun ScanCard(onClick: () -> Unit) {
    val t = tokens
    val reduced = rememberReducedMotion()
    val shape = RoundedCornerShape(28.dp)
    val ping by rememberInfiniteTransition(label = "ping").animateFloat(0f, 1f, infiniteRepeatable(tween(2000, easing = LinearOutSlowInEasing), RepeatMode.Restart), label = "p")
    Row(
        Modifier.fillMaxWidth().heightIn(min = 88.dp).shadow(18.dp, shape, ambientColor = t.accent, spotColor = t.accent).background(accentGradient(), shape)
            .clickable(role = Role.Button, onClick = onClick).padding(18.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        Box(Modifier.size(52.dp).background(t.onAccent.copy(alpha = 0.18f), CircleShape).clearAndSetSemantics { }, contentAlignment = Alignment.Center) {
            // Still under "Remove animations": the ring is simply not drawn.
            if (!reduced) Box(Modifier.size(52.dp).graphicsLayer { val s = 0.6f + 1.6f * ping; scaleX = s; scaleY = s; alpha = (1f - ping) * 0.7f }.border(2.dp, t.onAccent.copy(alpha = 0.5f), CircleShape))
            Icon(painterResource(R.drawable.sym_qr_code_scanner), null, tint = t.onAccent, modifier = Modifier.size(26.dp))
        }
        Column(Modifier.weight(1f)) {
            Text(stringResource(R.string.pair_choose_scan), style = DeskLinkType.rowTitle.copy(fontSize = 18.sp), color = t.onAccent)
            Text(stringResource(R.string.pair_choose_scan_sub), style = DeskLinkType.meta, color = t.onAccent.copy(alpha = 0.85f))
        }
        Icon(painterResource(R.drawable.sym_arrow_forward), null, tint = t.onAccent, modifier = Modifier.size(22.dp))
    }
}

@Composable
private fun OptionCard(@DrawableRes icon: Int, title: String, sub: String, onClick: () -> Unit) {
    val t = tokens
    val shape = RoundedCornerShape(28.dp)
    Row(
        Modifier.fillMaxWidth().heightIn(min = 88.dp).background(t.surface, shape).border(1.dp, t.hairline, shape).clickable(role = Role.Button, onClick = onClick).padding(18.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        Box(Modifier.size(52.dp).background(t.surface2, CircleShape).clearAndSetSemantics { }, contentAlignment = Alignment.Center) {
            Icon(painterResource(icon), null, tint = t.text, modifier = Modifier.size(24.dp))
        }
        Column(Modifier.weight(1f)) {
            Text(title, style = DeskLinkType.rowTitle, color = t.text)
            Text(sub, style = DeskLinkType.meta, color = t.textDim)
        }
        Icon(painterResource(R.drawable.sym_chevron_right), null, tint = t.textDim, modifier = Modifier.size(22.dp))
    }
}

// ---- 29: camera primer -----------------------------------------------------------------------------------

/** Before the camera question: one line of why, "Allow camera", and the way that needs no camera. [blocked]: Android will not ask again, so the button opens settings. */
@Composable
fun CameraPrimerScreen(onAllow: () -> Unit, onType: () -> Unit, onBack: () -> Unit, blocked: Boolean = false) {
    val t = tokens
    PairingPage(onBack) {
        Column(Modifier.weight(1f).fillMaxWidth().verticalScroll(rememberScrollState()), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(16.dp, Alignment.CenterVertically)) {
            val shape = RoundedCornerShape(44.dp)
            Box(Modifier.size(132.dp).shadow(28.dp, shape, ambientColor = t.accent, spotColor = t.accent).background(accentGradient(), shape).clearAndSetSemantics { }, contentAlignment = Alignment.Center) {
                Canvas(Modifier.fillMaxSize().padding(14.dp)) {
                    drawRoundRect(t.onAccent.copy(alpha = 0.35f), cornerRadius = androidx.compose.ui.geometry.CornerRadius(32.dp.toPx()), style = Stroke(2.dp.toPx(), pathEffect = androidx.compose.ui.graphics.PathEffect.dashPathEffect(floatArrayOf(10.dp.toPx(), 8.dp.toPx()))))
                }
                Icon(painterResource(R.drawable.sym_qr_code_scanner), null, tint = t.onAccent, modifier = Modifier.size(56.dp))
            }
            Spacer(Modifier.height(8.dp))
            SerifHeadline(stringResource(R.string.camera_primer_title_a), stringResource(R.string.camera_primer_title_b), size = 44.sp, align = TextAlign.Center)
            Text(stringResource(R.string.camera_primer_body), style = DeskLinkType.lede, color = t.textDim, textAlign = TextAlign.Center, modifier = Modifier.widthIn(max = 300.dp))
        }
        Column(Modifier.fillMaxWidth().padding(bottom = 16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            PrimaryButton(stringResource(if (blocked) R.string.perm_open_settings else R.string.scan_allow_camera), onAllow, Modifier.fillMaxWidth())
            SecondaryButton(stringResource(R.string.camera_primer_type), onType, Modifier.fillMaxWidth(), tonal = true)
        }
    }
}

// ---- 31: connected ---------------------------------------------------------------------------------------

/** After a pairing: a check that draws itself in a green disc, two rings that spread from it (none under "Remove animations"), and where to go next. */
@Composable
fun PairSuccessScreen(name: String, onHome: () -> Unit, onAnother: () -> Unit) {
    val t = tokens
    val reduced = rememberReducedMotion()
    val draw = remember { Animatable(if (reduced) 1f else 0f) }
    val pop = remember { Animatable(if (reduced) 1f else 0.6f) }
    LaunchedEffect(reduced) {
        if (!reduced) {
            pop.animateTo(1f, tween(600))
            draw.animateTo(1f, tween(450))
        }
    }
    val rings = rememberInfiniteTransition(label = "rings")
    val r1 by rings.animateFloat(0f, 1f, infiniteRepeatable(tween(2400, easing = LinearOutSlowInEasing)), label = "r1")
    val r2 by rings.animateFloat(0f, 1f, infiniteRepeatable(tween(2400, delayMillis = 1200, easing = LinearOutSlowInEasing)), label = "r2")
    PairingPage(null) {
        Column(Modifier.weight(1f).fillMaxWidth().verticalScroll(rememberScrollState()), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(14.dp, Alignment.CenterVertically)) {
            Box(Modifier.size(124.dp).clearAndSetSemantics { }, contentAlignment = Alignment.Center) {
                if (!reduced) listOf(r1, r2).forEach { p ->
                    Box(Modifier.size(124.dp).graphicsLayer { val s = 0.7f + 1.7f * p; scaleX = s; scaleY = s; alpha = (1f - p) * 0.8f }.border(2.dp, t.mint, CircleShape))
                }
                Box(Modifier.size(124.dp).graphicsLayer { scaleX = pop.value; scaleY = pop.value }.shadow(24.dp, CircleShape, ambientColor = t.mint, spotColor = t.mint).background(Brush.linearGradient(listOf(t.mint, t.mint.copy(alpha = 0.8f).compositeOver(t.bg))), CircleShape), contentAlignment = Alignment.Center) {
                    Canvas(Modifier.size(56.dp)) {
                        val path = Path().apply { moveTo(size.width * 0.12f, size.height * 0.54f); lineTo(size.width * 0.40f, size.height * 0.80f); lineTo(size.width * 0.88f, size.height * 0.22f) }
                        val part = Path()
                        val m = PathMeasure().also { it.setPath(path, false) }
                        m.getSegment(0f, m.length * draw.value, part, true)
                        drawPath(part, Color.White, style = Stroke(7.dp.toPx(), cap = StrokeCap.Round, join = StrokeJoin.Round))
                    }
                }
            }
            Spacer(Modifier.height(24.dp))
            Eyebrow(stringResource(R.string.pair_success_eyebrow), color = t.mintText)
            SerifHeadline(stringResource(R.string.pair_success_title_a), stringResource(R.string.pair_success_title_b), size = 52.sp, align = TextAlign.Center)
            Text(stringResource(R.string.pair_success_body, name), style = DeskLinkType.lede, color = t.textDim, textAlign = TextAlign.Center, modifier = Modifier.widthIn(max = 300.dp))
        }
        Column(Modifier.fillMaxWidth().padding(bottom = 16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            PrimaryButton(stringResource(R.string.pair_success_home), onHome, Modifier.fillMaxWidth())
            SecondaryButton(stringResource(R.string.home_pair_another), onAnother, Modifier.fillMaxWidth(), tonal = true)
        }
    }
}
