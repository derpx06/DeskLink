/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.tween
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.waitForUpOrCancellation
import androidx.compose.foundation.indication
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.animation.core.spring

/**
 * An entrance, once per visit (per time this composable enters): fade and a 6 dp rise over 280 ms ease-out, started
 * [index] x 40 ms late (six steps at most). Reduced motion: a 90 ms fade, no rise, no delay.
 */
fun Modifier.enter(index: Int = 0): Modifier = composed {
    val reduced = LocalReducedMotion.current
    val progress = remember { Animatable(if (reduced) 1f else 0f) }
    LaunchedEffect(Unit) {
        if (reduced) {
            progress.snapTo(0f)
            progress.animateTo(1f, tween(DeskLinkMotion.REDUCED_FADE))
        } else {
            kotlinx.coroutines.delay(DeskLinkMotion.staggerDelay(index).toLong())
            progress.animateTo(1f, tween(DeskLinkMotion.ENTER, easing = DeskLinkMotion.easeOut))
        }
    }
    val rise = androidx.compose.ui.platform.LocalDensity.current.run { DeskLinkMotion.RISE.toPx() }
    graphicsLayer {
        val p = progress.value
        alpha = p
        translationY = if (reduced) 0f else (1f - p) * rise
    }
}

/**
 * The visible part of a control whose touch box is bigger than it looks (a chip in its 48 dp box): the ripple keeps to [shape] and the
 * part presses in. The clickable carries the same [source] and `indication = null`.
 */
@Composable
fun Modifier.pressable(source: androidx.compose.foundation.interaction.InteractionSource, shape: androidx.compose.ui.graphics.Shape): Modifier =
    pressScale(source).clip(shape).indication(source, androidx.compose.material3.ripple())

/** Scales to 0.97 on a spring while a finger is down (observes only: clicks and scrolls are untouched). Nothing under reduced motion. */
fun Modifier.pressScale(): Modifier = composed {
    val reduced = LocalReducedMotion.current
    val down = remember { mutableStateOf(false) }
    val scale = androidx.compose.animation.core.animateFloatAsState(
        if (down.value && !reduced) DeskLinkMotion.PRESS_SCALE else 1f,
        if (reduced) tween(0) else spring(dampingRatio = 0.6f, stiffness = 900f), label = "press",
    )
    pointerInput(Unit) {
        awaitEachGesture {
            awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
            down.value = true
            waitForUpOrCancellation(PointerEventPass.Initial)
            down.value = false
        }
    }.graphicsLayer { scaleX = scale.value; scaleY = scale.value }
}
