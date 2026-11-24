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
import androidx.compose.ui.graphics.BlurEffect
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

/** The blur radius of a frosted bar. */
val FrostRadius = 32.dp

/**
 * A frosted bar: what [source] holds behind it is blurred (32 dp, a little more saturated) and washed with the bar tint, with a
 * hairline edge and a soft fade at the top. High contrast: a solid surface. No source: a more opaque tint, no blur.
 */
@Composable
fun Modifier.frosted(source: FrostSource?, shape: Shape, radius: Dp = FrostRadius): Modifier {
    val t = tokens
    val blurLayer = rememberGraphicsLayer()
    var origin by remember { mutableStateOf(Offset.Zero) }
    if (t.isHighContrast) return background(t.surface, shape).border(1.dp, t.hairlineStrong, shape)
    val tint = t.navBar
    return clip(shape)
        .onGloballyPositioned { origin = it.positionInRoot() }
        .drawBehind {
            if (source != null) {
                val pad = radius.toPx() * 1.5f
                val w = (size.width + 2 * pad).toInt()
                val h = (size.height + 2 * pad).toInt()
                val r = radius.toPx()
                blurLayer.renderEffect = BlurEffect(r, r, TileMode.Clamp)
                blurLayer.colorFilter = ColorFilter.colorMatrix(ColorMatrix().apply { setToSaturation(1.4f) })
                blurLayer.record(size = IntSize(w, h)) {
                    translate(source.origin.x - origin.x + pad, source.origin.y - origin.y + pad) { drawLayer(source.layer) }
                }
                translate(-pad, -pad) { drawLayer(blurLayer) }
                drawRect(tint.copy(alpha = 0.72f))
                // Explicit end: the sheen fades out exactly at the half, never leaves a hard edge across the bar.
                drawRect(androidx.compose.ui.graphics.Brush.verticalGradient(listOf(t.glassStrong, t.glassStrong.copy(alpha = 0f)), startY = 0f, endY = size.height * 0.5f), size = size.copy(height = size.height * 0.5f))
            } else {
                drawRect(tint.copy(alpha = 0.97f))
            }
        }
        .border(1.dp, t.hairline, shape)
}
