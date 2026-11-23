/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.State
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalWindowInfo

/** What the page glow says about the link: blue (calm), amber (connecting), red (can't reach). */
enum class AtmosphereTone { CALM, CONNECTING, UNREACHABLE }

/** How far the page content under the glow has scrolled, in px: the glow is part of the content on a phone and scrolls away with it. */
@Stable
class AtmosphereScroll {
    var px by mutableFloatStateOf(0f)
}

val LocalAtmosphereScroll = compositionLocalOf { AtmosphereScroll() }

/** Reports [state]'s scroll to the page glow behind it. Call once from the screen that scrolls. */
@Composable
fun TrackAtmosphere(state: ScrollState) {
    val a = LocalAtmosphereScroll.current
    LaunchedEffect(state, a) { snapshotFlow { state.value.toFloat() }.collect { a.px = it } }
}

@Composable
fun TrackAtmosphere(state: LazyListState) {
    val a = LocalAtmosphereScroll.current
    LaunchedEffect(state, a) {
        snapshotFlow { if (state.firstVisibleItemIndex == 0) state.firstVisibleItemScrollOffset.toFloat() else 100_000f }.collect { a.px = it }
    }
}

@Composable
fun TrackAtmosphere(state: androidx.compose.foundation.lazy.grid.LazyGridState) {
    val a = LocalAtmosphereScroll.current
    LaunchedEffect(state, a) {
        snapshotFlow { if (state.firstVisibleItemIndex == 0) state.firstVisibleItemScrollOffset.toFloat() else 100_000f }.collect { a.px = it }
    }
}

/** How much of each glow colour's own strength reaches the page: the glow sets the mood and does not dominate (was 1.0, then 0.7: both read as a wash; 0.4 is a faint mood). */
internal const val GLOW_STRENGTH = 0.6f

/** The teal and violet glows sit softly beside the accent one: the page reads as one colour with a hint of depth, not three blobs. */
internal const val GLOW_HINT = 0.3f

/**
 * The page glow: a blue radial from the top left, a teal one on the right, a faint violet at the bottom left, drifting slowly
 * (14 s, only while the window has focus and motion is not reduced). The colour crossfades 300 ms when [tone] changes. Draws
 * nothing in the high-contrast palettes. [scroll] moves it up with the content (phone); leave it 0 for a fixed backdrop (wide).
 */
@Composable
fun Atmosphere(modifier: Modifier = Modifier, tone: AtmosphereTone = AtmosphereTone.CALM, scroll: () -> Float = { 0f }) {
    val t = tokens
    if (t.isHighContrast) return
    val reduced = LocalReducedMotion.current
    val focused = LocalWindowInfo.current.isWindowFocused
    val blue by animateColorAsState(
        when (tone) {
            AtmosphereTone.CALM -> t.glow
            AtmosphereTone.CONNECTING -> t.amber.copy(alpha = if (t.isDark) 0.28f else 0.22f)
            AtmosphereTone.UNREACHABLE -> t.red.copy(alpha = if (t.isDark) 0.26f else 0.20f)
        },
        tween(if (reduced) 0 else DeskLinkMotion.CROSSFADE), label = "glow",
    )
    val drift: State<Float>? = if (focused && !reduced) {
        rememberInfiniteTransition(label = "drift").animateFloat(0f, 1f, infiniteRepeatable(tween(DeskLinkMotion.DRIFT, easing = LinearEasing), RepeatMode.Reverse), label = "d")
    } else {
        null
    }
    val teal = t.glowTeal
    val violet = t.glowViolet
    Canvas(modifier.fillMaxSize()) {
        val w = size.width
        val d = drift?.value ?: 0f
        val dy = -scroll()
        // An eased falloff (no straight line to transparent, which shows as a visible rim) and a longer reach.
        fun glow(tint: Color, cx: Float, cy: Float, r: Float, strength: Float = GLOW_STRENGTH) {
            val c = tint.copy(alpha = tint.alpha * strength)
            drawRect(
                Brush.radialGradient(
                    0f to c, 0.2f to c.copy(alpha = c.alpha * 0.78f), 0.4f to c.copy(alpha = c.alpha * 0.46f),
                    0.6f to c.copy(alpha = c.alpha * 0.21f), 0.8f to c.copy(alpha = c.alpha * 0.06f), 1f to Color.Transparent,
                    center = Offset(cx, cy + dy), radius = r,
                ),
                topLeft = Offset(0f, 0f), size = size,
            )
        }
        val reach = maxOf(w, size.height * 0.62f)
        glow(blue, w * (0.08f + 0.05f * d), w * (0.02f + 0.04f * d), reach * 1.3f)
        glow(teal, w * (1.02f - 0.05f * d), w * (0.62f + 0.03f * d), reach * 1.0f, GLOW_HINT)
        glow(violet, w * (0.0f + 0.04f * d), w * (1.35f - 0.04f * d), reach * 1.05f, GLOW_HINT)
        if (t.isDark) {
            // Depth: a touch of light at the very top and a slight darkening toward the bottom, so the page is a gradient and not flat navy.
            drawRect(Brush.verticalGradient(0f to Color.White.copy(alpha = 0.035f), 0.45f to Color.Transparent))
            drawRect(Brush.verticalGradient(0.6f to Color.Transparent, 1f to Color.Black.copy(alpha = 0.16f)))
        }
    }
}
