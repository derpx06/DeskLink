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

// The scenes of the tour: calm stages, each drawn on a fixed 328 x 350 dp canvas (the design's) that the screen scales to fit its
// card. A scene plays ONCE when it appears (about 1.2 s: parts settle into place) and then holds; nothing loops. "Remove
// animations" shows the settled picture at once. No words are drawn into the art except the chips' own string resources.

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

private enum class Tone { Accent, Mint }

@Composable
private fun Chip(@DrawableRes icon: Int, label: String, phase: () -> Float, offset: Float, modifier: Modifier, tone: Tone = Tone.Accent, mono: Boolean = false) {
    val t = tokens
    val density = androidx.compose.ui.platform.LocalDensity.current
    // A slow float, a few dp up and down, each chip on its own period; none under "Remove animations".
    val reduced = org.desklink.mobile.ui.compose.components.rememberReducedMotion()
    val floatY by androidx.compose.animation.core.rememberInfiniteTransition(label = "float").animateFloat(
        -1f, 1f, androidx.compose.animation.core.infiniteRepeatable(tween(2800 + (offset * 1500).toInt(), easing = FastOutSlowInEasing), androidx.compose.animation.core.RepeatMode.Reverse), label = "y",
    )
    val (bg, fg) = when (tone) {
        Tone.Accent -> t.accentContainer to t.onAccentContainer
        Tone.Mint -> t.mint.copy(alpha = 0.18f).compositeOver(t.surface) to t.mintText
    }
    Row(
        modifier
            .parallax(22.dp)
            .graphicsLayer { val k = part(phase(), offset); alpha = k; translationY = with(density) { 10.dp.toPx() } * (1 - k) + if (reduced) 0f else with(density) { 4.dp.toPx() } * floatY }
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
        Text(label, style = org.desklink.mobile.ui.compose.DeskLinkType.label, color = t.text, maxLines = 1, fontFamily = if (mono) MonoFamily else null)
        // The text chip ("git push") has a caret that blinks; it stays lit under "Remove animations".
        if (mono) {
            val caret by androidx.compose.animation.core.rememberInfiniteTransition(label = "caret").animateFloat(
                1f, 0f, androidx.compose.animation.core.infiniteRepeatable(tween(530, easing = LinearEasing), androidx.compose.animation.core.RepeatMode.Reverse), label = "c",
            )
            Box(Modifier.size(width = 2.dp, height = 14.dp).graphicsLayer { alpha = if (reduced) 1f else caret }.background(t.accent))
        }
    }
}

/** The one soft wash behind a scene: static, from the accent, faint (the theme's own tones). */
@Composable
private fun Wash(color: Color, modifier: Modifier = Modifier) {
    Box(modifier.fillMaxSize().parallax((-10).dp).drawBehind { drawRect(org.desklink.mobile.ui.compose.washBrush(color, size)) })
}

@Composable
private fun SceneLaptop(w: Dp, modifier: Modifier = Modifier) {
    val t = tokens
    val frame = max(3f, w.value / 38f).dp
    Column(modifier.parallax(10.dp), horizontalAlignment = Alignment.CenterHorizontally) {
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
    Box(modifier.parallax(14.dp).size(w, w * 1.9f).clip(shape).background(t.bg).border(frame, t.text, shape).padding(frame), content = content)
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

// ---- 1: welcome ---------------------------------------------------------------------------------------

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

// ---- 2: control -----------------------------------------------------------------------------------------

private val CursorPath = listOf(
    floatArrayOf(0f, 0.30f, 0.62f), floatArrayOf(0.25f, 0.62f, 0.30f), floatArrayOf(0.35f, 0.62f, 0.30f),
    floatArrayOf(0.60f, 0.44f, 0.50f), floatArrayOf(0.75f, 0.44f, 0.50f), floatArrayOf(1f, 0.30f, 0.62f),
)

/** The pointer's place at [p] (fractions of the screen): the design's keyframes, linear between them. */
internal fun cursorAt(p: Float): Pair<Float, Float> {
    val b = CursorPath.indexOfLast { it[0] <= p }.coerceAtMost(CursorPath.lastIndex - 1)
    val a = CursorPath[b]
    val c = CursorPath[b + 1]
    val k = ((p - a[0]) / (c[0] - a[0])).coerceIn(0f, 1f)
    return (a[1] + (c[1] - a[1]) * k) to (a[2] + (c[2] - a[2]) * k)
}

@Composable
private fun BoxScope.SceneControl(phase: () -> Float) {
    val t = tokens
    Wash(t.accent)
    ScenePhone(168.dp, Modifier.align(Alignment.TopCenter).offset(y = 16.dp).graphicsLayer { val k = part(phase(), 0f, 0.5f); alpha = k; scaleX = 0.94f + 0.06f * k; scaleY = 0.94f + 0.06f * k }) {
        BoxWithConstraints(Modifier.fillMaxSize().background(DarkTokens.accentContainer)) {
            val w = maxWidth
            val h = maxHeight
            // A window and a terminal on the computer's screen.
            Column(Modifier.offset(w * 0.08f, h * 0.10f).size(w * 0.62f, h * 0.34f).background(DarkTokens.text.copy(alpha = 0.9f), RoundedCornerShape(8.dp))) {
                Row(Modifier.fillMaxWidth().height(12.dp).background(LightTokens.surface2, RoundedCornerShape(topStart = 8.dp, topEnd = 8.dp)).padding(start = 6.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(3.dp)) {
                    listOf(DarkTokens.red, DarkTokens.amber, DarkTokens.mint).forEach { Box(Modifier.size(5.dp).background(it, CircleShape)) }
                }
                listOf(70, 50, 60).forEach { Box(Modifier.padding(start = 8.dp, end = 8.dp, top = 6.dp).fillMaxWidth(it / 100f).height(4.dp).background(LightTokens.hairlineStrong, RoundedCornerShape(2.dp))) }
            }
            Column(Modifier.offset(w * 0.40f, h * 0.38f).size(w * 0.52f, h * 0.30f).background(DarkTokens.bg, RoundedCornerShape(8.dp)).border(1.dp, DarkTokens.hairlineStrong, RoundedCornerShape(8.dp)).padding(6.dp)) {
                listOf(60 to DarkTokens.textDim, 80 to DarkTokens.mint, 40 to DarkTokens.textDim).forEachIndexed { i, (pct, c) ->
                    Box(Modifier.padding(top = if (i == 0) 2.dp else 5.dp).fillMaxWidth(pct / 100f).height(3.dp).background(c, RoundedCornerShape(2.dp)))
                }
            }
            // The phone's own keys: keyboard, touchpad, paste.
            Row(Modifier.align(Alignment.BottomCenter).fillMaxWidth().height(h * 0.22f).background(DarkTokens.bg.copy(alpha = 0.55f)), horizontalArrangement = Arrangement.spacedBy(10.dp, Alignment.CenterHorizontally), verticalAlignment = Alignment.CenterVertically) {
                listOf(R.drawable.sym_keyboard, R.drawable.sym_touchpad_mouse, R.drawable.sym_content_paste).forEach {
                    Box(Modifier.size(30.dp).background(DarkTokens.text.copy(alpha = 0.14f), CircleShape), contentAlignment = Alignment.Center) {
                        Icon(painterResource(it), contentDescription = null, tint = DarkTokens.text, modifier = Modifier.size(16.dp))
                    }
                }
            }
            Canvas(Modifier.fillMaxSize()) {
                // The pointer glides along the design's path once and rests on the window it taps; the ripple plays once at the end.
                val p = phase() * 0.3f
                val (cx, cy) = cursorAt(p)
                val at = Offset(size.width * cx, size.height * cy)
                val r = part(phase(), 0.75f, 0.25f)
                if (r > 0f && r < 1f) drawCircle(DarkTokens.accent.copy(alpha = 0.6f * (1 - r)), 22.dp.toPx() * r, Offset(size.width * 0.62f + 6.dp.toPx(), size.height * 0.30f + 8.dp.toPx()))
                val path = Path().apply {
                    val sx = 14.dp.toPx()
                    val sy = 20.dp.toPx()
                    moveTo(at.x, at.y)
                    lineTo(at.x + sx, at.y + sy * 0.62f)
                    lineTo(at.x + sx * 0.55f, at.y + sy * 0.66f)
                    lineTo(at.x + sx * 0.78f, at.y + sy)
                    lineTo(at.x + sx * 0.62f, at.y + sy)
                    lineTo(at.x + sx * 0.40f, at.y + sy * 0.70f)
                    lineTo(at.x, at.y + sy * 0.92f)
                    close()
                }
                drawPath(path, DarkTokens.text)
            }
        }
    }
    // The dashed link between the two chips, its dashes marching along (still under "Remove animations").
    val still = org.desklink.mobile.ui.compose.components.rememberReducedMotion()
    val march by androidx.compose.animation.core.rememberInfiniteTransition(label = "march").animateFloat(
        0f, -24f, androidx.compose.animation.core.infiniteRepeatable(tween(1400, easing = LinearEasing)), label = "dash",
    )
    Canvas(Modifier.fillMaxSize().graphicsLayer { alpha = part(phase(), 0.5f, 0.3f) }) {
        val path = Path().apply { moveTo(size.width * 0.22f, size.height * 0.26f); cubicTo(size.width * 0.05f, size.height * 0.62f, size.width * 0.55f, size.height * 0.5f, size.width * 0.76f, size.height * 0.80f) }
        drawPath(path, DarkTokens.accent.copy(alpha = 0.55f), style = androidx.compose.ui.graphics.drawscope.Stroke(2.dp.toPx(), cap = androidx.compose.ui.graphics.StrokeCap.Round, pathEffect = androidx.compose.ui.graphics.PathEffect.dashPathEffect(floatArrayOf(8.dp.toPx(), 8.dp.toPx()), if (still) 0f else march.dp.toPx())))
    }
    Chip(R.drawable.sym_public, stringResource(R.string.ob_chip_wifi), phase, 0.4f, Modifier.align(Alignment.TopStart).offset(10.dp, 70.dp), Tone.Mint)
    Chip(R.drawable.sym_touchpad_mouse, stringResource(R.string.ob_chip_touchpad), phase, 0.6f, Modifier.align(Alignment.BottomEnd).offset((-8).dp, (-56).dp))
}

// ---- 3: terminals ---------------------------------------------------------------------------------------

/** One terminal line: a prompt glyph and a bar for its words (width as a fraction, tone). Drawn, so nothing here needs translating. */
private class TermLine(val width: Float, val tone: Color, val prompt: Boolean)

private val TerminalLines = listOf(
    TermLine(0.50f, DarkTokens.text, true), TermLine(0.42f, DarkTokens.text, true), TermLine(0.62f, DarkTokens.textDim, false),
    TermLine(0.38f, DarkTokens.mint, false), TermLine(0.58f, DarkTokens.text, true), TermLine(0.70f, DarkTokens.text, false),
)

@Composable
private fun BoxScope.SceneTerminals(phase: () -> Float, still: Boolean) {
    val t = tokens
    Wash(t.accent)
    // The lines appear one after another, once: a finite animation, nothing loops.
    val shown = remember { Animatable(if (still) TerminalLines.size.toFloat() else 0f) }
    LaunchedEffect(still) { if (!still) shown.animateTo(TerminalLines.size.toFloat(), tween(TerminalLines.size * 380, 300, LinearEasing)) else shown.snapTo(TerminalLines.size.toFloat()) }
    Column(
        Modifier.align(Alignment.TopCenter).offset(y = 26.dp).padding(horizontal = 16.dp).fillMaxWidth()
            .background(DarkTokens.bg, RoundedCornerShape(20.dp)).border(1.dp, DarkTokens.hairlineStrong, RoundedCornerShape(20.dp)).padding(14.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(">_", style = org.desklink.mobile.ui.compose.DeskLinkType.monoSmall, color = DarkTokens.accent, modifier = Modifier.background(DarkTokens.accentContainer, RoundedCornerShape(6.dp)).padding(horizontal = 6.dp, vertical = 2.dp))
            Box(Modifier.weight(1f)) { Box(Modifier.size(width = 44.dp, height = 8.dp).background(DarkTokens.text.copy(alpha = 0.7f), RoundedCornerShape(4.dp))) }
            Box(Modifier.size(7.dp).background(DarkTokens.mint, CircleShape))
        }
        Column(Modifier.padding(top = 12.dp)) {
            TerminalLines.forEachIndexed { i, line ->
                val a = (shown.value - i).coerceIn(0f, 1f)
                Row(Modifier.height(18.dp).graphicsLayer { alpha = a }, verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    Text(if (line.prompt) "$" else " ", style = org.desklink.mobile.ui.compose.DeskLinkType.monoSmall, color = DarkTokens.textDim)
                    Box(Modifier.fillMaxWidth(line.width).height(6.dp).background(line.tone.copy(alpha = 0.85f), RoundedCornerShape(3.dp)))
                }
            }
        }
        // The cursor after the last line blinks; it stays lit under "Remove animations".
        val reducedMotion = org.desklink.mobile.ui.compose.components.rememberReducedMotion()
        val blink by androidx.compose.animation.core.rememberInfiniteTransition(label = "blink").animateFloat(
            1f, 0f, androidx.compose.animation.core.infiniteRepeatable(tween(530, easing = LinearEasing), androidx.compose.animation.core.RepeatMode.Reverse), label = "b",
        )
        Row(Modifier.height(18.dp).graphicsLayer { alpha = (shown.value - 5.5f).coerceIn(0f, 1f) }, verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            Text("$", style = org.desklink.mobile.ui.compose.DeskLinkType.monoSmall, color = DarkTokens.textDim)
            Box(Modifier.size(width = 7.dp, height = 12.dp).graphicsLayer { alpha = if (reducedMotion) 1f else blink }.background(DarkTokens.accent, RoundedCornerShape(1.dp)))
        }
        val keys = (shown.value - 5f).coerceIn(0f, 1f)
        Row(Modifier.padding(top = 12.dp).graphicsLayer { alpha = keys }, horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.weight(1f).height(38.dp).background(DarkTokens.accent, CircleShape), contentAlignment = Alignment.Center) { Icon(painterResource(R.drawable.ic_stroke_check), contentDescription = null, tint = DarkTokens.onAccent, modifier = Modifier.size(18.dp)) }
            Box(Modifier.weight(1f).height(38.dp).border(1.dp, DarkTokens.hairlineStrong, CircleShape), contentAlignment = Alignment.Center) { Icon(painterResource(R.drawable.sym_close), contentDescription = null, tint = DarkTokens.text, modifier = Modifier.size(18.dp)) }
            Box(Modifier.size(38.dp).background(DarkTokens.red, CircleShape), contentAlignment = Alignment.Center) {
                Icon(painterResource(R.drawable.sym_mic), contentDescription = null, tint = DarkTokens.coralContainer, modifier = Modifier.size(18.dp))
            }
        }
    }
    Chip(R.drawable.sym_terminal, stringResource(R.string.ob_chip_same_terminal), phase, 0.7f, Modifier.align(Alignment.BottomStart).offset(30.dp, (-18).dp), Tone.Mint)
}

// ---- 4: share -------------------------------------------------------------------------------------------

@Composable
private fun BoxScope.SceneShare(phase: () -> Float) {
    val t = tokens
    Wash(t.accent)
    SceneLaptop(132.dp, Modifier.align(Alignment.TopEnd).offset((-14).dp, 34.dp).graphicsLayer { alpha = part(phase(), 0f, 0.3f) })
    ScenePhone(66.dp, Modifier.align(Alignment.BottomStart).offset(30.dp, (-18).dp).graphicsLayer { alpha = part(phase(), 0.05f, 0.3f) }) { Tiles(4) }
    // Three files leave the phone one after another and shrink into the computer.
    val cards = listOf(
        Triple(R.drawable.sym_image, androidx.compose.ui.graphics.SolidColor(DarkTokens.accentContainer), DarkTokens.onAccentContainer),
        Triple(R.drawable.sym_description, androidx.compose.ui.graphics.SolidColor(t.accentContainer), t.onAccentContainer),
        Triple(R.drawable.sym_folder_zip, androidx.compose.ui.graphics.SolidColor(t.accentContainer), t.onAccentContainer),
    )
    val density = androidx.compose.ui.platform.LocalDensity.current
    cards.forEachIndexed { i, (icon, brush, fg) ->
        Box(
            Modifier.align(Alignment.TopStart).offset(40.dp, 214.dp).size(44.dp, 54.dp)
                .graphicsLayer {
                    // Each file leaves the phone in turn and settles on its way to the computer, once.
                    val q = part(phase(), 0.2f + i * 0.12f, 0.5f) * (0.35f + 0.25f * i)
                    translationX = with(density) { 190.dp.toPx() } * q
                    translationY = -with(density) { 176.dp.toPx() } * q
                    scaleX = 1f - 0.5f * q
                    scaleY = 1f - 0.5f * q
                    rotationZ = -8f * (1 - q)
                    alpha = min(1f, q / 0.1f)
                }
                .background(brush, RoundedCornerShape(10.dp)).border(2.dp, t.surface, RoundedCornerShape(10.dp)),
            contentAlignment = Alignment.Center,
        ) { Icon(painterResource(icon), contentDescription = null, tint = fg, modifier = Modifier.size(22.dp)) }
    }
    Chip(R.drawable.sym_content_paste, stringResource(R.string.ob_chip_code), phase, 0.15f, Modifier.align(Alignment.TopStart).offset(12.dp, 22.dp), mono = true)
    Chip(R.drawable.sym_download, stringResource(R.string.ob_chip_saved), phase, 0.75f, Modifier.align(Alignment.TopEnd).offset((-16).dp, 168.dp), Tone.Mint)
}

/** The scenes, each on its 328 x 350 canvas: the glance's welcome, then one per tour page. */
enum class Scene { WELCOME, CONTROL, TERMINALS, SHARE }

/** [scene] on its canvas. Decorative: the words beside it say everything it shows. */
@Composable
fun OnboardingScene(scene: Scene, still: Boolean, modifier: Modifier = Modifier) {
    val phase = rememberScenePhase(still)
    Box(modifier.requiredSize(SceneWidth.dp, SceneHeight.dp)) {
        when (scene) {
            Scene.WELCOME -> SceneWelcome(phase)
            Scene.CONTROL -> SceneControl(phase)
            Scene.TERMINALS -> SceneTerminals(phase, still)
            Scene.SHARE -> SceneShare(phase)
        }
    }
}
