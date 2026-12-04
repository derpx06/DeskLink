/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.screen.onboarding

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import org.desklink.mobile.ui.compose.DeskLinkMotion
import org.desklink.mobile.ui.compose.LocalReducedMotion
import org.desklink.mobile.ui.compose.components.AppMark
import org.desklink.mobile.ui.compose.tokens

// The first-run motion: one-shot, nothing loops at rest, and every piece is a short fade under reduced motion.

/** How far a finger has dragged the stage, -1..1 (right is positive): layers of a scene follow it by their own depth. */
val LocalParallax = compositionLocalOf<() -> Float> { { 0f } }

/** Moves this layer sideways by [depth] x the drag: the nearer a layer, the larger its depth (a negative depth moves against the finger). */
fun Modifier.parallax(depth: Dp): Modifier = composed {
    val shift = LocalParallax.current
    val px = with(LocalDensity.current) { depth.toPx() }
    graphicsLayer { translationX = shift() * px }
}

/**
 * Staggered reveal of a line of text: fades in and rises 10 dp over 420 ms, [index] x 110 ms after [after] ms. Once, when it enters.
 * Reduced motion: a 90 ms fade, no rise, no delay.
 */
fun Modifier.reveal(index: Int, after: Int = 0): Modifier = composed {
    val reduced = LocalReducedMotion.current
    val p = remember { Animatable(0f) }
    LaunchedEffect(reduced) {
        if (reduced) p.animateTo(1f, tween(DeskLinkMotion.REDUCED_FADE))
        else {
            delay((after + index * 110).toLong())
            p.animateTo(1f, tween(420, easing = FastOutSlowInEasing))
        }
    }
    val rise = with(LocalDensity.current) { 10.dp.toPx() }
    graphicsLayer { alpha = p.value; translationY = if (reduced) 0f else (1f - p.value) * rise }
}

/**
 * The app mark settling in with its glow: the tile drops from 82 % to full size on a soft spring while a halo of the accent swells
 * behind it once and eases to a quiet rest. Nothing repeats. Reduced motion: both fade in over 90 ms.
 */
@Composable
fun LogoSettle(size: Dp = 64.dp, modifier: Modifier = Modifier) {
    val reduced = LocalReducedMotion.current
    val mark = remember { Animatable(if (reduced) 1f else 0.82f) }
    val fade = remember { Animatable(0f) }
    val halo = remember { Animatable(0f) }
    LaunchedEffect(reduced) {
        if (reduced) {
            kotlinx.coroutines.coroutineScope { launch { fade.animateTo(1f, tween(DeskLinkMotion.REDUCED_FADE)) }; launch { halo.animateTo(0.35f, tween(DeskLinkMotion.REDUCED_FADE)) } }
        } else {
            kotlinx.coroutines.coroutineScope {
                launch { fade.animateTo(1f, tween(360)) }
                launch { mark.animateTo(1f, spring(dampingRatio = 0.55f, stiffness = 220f)) }
                launch { halo.animateTo(1f, tween(700, easing = FastOutSlowInEasing)); halo.animateTo(0.35f, tween(900)) }
            }
        }
    }
    val glow = tokens.accent
    Box(modifier.size(size * 2.2f), contentAlignment = Alignment.Center) {
        Canvas(Modifier.size(size * 2.2f).graphicsLayer { alpha = halo.value; val k = 0.8f + 0.2f * halo.value; scaleX = k; scaleY = k }) {
            drawCircle(org.desklink.mobile.ui.compose.haloBrush(glow, this.size), radius = this.size.minDimension / 2)
        }
        AppMark(Modifier.graphicsLayer { alpha = fade.value; scaleX = mark.value; scaleY = mark.value }, size)
    }
}
