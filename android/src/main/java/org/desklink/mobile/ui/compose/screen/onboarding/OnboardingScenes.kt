/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.ui.compose.screen.onboarding

import androidx.annotation.DrawableRes
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FastOutSlowInEasing
import org.desklink.mobile.ui.compose.components.rememberReducedMotion
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.tween
import androidx.compose.animation.core.animateFloat
import androidx.compose.runtime.getValue
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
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
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlin.math.PI
import kotlin.math.max
import kotlin.math.min
import kotlin.math.sin
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.MonoFamily
import org.desklink.mobile.ui.compose.DarkTokens
import org.desklink.mobile.ui.compose.LightTokens
import org.desklink.mobile.ui.compose.tokens

// The welcome's picture: a calm stage drawn on a fixed 328 x 350 dp canvas (the design's) that the screen scales to fit its card.
// It plays ONCE when it appears (about 1.2 s: parts settle into place, then the link carries three packets) and then holds; nothing
// loops. "Remove animations" shows the settled picture at once. No words are drawn into the art except the chips' own strings.

const val SceneWidth = 328
const val SceneHeight = 350
private const val SettleMs = 1200

/** How far the scene has settled, 0..1: one eased run, then it stays. A settled one at once when the person asked for less motion. */
@Composable
fun rememberScenePhase(still: Boolean): () -> Float {
    val settle = remember { Animatable(if (still) 1f else 0f) }
    LaunchedEffect(still) { if (still) settle.snapTo(1f) else settle.animateTo(1f, tween(SettleMs, easing = FastOutSlowInEasing)) }
    return { settle.value }
}

private fun frac(x: Float) = x - kotlin.math.floor(x)
/** A part's own progress: it starts [at] into the settle and takes [span] of it. */
private fun part(phase: Float, at: Float, span: Float = 0.4f) = ((phase - at) / span).coerceIn(0f, 1f)

@Composable
private fun Chip(@DrawableRes icon: Int, label: String, phase: () -> Float, offset: Float, modifier: Modifier) {
    val t = tokens
    val density = androidx.compose.ui.platform.LocalDensity.current
    val bg = t.accentContainer
    val fg = t.onAccentContainer
    Row(
        modifier
            .graphicsLayer { val k = part(phase(), offset); alpha = k; translationY = with(density) { 10.dp.toPx() } * (1 - k) }
            .height(40.dp)
            .background(t.surface, CircleShape)
            .border(1.dp, t.hairline, CircleShape)
            .padding(start = 6.dp, end = 14.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Box(Modifier.size(28.dp).background(bg, CircleShape), contentAlignment = Alignment.Center) {
            Icon(painterResource(icon), contentDescription = null, tint = fg, modifier = Modifier.size(16.dp))
        }
        Text(label, style = org.desklink.mobile.ui.compose.DeskLinkType.label, color = t.text, maxLines = 1)
    }
}

/** The one soft wash behind a scene: static, from the accent, faint (the theme's own tones). */
@Composable
private fun Wash(color: Color, modifier: Modifier = Modifier) {
    Box(modifier.fillMaxSize().drawBehind { drawRect(org.desklink.mobile.ui.compose.washBrush(color, size)) })
}

@Composable
private fun SceneLaptop(w: Dp, modifier: Modifier = Modifier) {
    val t = tokens
    val frame = max(3f, w.value / 38f).dp
    Column(modifier, horizontalAlignment = Alignment.CenterHorizontally) {
        Canvas(
            Modifier
                .size(w, w * 0.64f)
                .clip(RoundedCornerShape(w * 0.07f))
                .background(DarkTokens.accentContainer)
                .border(frame, t.text, RoundedCornerShape(w * 0.07f)),
        ) {
            fun box(x: Float, y: Float, bw: Float, bh: Float, c: Color) =
                drawRoundRect(c, Offset(size.width * x, size.height * y), Size(size.width * bw, size.height * bh), CornerRadius(4.dp.toPx()))
            box(0.09f, 0.14f, 0.50f, 0.42f, DarkTokens.onAccentContainer.copy(alpha = 0.16f))
            box(0.57f, 0.30f, 0.34f, 0.52f, DarkTokens.onAccentContainer.copy(alpha = 0.28f))
            drawRoundRect(DarkTokens.mint.copy(alpha = 0.8f), Offset(size.width * 0.09f, size.height * 0.88f - 4.dp.toPx()), Size(size.width * 0.30f, 4.dp.toPx()), CornerRadius(2.dp.toPx()))
        }
        Box(Modifier.width(w * 1.24f).height(max(6f, w.value / 15f).dp).background(t.text, RoundedCornerShape(bottomStart = w / 14, bottomEnd = w / 14)))
    }
}

@Composable
private fun ScenePhone(w: Dp, modifier: Modifier = Modifier, content: @Composable BoxScope.() -> Unit) {
    val t = tokens
    val frame = max(3f, w.value / 16f).dp
    val shape = RoundedCornerShape(w * 0.2f)
    Box(modifier.size(w, w * 1.9f).clip(shape).background(t.bg).border(frame, t.text, shape).padding(frame), content = content)
}

@Composable
private fun Tiles(n: Int, modifier: Modifier = Modifier) {
    val t = tokens
    Canvas(modifier.fillMaxSize()) {
        val left = size.width * 0.1f
        val top = size.height * 0.18f
        val gw = size.width * 0.8f
        val gh = size.height * 0.72f
        val gap = 4.dp.toPx()
        val rows = (n + 1) / 2
        val cw = (gw - gap) / 2
        val ch = (gh - gap * (rows - 1)) / rows
        for (i in 0 until n) {
            drawRoundRect(
                if (i == 0) t.accent else t.accentContainer,
                Offset(left + (i % 2) * (cw + gap), top + (i / 2) * (ch + gap)), Size(cw, ch), CornerRadius(6.dp.toPx()),
            )
        }
    }
}

/**
 * The link's packet position 0..1: the packets travel computer to phone once (2.4 s) after the scene has settled, then rest along
 * the line. Negative while it should rest (reduced motion or not yet settled). Nothing loops.
 */
@Composable
private fun rememberLinkPulse(settled: Boolean): () -> Float {
    val reduced = rememberReducedMotion()
    val p = remember { Animatable(-1f) }
    LaunchedEffect(settled, reduced) {
        if (settled && !reduced) { p.snapTo(0f); p.animateTo(1f, tween(2400, easing = LinearEasing)); p.snapTo(-1f) }
    }
    return { p.value }
}

@Composable
private fun BoxScope.SceneWelcome(phase: () -> Float) {
    val t = tokens
    Wash(t.accent)
    val link = rememberLinkPulse(phase() >= 1f)
    Row(Modifier.align(Alignment.TopStart).offset(y = 116.dp).graphicsLayer { alpha = part(phase(), 0f, 0.3f) }.fillMaxWidth().padding(horizontal = 26.dp), verticalAlignment = Alignment.CenterVertically) {
        SceneLaptop(124.dp)
        // The link: three packets travelling from the computer to the phone.
        Box(Modifier.weight(1f).height(8.dp).padding(horizontal = 6.dp).drawBehind {
            drawLine(t.mint.copy(alpha = 0.45f), Offset(0f, size.height / 2), Offset(size.width, size.height / 2), strokeWidth = 2.dp.toPx())
            // The calm link: three packets travel computer to phone once the scene has settled; still, they rest along the line.
            for (i in 0..2) {
                val f = if (link() < 0f) 0.2f + i * 0.3f else frac(link() + i * 0.36f)
                val a = if (f < 0.15f) f / 0.15f else if (f > 0.85f) (1 - f) / 0.15f else 1f
                drawCircle(t.mint.copy(alpha = 0.35f * a), 7.dp.toPx(), Offset(size.width * f, size.height / 2))
                drawCircle(t.mint.copy(alpha = a), 4.dp.toPx(), Offset(size.width * f, size.height / 2))
            }
        })
        ScenePhone(62.dp) { Tiles(6) }
    }
    Chip(R.drawable.sym_desktop_windows, stringResource(R.string.ob_chip_screen), phase, 0.15f, Modifier.align(Alignment.TopStart).offset(16.dp, 22.dp))
    Chip(R.drawable.sym_terminal, stringResource(R.string.ob_chip_terminals), phase, 0.3f, Modifier.align(Alignment.TopEnd).offset((-14).dp, 46.dp))
    Chip(R.drawable.sym_upload_file, stringResource(R.string.ob_chip_files), phase, 0.45f, Modifier.align(Alignment.BottomStart).offset(28.dp, (-30).dp))
    Chip(R.drawable.sym_content_paste, stringResource(R.string.ob_chip_clipboard), phase, 0.6f, Modifier.align(Alignment.BottomEnd).offset((-22).dp, (-52).dp))
}

/** A code that only looks like one (it scans to nothing): three corner marks and a fixed scatter of dots on an 11 x 11 grid. */
@Composable
private fun CodePicture(modifier: Modifier) = Canvas(modifier) {
    val ink = org.desklink.mobile.ui.compose.DeskLinkFixed.logoBg
    val u = size.width / 11
    for ((x, y) in listOf(0 to 0, 8 to 0, 0 to 8)) {
        drawRoundRect(ink, Offset((x + 0.35f) * u, (y + 0.35f) * u), Size(2.3f * u, 2.3f * u), CornerRadius(u * 0.6f), style = androidx.compose.ui.graphics.drawscope.Stroke(u * 0.7f))
        drawRect(ink, Offset((x + 1.1f) * u, (y + 1.1f) * u), Size(0.8f * u, 0.8f * u))
    }
    for (y in 0 until 11) for (x in 0 until 11) {
        val corner = (x < 4 && y < 4) || (x > 6 && y < 4) || (x < 4 && y > 6)
        if (!corner && (x * 7 + y * 5 + x * y * 3) % 5 < 2) drawRoundRect(ink, Offset(x * u + u * 0.08f, y * u + u * 0.08f), Size(u * 0.84f, u * 0.84f), CornerRadius(u * 0.2f))
    }
}

/** Pairing: the code on the computer's screen, this device looking at it, and the tick that follows. */
@Composable
private fun BoxScope.ScenePairing(phase: () -> Float) {
    val t = tokens
    Wash(t.accent)
    Box(Modifier.align(Alignment.Center).offset(x = (-34).dp).graphicsLayer { alpha = part(phase(), 0f, 0.3f) }, contentAlignment = Alignment.TopCenter) {
        SceneLaptop(196.dp)
        Box(Modifier.padding(top = 20.dp).size(86.dp).background(Color.White, RoundedCornerShape(12.dp)), contentAlignment = Alignment.Center) {
            CodePicture(Modifier.size(66.dp))
        }
    }
    ScenePhone(
        88.dp,
        Modifier.align(Alignment.Center).offset(x = 88.dp, y = 34.dp).graphicsLayer { val k = part(phase(), 0.2f); alpha = k; translationX = 24.dp.toPx() * (1 - k) },
    ) { Icon(painterResource(R.drawable.sym_qr_code_scanner), contentDescription = null, tint = t.accent, modifier = Modifier.align(Alignment.Center).size(46.dp)) }
    Box(
        Modifier.align(Alignment.Center).offset(x = 124.dp, y = (-40).dp).graphicsLayer { val k = part(phase(), 0.65f, 0.35f); alpha = k; scaleX = 0.6f + 0.4f * k; scaleY = scaleX }
            .size(44.dp).background(t.mint, CircleShape).border(3.dp, t.surface, CircleShape),
        contentAlignment = Alignment.Center,
    ) { Icon(painterResource(R.drawable.ic_stroke_check), contentDescription = null, tint = t.bg, modifier = Modifier.size(26.dp)) }
}

/** The computer and this device with the link between them, on its canvas. Decorative: the words beside it say everything it shows. */
@Composable
fun OnboardingScene(still: Boolean, modifier: Modifier = Modifier, pairing: Boolean = false) {
    val phase = rememberScenePhase(still)
    Box(modifier.requiredSize(SceneWidth.dp, SceneHeight.dp)) { if (pairing) ScenePairing(phase) else SceneWelcome(phase) }
}
