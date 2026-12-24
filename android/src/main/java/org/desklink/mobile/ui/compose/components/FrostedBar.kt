/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.components

import android.os.Build
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.gestures.BringIntoViewSpec
import androidx.compose.foundation.gestures.LocalBringIntoViewSpec
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.RectangleShape
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.SubcomposeLayout
import org.desklink.mobile.ui.compose.AtmosphereScroll
import org.desklink.mobile.ui.compose.LocalAtmosphereScroll
import org.desklink.mobile.ui.compose.screenTopPadding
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
import androidx.compose.ui.geometry.toRect
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Paint
import androidx.compose.ui.graphics.asComposeRenderEffect
import androidx.compose.ui.graphics.Shape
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

/** The page's glow, recorded where it is drawn: a [FrostedTop] lays it over itself, so the bar has the page's own ground and no visible box. */
val LocalPageGlow = androidx.compose.runtime.compositionLocalOf<FrostSource?> { null }

/** How a bar is drawn: [BLUR] real backdrop blur, [SOLID] high contrast, [TRANSLUCENT] no blur but a near-opaque tint. */
enum class FrostMode { BLUR, SOLID, TRANSLUCENT }

fun frostMode(sdk: Int, highContrast: Boolean, hasSource: Boolean): FrostMode = when {
    highContrast -> FrostMode.SOLID
    sdk >= Build.VERSION_CODES.S && hasSource -> FrostMode.BLUR
    else -> FrostMode.TRANSLUCENT
}

/** Blur (edge-clamped) of the backdrop; null below Android 12. Built once, never per frame. */
private fun frostEffect(radiusPx: Float): androidx.compose.ui.graphics.RenderEffect? {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S) return null
    // A plain blur: no saturation lift (the owner asked for a simple blur, not glass).
    return android.graphics.RenderEffect.createBlurEffect(radiusPx, radiusPx, android.graphics.Shader.TileMode.CLAMP).asComposeRenderEffect()
}

/** The blur radius of a frosted bar. */
val FrostRadius = 24.dp

/** How far a [FrostedTop] reaches below its header, fading out. */
internal val SoftEdge = 14.dp

/**
 * A plainly blurred bar: what [source] holds behind it is blurred (24 dp) under one flat, see-through [tint]. No sheen, no edge. High contrast: a solid surface.
 * No source: a more opaque tint, no blur. Nothing more opaque belongs over the blur: a 70 % backing once hid it (the owner wants to see it).
 * [shown] (0..1, read while drawing) fades the whole bar in. [glow] is drawn last, over the tint. [soft]: the bar's lowest part
 * fades out over this height, so it melts into the page instead of cutting it off.
 */
@Composable
fun Modifier.frosted(source: FrostSource?, shape: Shape, radius: Dp = FrostRadius, tint: Color = tokens.navBar, glow: FrostSource? = null, soft: Dp = 0.dp, shown: () -> Float = { 1f }): Modifier {
    val t = tokens
    val blurLayer = rememberGraphicsLayer()
    val glowLayer = rememberGraphicsLayer()
    val density = androidx.compose.ui.platform.LocalDensity.current
    var origin by remember { mutableStateOf(Offset.Zero) }
    if (t.isHighContrast) return background(t.surface, shape).border(1.dp, t.hairlineStrong, shape)
    // One effect, built once per radius: rebuilding it every draw allocated per frame.
    val effect = remember(radius, density) { frostEffect(with(density) { radius.toPx() }) }
    return clip(shape)
        .onGloballyPositioned { origin = it.positionInRoot() }
        .drawBehind {
            val a = shown()
            if (a <= 0f) return@drawBehind
            val fade = soft.toPx()
            // Its own layer, so that the fade takes from the bar and never from the page under it.
            if (fade > 0f) drawContext.canvas.saveLayer(size.toRect(), Paint())
            if (source != null && effect != null && frostMode(Build.VERSION.SDK_INT, false, true) == FrostMode.BLUR) {
                val pad = radius.toPx() * 1.5f
                val w = (size.width + 2 * pad).toInt()
                val h = (size.height + 2 * pad).toInt()
                if (blurLayer.renderEffect !== effect) blurLayer.renderEffect = effect
                blurLayer.record(size = IntSize(w, h)) {
                    translate(source.origin.x - origin.x + pad, source.origin.y - origin.y + pad) { drawLayer(source.layer) }
                }
                // Opaque page colour first: the recorded page is transparent where it has no background of its own, and the crisp page under the bar would show through the blur.
                drawRect(t.bg, alpha = a)
                blurLayer.alpha = a
                translate(-pad, -pad) { drawLayer(blurLayer) }
                drawRect(tint, alpha = a * if (t.isDark) 0.42f else 0.5f)
            } else {
                drawRect(t.bg, alpha = a)
                drawRect(tint, alpha = a * 0.9f)
            }
            // The glow it covered, given back as far as it is covered (in its own layer: the page draws the recorded one too).
            if (glow != null) {
                glowLayer.record { translate(glow.origin.x - origin.x, glow.origin.y - origin.y) { drawLayer(glow.layer) } }
                glowLayer.alpha = a
                drawLayer(glowLayer)
            }
            if (fade > 0f) {
                drawRect(Brush.verticalGradient(listOf(Color.Black, Color.Transparent), startY = size.height - fade, endY = size.height), blendMode = BlendMode.DstIn)
                drawContext.canvas.restore()
            }
        }
}

/**
 * Moving through a page with a keyboard brings the focused row out from under the floating bars, not only onto the screen.
 * Only for the page's own scroll, known by its height: a row of chips inside it scrolls sideways and has no bars.
 */
@OptIn(ExperimentalFoundationApi::class)
internal class ClearOfBars(private val top: Float, private val bottom: Float, private val page: Float) : BringIntoViewSpec {
    override fun calculateScrollDistance(offset: Float, size: Float, containerSize: Float): Float =
        if (containerSize != page) super.calculateScrollDistance(offset, size, containerSize)
        else super.calculateScrollDistance(offset - top, size, containerSize - top - bottom)
}

/**
 * A page that scrolls under a blurred top: the clock's strip, and [header] below it when the page has a title or controls that stay put.
 * [content] fills the page and pads its own top by the height it is given. Clear at the top of the page, blurred once something is under it.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun FrostedTop(modifier: Modifier = Modifier, header: @Composable () -> Unit = {}, content: @Composable (top: Dp) -> Unit) {
    val t = tokens
    val source = rememberFrostSource()
    // Its own scroll, passed on to the page's glow: beside a second pane the glow follows whichever scrolled last.
    val page = LocalAtmosphereScroll.current
    val scroll = remember { AtmosphereScroll() }
    val inset = org.desklink.mobile.ui.compose.shell.LocalFloatingBarInset.current
    LaunchedEffect(page) { snapshotFlow { scroll.px }.collect { page.px = it } }
    SubcomposeLayout(modifier.fillMaxSize()) { c ->
        val bar = subcompose("top") {
            val look = if (t.isHighContrast) Modifier.padding(bottom = SoftEdge).background(t.bg) else Modifier.frosted(source, RectangleShape, tint = t.bg, glow = LocalPageGlow.current, soft = SoftEdge) { (scroll.px / 40f).coerceIn(0f, 1f) }.padding(bottom = SoftEdge)
            // The empty pointer input keeps a tap between the controls from reaching the row that is under them.
            Box(Modifier.fillMaxWidth().then(look).pointerInput(Unit) {}.screenTopPadding()) { header() }
        }.map { it.measure(c.copy(minHeight = 0)) }
        val top = bar.maxOf { it.height }.toDp() - SoftEdge
        val body = subcompose("page") {
            val keep = remember(top, inset, c.maxHeight) { ClearOfBars(top.toPx(), inset.toPx(), c.maxHeight.toFloat()) }
            CompositionLocalProvider(LocalAtmosphereScroll provides scroll, LocalBringIntoViewSpec provides keep) { Box(Modifier.fillMaxSize().frostSource(source)) { content(top) } }
        }.map { it.measure(c) }
        layout(c.maxWidth, c.maxHeight) {
            body.forEach { it.place(0, 0) }
            bar.forEach { it.place(0, 0) }
        }
    }
}
