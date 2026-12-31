/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.components

import androidx.annotation.DrawableRes
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.repeatable
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import org.desklink.mobile.ui.compose.cardEdgeBrush
import org.desklink.mobile.ui.compose.DeskLinkMotion
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.composed
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.LocalReducedMotion
import org.desklink.mobile.ui.compose.DeskLinkColors
import org.desklink.mobile.ui.compose.pressScale
import org.desklink.mobile.ui.compose.tokens
import org.desklink.mobile.ui.compose.hueTint
import org.desklink.mobile.ui.compose.isHighContrast
import androidx.compose.ui.graphics.drawOutline

/**
 * The shared pieces of the new look (reference mockups): a mono micro-label, state chips, the pulsing live dot, the accent bento card,
 * the progress-ring pill. Colours come from the tokens only, so every accent and background choice recolours them.
 */

/** White text on the hero card must read at this contrast on both stops (the subtitle is white at 92 %, so a little above 4.5). */
internal const val HERO_MIN_CONTRAST = 5.0

/**
 * The two stops of the accent-deep gradient behind a hero card: the accent's hue, saturated, and each darkened until white text
 * measures at least [HERO_MIN_CONTRAST] on it. A fixed brightness was not enough: it read well on blue and at about 2:1 on green,
 * where the same value is far lighter to the eye.
 */
fun DeskLinkColors.heroStops(): Pair<Color, Color> {
    val hsv = FloatArray(3)
    android.graphics.Color.colorToHSV(accent.toArgb(), hsv)
    val h = hsv[0]
    fun deep(s: Float, v: Float): Color {
        var value = v
        var c = Color.hsv(h, s, value)
        while (value > 0.2f && androidx.core.graphics.ColorUtils.calculateContrast(Color.White.toArgb(), c.toArgb()) < HERO_MIN_CONTRAST) {
            value -= 0.02f
            c = Color.hsv(h, s, value)
        }
        return c
    }
    return deep(0.70f, 0.93f) to deep(0.82f, 0.70f)
}

/** A 7 dp dot that sends out three rings when it goes [live], then rests (an endless ring kept Home drawing every frame); still under reduced motion. */
@Composable
fun LiveDot(color: Color, modifier: Modifier = Modifier, live: Boolean = true) {
    val reduced = LocalReducedMotion.current
    val ripple = remember { Animatable(0f) }
    LaunchedEffect(live, reduced) {
        if (live && !reduced) ripple.animateTo(1f, repeatable(3, tween(2000, easing = LinearEasing)))
        ripple.snapTo(0f)
    }
    Canvas(modifier.size(14.dp)) {
        val r = 3.5.dp.toPx()
        val phase = ripple.value
        if (phase > 0f) drawCircle(color.copy(alpha = 0.45f * (1f - phase)), radius = r + 4.dp.toPx() * phase)
        drawCircle(color, radius = r)
    }
}

/** A state shown as a pill: a dot and a word ("Connected", "Away", "Needs your OK"). The word carries the meaning, the colour supports it. */
@Composable
fun StateChip(text: String, color: Color, modifier: Modifier = Modifier) {
    val t = tokens
    Row(
        modifier.heightIn(min = 28.dp).clip(CircleShape).background(color.copy(alpha = if (t.isDark) 0.16f else 0.12f)).padding(horizontal = 12.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Box(Modifier.size(6.dp).background(color, CircleShape))
        Text(text, style = DeskLinkType.chip, color = color, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

/**
 * The big card of Home's bento: the accent's own gradient, a soft white glow circle at the top right, a 44 dp round icon, a title and a
 * line. [height] is 192 dp in the two-column bento. White text on the deep stops (at least 4.5:1 by construction).
 */
@Composable
fun BentoHeroCard(
    @DrawableRes icon: Int, title: String, subtitle: String?, onClick: () -> Unit,
    modifier: Modifier = Modifier, enabled: Boolean = true, onDisabledClick: (() -> Unit)? = null,
) {
    val t = tokens
    val (top, bottom) = t.heroStops()
    val shape = RoundedCornerShape(28.dp)
    // Out of reach: the same card on the quiet surface. White at half strength on the bright gradient read as an active card with weak text.
    val ink = if (enabled) Color.White else t.text
    Box(
        modifier.heightIn(min = 168.dp).pressScale()
            .shadow(if (t.isHighContrast || !enabled) 0.dp else 14.dp, shape, ambientColor = bottom.copy(alpha = 0.35f), spotColor = bottom.copy(alpha = 0.45f))
            .clip(shape)
            .then(if (enabled) Modifier.background(Brush.linearGradient(listOf(top, bottom))) else Modifier.background(t.surface).hairlineInset(shape))
            .drawBehind {
                if (!enabled) return@drawBehind
                // The glow: a white radial circle that fades out, partly off the card.
                drawCircle(Brush.radialGradient(listOf(Color.White.copy(alpha = 0.28f), Color.Transparent), center = Offset(size.width - 8.dp.toPx(), 8.dp.toPx()), radius = 90.dp.toPx()), radius = 90.dp.toPx(), center = Offset(size.width - 8.dp.toPx(), 8.dp.toPx()))
            }
            .graphicsLayer { alpha = if (enabled) 1f else 0.5f }
            .clickable(enabled = enabled || onDisabledClick != null, role = Role.Button, onClick = if (enabled) onClick else onDisabledClick ?: onClick)
            .padding(18.dp),
    ) {
        Box(Modifier.size(44.dp).background(if (enabled) Color.White.copy(alpha = 0.18f) else t.surface2, CircleShape).align(Alignment.TopStart), contentAlignment = Alignment.Center) {
            Icon(painterResource(icon), contentDescription = null, tint = ink, modifier = Modifier.size(22.dp))
        }
        Column(Modifier.align(Alignment.BottomStart), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(title, style = DeskLinkType.rowTitle.copy(fontSize = androidx.compose.ui.unit.TextUnit(20f, androidx.compose.ui.unit.TextUnitType.Sp), lineHeight = androidx.compose.ui.unit.TextUnit(24f, androidx.compose.ui.unit.TextUnitType.Sp)), color = ink)
            if (subtitle != null) Text(subtitle, style = DeskLinkType.rowSummary, color = if (enabled) Color.White.copy(alpha = 0.92f) else ink)
        }
    }
}

/** A small bento card: surface, 24 dp corners, a 1 dp inset hairline, the accent glyph and a 15/600 label. At least 84 dp, a 48 dp target. */
@Composable
fun BentoSmallCard(
    @DrawableRes icon: Int, label: String, onClick: () -> Unit,
    modifier: Modifier = Modifier, hue: Color, enabled: Boolean = true, onDisabledClick: (() -> Unit)? = null,
) {
    val t = tokens
    val tint = t.hueTint(hue)
    val shape = RoundedCornerShape(24.dp)
    Column(
        modifier.heightIn(min = 84.dp).pressScale().clip(shape).background(t.surface).hairlineInset(shape)
            .graphicsLayer { alpha = if (enabled) 1f else 0.5f }
            .clickable(enabled = enabled || onDisabledClick != null, role = Role.Button, onClick = if (enabled) onClick else onDisabledClick ?: onClick)
            .padding(horizontal = 16.dp, vertical = 14.dp),
        verticalArrangement = Arrangement.SpaceBetween,
    ) {
        IconTile(icon, size = 32.dp, radius = 11.dp, container = tint.tile, content = tint.glyph)
        Text(label, style = DeskLinkType.rowTitle, color = t.text, maxLines = 2)
    }
}

/** A 1 dp line just inside [shape], over the content: the card edge that needs no border. */
fun Modifier.hairlineInset(shape: androidx.compose.ui.graphics.Shape): Modifier = composed {
    val t = tokens
    drawBehind {
        val outline = shape.createOutline(size, layoutDirection, this)
        drawOutline(outline, t.cardEdgeBrush(56.dp.toPx()), style = Stroke(width = 1.dp.toPx()))
    }
}

/**
 * "N steps to finish setting up": an accent-tonal pill, 52 dp tall, a small progress ring ([done] of [total]), one line, a chevron.
 * The whole pill is the target.
 */
@Composable
fun ProgressRingPill(text: String, done: Int, total: Int, onClick: () -> Unit, modifier: Modifier = Modifier) {
    val t = tokens
    val frac by androidx.compose.animation.core.animateFloatAsState(if (total <= 0) 0f else (done.toFloat() / total).coerceIn(0f, 1f), tween(if (LocalReducedMotion.current) 0 else DeskLinkMotion.SLOW), label = "setup")
    Row(
        modifier.fillMaxWidth().heightIn(min = 52.dp).pressScale().clip(CircleShape).background(t.accentContainer).clickable(role = Role.Button, onClick = onClick).padding(start = 10.dp, end = 16.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Canvas(Modifier.size(34.dp)) {
            val w = 4.dp.toPx()
            val inset = w / 2
            val arc = Size(size.width - w, size.height - w)
            drawArc(t.accent.copy(alpha = 0.25f), 0f, 360f, false, Offset(inset, inset), arc, style = Stroke(w))
            drawArc(t.accent, -90f, (frac * 360f).coerceAtLeast(40f), false, Offset(inset, inset), arc, style = Stroke(w, cap = StrokeCap.Round))
        }
        Text(text, Modifier.weight(1f), style = DeskLinkType.rowTitle, color = t.accentText, maxLines = 2)
        Icon(painterResource(org.desklink.mobile.R.drawable.sym_chevron_right), contentDescription = null, tint = t.accentText, modifier = Modifier.size(18.dp))
    }
}

/** A mono micro-label ("CONNECTED · WI-FI · 12 MS", dates): 11 sp, wide tracking, the secondary text colour. */
@Composable
fun MonoLabel(text: String, modifier: Modifier = Modifier, color: Color = tokens.textDim) {
    Text(text, modifier, style = DeskLinkType.monoLabel, color = color, maxLines = 1, overflow = TextOverflow.Ellipsis)
}

/**
 * The head of a bottom sheet: a mono micro-label over a serif title (Display style), 24 dp from the sides. Use inside
 * [DeskBottomSheet]; rows go in a [SheetGroup] under it.
 */
@Composable
fun SheetHeader(title: String, modifier: Modifier = Modifier, micro: String? = null) {
    val t = tokens
    Column(modifier.fillMaxWidth().padding(start = 24.dp, end = 24.dp, bottom = 12.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
        if (micro != null) MonoLabel(micro)
        Text(title, style = DeskLinkType.homeName.copy(fontSize = androidx.compose.ui.unit.TextUnit(32f, androidx.compose.ui.unit.TextUnitType.Sp), lineHeight = androidx.compose.ui.unit.TextUnit(36f, androidx.compose.ui.unit.TextUnitType.Sp), letterSpacing = androidx.compose.ui.unit.TextUnit(-0.8f, androidx.compose.ui.unit.TextUnitType.Sp)), color = t.text,
            modifier = Modifier.semantics { heading() })
    }
}

/** A grouped surface for sheet rows: 24 dp corners, the surface tone, a 1 dp inset hairline, 16 dp from the sheet's sides. */
@Composable
fun SheetGroup(modifier: Modifier = Modifier, content: @Composable androidx.compose.foundation.layout.ColumnScope.() -> Unit) {
    val t = tokens
    val shape = RoundedCornerShape(24.dp)
    Column(modifier.fillMaxWidth().padding(horizontal = 16.dp).clip(shape).background(t.surface).hairlineInset(shape)) { content() }
}
