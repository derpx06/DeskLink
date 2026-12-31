/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose

import androidx.compose.foundation.border
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.unit.dp

// Gradients that depend on a token are made here, so a screen never writes a colour or a Brush literal (GradientSourceScanTest).

/** A fade from the card colour into nothing at the top or bottom of a scrolling body ("there is more this way"). */
fun scrollFadeBrush(card: Color, top: Boolean): Brush {
    val fade = listOf(card, card.copy(alpha = 0f))
    return Brush.verticalGradient(if (top) fade else fade.reversed())
}

/** The mask that fades one end of a sideways-scrolling row, between [startX] and [endX]: [atStart] fades the left end, else the right. */
fun edgeFadeBrush(atStart: Boolean, startX: Float, endX: Float): Brush {
    val fade = listOf(Color.Transparent, Color.Black)
    return Brush.horizontalGradient(if (atStart) fade else fade.reversed(), startX, endX)
}

/** Under the title row of the camera: the live picture darkens toward the top so white words stay readable on a white wall. */
fun scanScrimBrush(): Brush = Brush.verticalGradient(listOf(DeskLinkFixed.scanBg.copy(alpha = 0.6f), Color.Transparent))

/** One soft wash of [color] centred in a box of [size]: the stage behind an onboarding scene. */
fun washBrush(color: Color, size: androidx.compose.ui.geometry.Size): Brush =
    Brush.radialGradient(listOf(color.copy(alpha = 0.16f), Color.Transparent), center = Offset(size.width * 0.5f, size.height * 0.5f), radius = size.minDimension * 0.5f)

/** A halo of [color] fading out from the centre of a box of [size]: the glow behind the app mark when it settles in. */
fun haloBrush(color: Color, size: androidx.compose.ui.geometry.Size): Brush =
    Brush.radialGradient(listOf(color.copy(alpha = 0.55f), Color.Transparent), center = Offset(size.width / 2, size.height / 2), radius = size.minDimension / 2)

/** The sheen at the top of a frosted bar: [sheen] fades to nothing downwards, so the glass has a lit edge instead of a hard line. */
fun frostSheenBrush(sheen: Color): Brush = Brush.verticalGradient(listOf(sheen, sheen.copy(alpha = 0f)))

/** The picker's hue strip: every hue at full saturation, left to right. */
fun hueStripBrush(): Brush = Brush.horizontalGradient((0..6).map { Color.hsv(it * 60f % 360f, 1f, 1f) })

/** The picker's square at [hue]: [satBrush] (white to the pure hue, left to right) with [valueBrush] (clear to black, downwards) drawn over it. */
fun satBrush(hue: Float): Brush = Brush.horizontalGradient(listOf(Color.White, Color.hsv(hue, 1f, 1f)))
fun valueBrush(): Brush = Brush.verticalGradient(listOf(Color.Transparent, Color.Black))

/** The "Custom" swatch before a colour is chosen: all the hues around a disc. */
fun rainbowSweepBrush(): Brush = Brush.sweepGradient((0..6).map { Color.hsv(it * 60f % 360f, 0.75f, 1f) })

/** The update sheet's banner: a deep diagonal from [top] to [bottom]. */
fun updateBannerBrush(top: Color, bottom: Color): Brush = Brush.linearGradient(listOf(top, bottom))

/**
 * The 1 dp edge of a card, lit from above: over the first [reach] px a dark card's edge goes from a bright rim to the hairline, a light
 * card's from almost nothing to a firmer line, as if it stood on the page. High contrast keeps its one strong line.
 */
fun DeskLinkColors.cardEdgeBrush(reach: Float): Brush = when {
    isHighContrast -> SolidColor(hairline)
    isDark -> Brush.verticalGradient(listOf(DeskLinkFixed.cardRim, cardEdgeRest), endY = reach)
    else -> Brush.verticalGradient(listOf(hairline.copy(alpha = 0.05f), cardEdgeRest), endY = reach)
}

/** The edge below the lit part, and of a grouped card's later rows. */
val DeskLinkColors.cardEdgeRest: Color get() = if (isHighContrast || isDark) hairline else hairline.copy(alpha = 0.13f)

/** The edge every card wears ([cardEdgeBrush]). */
@androidx.compose.runtime.Composable
fun androidx.compose.ui.Modifier.cardEdge(shape: androidx.compose.ui.graphics.Shape): androidx.compose.ui.Modifier =
    border(1.dp, tokens.cardEdgeBrush(with(androidx.compose.ui.platform.LocalDensity.current) { 56.dp.toPx() }), shape)
