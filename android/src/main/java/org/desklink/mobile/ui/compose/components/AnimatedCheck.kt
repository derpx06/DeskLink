/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.components

import kotlinx.coroutines.launch
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathMeasure
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import org.desklink.mobile.ui.compose.DeskLinkMotion
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.LocalReducedMotion
import org.desklink.mobile.ui.compose.tokens

/**
 * A check that draws itself: the disc pops in on a spring and the tick is stroked on over 380 ms, once, when [on] turns true (or the
 * first time it shows already true). Reduced motion: a 90 ms fade. Decorative: whatever shows it says the state in words.
 */
@Composable
fun AnimatedCheck(on: Boolean, modifier: Modifier = Modifier, size: Dp = 18.dp, tint: Color = tokens.mintText, disc: Color = tokens.mint.copy(alpha = 0.18f)) {
    val reduced = LocalReducedMotion.current
    val draw = remember { Animatable(0f) }
    val pop = remember { Animatable(1f) }
    LaunchedEffect(on, reduced) {
        if (!on) {
            draw.snapTo(0f)
        } else if (reduced) {
            draw.animateTo(1f, tween(DeskLinkMotion.REDUCED_FADE))
        } else {
            pop.snapTo(0.7f)
            kotlinx.coroutines.coroutineScope {
                launch { pop.animateTo(1f, spring(dampingRatio = 0.5f, stiffness = 500f)) }
                draw.animateTo(1f, tween(380, delayMillis = 60, easing = FastOutSlowInEasing))
            }
        }
    }
    val path = remember { Path() }
    val measure = remember { PathMeasure() }
    Canvas(modifier.size(size).clearAndSetSemantics { }.graphicsLayer { scaleX = pop.value; scaleY = pop.value; alpha = if (reduced) draw.value else 1f }) {
        val s = this.size.minDimension
        drawCircle(disc.copy(alpha = disc.alpha * (if (reduced) 1f else minOf(1f, draw.value * 4f + 0.0f))), radius = s / 2f)
        path.reset()
        path.moveTo(s * 0.28f, s * 0.52f)
        path.lineTo(s * 0.44f, s * 0.67f)
        path.lineTo(s * 0.73f, s * 0.35f)
        measure.setPath(path, false)
        val out = Path()
        measure.getSegment(0f, measure.length * draw.value, out, true)
        drawPath(out, tint, style = Stroke(width = s * 0.11f, cap = StrokeCap.Round, join = StrokeJoin.Round))
    }
}

/** "Allowed": the check drawing itself beside the word, in the mint of a granted state. */
@Composable
fun AllowedMark(label: String, modifier: Modifier = Modifier) {
    Row(modifier, verticalAlignment = Alignment.CenterVertically) {
        AnimatedCheck(true)
        Spacer(Modifier.width(6.dp))
        Text(label, style = DeskLinkType.label.copy(fontWeight = androidx.compose.ui.text.font.FontWeight.SemiBold), color = tokens.mintText)
    }
}
