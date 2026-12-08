/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.components

import android.os.Build
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.foundation.background
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.asComposeRenderEffect
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.ColorMatrix
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.TileMode
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.layer.GraphicsLayer
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.graphics.rememberGraphicsLayer
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.foundation.border
import org.desklink.mobile.ui.compose.tokens
import org.desklink.mobile.ui.compose.isHighContrast

/**
 * What a frosted bar blurs: the content that scrolls behind it, recorded into a layer. Mark that content with [frostSource] and
 * the bar with [frosted]. [rememberFrostSource] is null below Android 12: the bar is then a more opaque translucent surface.
 */
class FrostSource internal constructor(internal val layer: GraphicsLayer) {
    internal var origin = Offset.Zero
}

@Composable
fun rememberFrostSource(enabled: Boolean = Build.VERSION.SDK_INT >= Build.VERSION_CODES.S): FrostSource? {
    val layer = rememberGraphicsLayer()
    return remember(layer, enabled) { if (enabled) FrostSource(layer) else null }
}

/** Records what this draws (the scrolling page) so a [frosted] bar over it can blur it. */
fun Modifier.frostSource(source: FrostSource?): Modifier = if (source == null) this else
    onGloballyPositioned { source.origin = it.positionInRoot() }.drawWithContent {
        source.layer.record { this@drawWithContent.drawContent() }
        drawLayer(source.layer)
    }

/** How a bar is drawn: [BLUR] real backdrop blur, [SOLID] high contrast, [TRANSLUCENT] no blur but a near-opaque tint. */
enum class FrostMode { BLUR, SOLID, TRANSLUCENT }

fun frostMode(sdk: Int, highContrast: Boolean, hasSource: Boolean): FrostMode = when {
    highContrast -> FrostMode.SOLID
    sdk >= Build.VERSION_CODES.S && hasSource -> FrostMode.BLUR
    else -> FrostMode.TRANSLUCENT
}

/** Blur (edge-clamped) of the already saturated backdrop; null below Android 12. Built once, never per frame. */
private fun frostEffect(radiusPx: Float): androidx.compose.ui.graphics.RenderEffect? {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S) return null
    val sat = android.graphics.ColorMatrix().apply { setSaturation(1.4f) }
    val color = android.graphics.RenderEffect.createColorFilterEffect(android.graphics.ColorMatrixColorFilter(sat))
    val blur = android.graphics.RenderEffect.createBlurEffect(radiusPx, radiusPx, color, android.graphics.Shader.TileMode.CLAMP)
    return blur.asComposeRenderEffect()
}

/** The blur radius of a frosted bar. */
val FrostRadius = 24.dp

/**
 * A frosted bar: what [source] holds behind it is blurred (24 dp, a little more saturated) and washed with the bar tint, with a
 * hairline edge and a soft fade at the top. High contrast: a solid surface. No source: a more opaque tint, no blur.
 */
@Composable
fun Modifier.frosted(source: FrostSource?, shape: Shape, radius: Dp = FrostRadius): Modifier {
    val t = tokens
    val blurLayer = rememberGraphicsLayer()
    val density = androidx.compose.ui.platform.LocalDensity.current
    var origin by remember { mutableStateOf(Offset.Zero) }
    if (t.isHighContrast) return background(t.surface, shape).border(1.dp, t.hairlineStrong, shape)
    val tint = t.navBar
    // One effect, built once per radius: blur chained after the saturation lift. (Setting layer.colorFilter next to renderEffect
    // is not reliable across Compose layer implementations, and rebuilding both every draw allocated per frame.)
    val effect = remember(radius, density) { frostEffect(with(density) { radius.toPx() }) }
    return clip(shape)
        .onGloballyPositioned { origin = it.positionInRoot() }
        .drawBehind {
            if (source != null && effect != null && frostMode(Build.VERSION.SDK_INT, false, true) == FrostMode.BLUR) {
                val pad = radius.toPx() * 1.5f
                val w = (size.width + 2 * pad).toInt()
                val h = (size.height + 2 * pad).toInt()
                if (blurLayer.renderEffect !== effect) blurLayer.renderEffect = effect
                blurLayer.record(size = IntSize(w, h)) {
                    translate(source.origin.x - origin.x + pad, source.origin.y - origin.y + pad) { drawLayer(source.layer) }
                }
                // Opaque page colour first: the recorded page is transparent where it has no background of its own, and the crisp page under the bar would show through the blur.
                drawRect(t.bg)
                translate(-pad, -pad) { drawLayer(blurLayer) }
                // Solid backing: what runs under the bar reads as a colour, never as text, whatever the blur leaves.
                drawRect(t.bg.copy(alpha = 0.7f))
                drawRect(tint.copy(alpha = if (t.isDark) 0.42f else 0.5f))
                // Explicit end: the sheen fades out exactly at the half, never leaves a hard edge across the bar.
                drawRect(androidx.compose.ui.graphics.Brush.verticalGradient(listOf(t.glassStrong, t.glassStrong.copy(alpha = 0f)), startY = 0f, endY = size.height * 0.5f), size = size.copy(height = size.height * 0.5f))
            } else {
                drawRect(t.bg)
                drawRect(tint.copy(alpha = 0.9f))
            }
        }
        .border(1.dp, t.hairline, shape)
}
