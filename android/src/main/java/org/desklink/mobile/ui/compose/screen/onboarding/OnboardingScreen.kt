/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.ui.compose.screen.onboarding

import org.desklink.mobile.ui.compose.screenTopPadding
import androidx.annotation.StringRes
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.EnterTransition
import androidx.compose.animation.ExitTransition
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import kotlinx.coroutines.launch
import org.desklink.mobile.ui.compose.Atmosphere
import org.desklink.mobile.ui.compose.components.glass
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Density
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.components.safeContentHorizontal
import org.desklink.mobile.ui.compose.DeskLinkShape
import org.desklink.mobile.ui.compose.DeskLinkMotion
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.SecondaryButton
import org.desklink.mobile.ui.compose.PrimaryButton
import org.desklink.mobile.ui.compose.DeskTextButton
import org.desklink.mobile.ui.compose.components.rememberReducedMotion
import org.desklink.mobile.ui.compose.tokens
import kotlin.math.min

/** What one page of the tour says, and the scene beside it. */
class TourPage(@StringRes val kicker: Int, @StringRes val title: Int, @StringRes val body: Int, val scene: Scene)

/** One idea a page; the desk's tour says the same (both apps' tests pin it). */
val TourPages = listOf(
    TourPage(R.string.ob_tour_screens_kicker, R.string.ob_tour_screens_title, R.string.ob_tour_screens_body, Scene.CONTROL),
    TourPage(R.string.ob_tour_share_kicker, R.string.ob_tour_share_title, R.string.ob_tour_share_body, Scene.SHARE),
    TourPage(R.string.ob_tour_terminals_kicker, R.string.ob_tour_terminals_title, R.string.ob_tour_terminals_body, Scene.TERMINALS),
)

/** The page before the tour's first: the glance. */
const val GLANCE_PAGE = -1

/**
 * The first run: the glance, then the tour, with its own page memory (kept across a rotation). The glance's "Get started" opens
 * the tour; Back from the tour's first page returns to it.
 */
@Composable
fun OnboardingRoute(paired: Boolean, onFinish: () -> Unit, onSkip: () -> Unit) {
    var page by rememberSaveable { mutableIntStateOf(GLANCE_PAGE) }
    if (page == GLANCE_PAGE) GlanceScreen(onStart = { page = 0 }, onSkip = onSkip, onPage = { page = it.coerceIn(GLANCE_PAGE, TourPages.lastIndex) })
    else OnboardingScreen(page, { page = it.coerceIn(GLANCE_PAGE, TourPages.lastIndex) }, paired, onFinish, onSkip)
}

/**
 * The tour: segment bars on top with Skip beside them (tap a bar to jump), a calm scene card, the page's words, and Back / Next
 * under a hairline (Back on the first page returns to the glance). The last page ends with [onFinish] ("Pair with a computer", or
 * Done when replayed on a paired phone). Pages change only when the person asks: there is no timer. [onSkip] leaves the tour from
 * any page but the last. On a tablet the page is one 720 dp column.
 */
@Composable
fun OnboardingScreen(page: Int, onPage: (Int) -> Unit, paired: Boolean, onFinish: () -> Unit, onSkip: () -> Unit) {
    val t = tokens
    val reduced = rememberReducedMotion()
    val last = page == TourPages.lastIndex
    val rtl = LocalLayoutDirection.current == LayoutDirection.Rtl
    // Layers of the scene follow a finger by their own depth, and settle from the side the page came from (parallax).
    val drag = remember { Animatable(0f) }
    val scope = rememberCoroutineScope()
    val density = LocalDensity.current.density
    var previous by remember { mutableIntStateOf(page) }
    LaunchedEffect(page) {
        if (!reduced && page != previous) {
            drag.snapTo((if (page > previous) 1f else -1f) * (if (rtl) -1f else 1f) * 120f * density)
            drag.animateTo(0f, spring(dampingRatio = 0.8f, stiffness = 60f))
        }
        previous = page
    }
    val parallax: () -> Float = { if (reduced) 0f else (drag.value / density / 160f).coerceIn(-1f, 1f) }
    Box(Modifier.fillMaxSize().background(t.bg).safeContentHorizontal(), contentAlignment = Alignment.TopCenter) {
    Atmosphere()
    Column(Modifier.widthIn(max = 1040.dp).fillMaxSize().screenTopPadding().navigationBarsPadding()) {
        // Wide (a tablet, landscape, a big floating window): the stage beside the words; else the stage above them.
        BoxWithConstraints(Modifier.weight(1f).fillMaxWidth()) {
        val wide = maxWidth >= 600.dp
        val availableHeight = maxHeight
        val stage: @Composable (Modifier) -> Unit = { m ->
            val shape = DeskLinkShape.hero
            Box(
                m
                    .clip(shape)
                    .glass(shape)
                    .pointerInput(page, rtl) {
                        var dragged = 0f
                        detectHorizontalDragGestures(
                            onDragStart = { dragged = 0f },
                            onDragEnd = {
                                val forward = if (rtl) dragged > 80f else dragged < -80f
                                val back = if (rtl) dragged < -80f else dragged > 80f
                                if (forward) onPage(page + 1) else if (back) onPage(page - 1)
                                // A page change settles the layers from its own side; otherwise they spring back.
                                if (!forward && !back) scope.launch { drag.animateTo(0f, spring(dampingRatio = 0.7f, stiffness = 300f)) }
                            },
                            onDragCancel = { scope.launch { drag.animateTo(0f, spring(dampingRatio = 0.7f, stiffness = 300f)) } },
                        ) { _, delta -> dragged += delta; scope.launch { drag.snapTo(dragged) } }
                    }
                    .clearAndSetSemantics { },
            ) {
                // A fresh scene per page; the 328 x 350 canvas is scaled to the card.
                AnimatedContent(
                    page,
                    transitionSpec = { if (reduced) EnterTransition.None togetherWith ExitTransition.None else fadeIn(tween(DeskLinkMotion.SLOW)) togetherWith fadeOut(tween(DeskLinkMotion.BASE)) },
                    label = "scene",
                ) { p ->
                    // An illustration, not text to read: it keeps its size when the system font is large (the page's words do not).
                    val density = LocalDensity.current
                    CompositionLocalProvider(LocalDensity provides Density(density.density, fontScale = 1f), LocalParallax provides parallax) {
                        BoxWithConstraints(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                            val s = min(maxWidth.value / SceneWidth, maxHeight.value / SceneHeight).coerceIn(0.5f, 1.4f)
                            OnboardingScene(TourPages[p].scene, reduced, Modifier.graphicsLayer { scaleX = s; scaleY = s })
                        }
                    }
                }
            }
        }
        val words: @Composable (Modifier) -> Unit = { m ->
            val copy = TourPages[page]
            // The words slide in with the page (a short rise and fade); still under "Remove animations".
            AnimatedContent(
                page,
                modifier = m,
                transitionSpec = {
                    // The lines reveal themselves (staggered, below): the container only swaps.
                    if (reduced) EnterTransition.None togetherWith ExitTransition.None
                    else fadeIn(tween(1)) togetherWith fadeOut(tween(DeskLinkMotion.FAST))
                },
                label = "words",
            ) { p ->
                val c = TourPages[p]
                Column(Modifier.fillMaxWidth().padding(start = 8.dp, end = 8.dp, top = 22.dp, bottom = 16.dp).semantics { liveRegion = LiveRegionMode.Polite }) {
                    Text(stringResource(c.kicker), style = DeskLinkType.section, color = t.accentText, modifier = Modifier.reveal(0, after = 120))
                    Text(stringResource(c.title), style = DeskLinkType.screenTitle, color = t.text, modifier = Modifier.reveal(1, after = 120).padding(top = 6.dp).semantics { heading() })
                    Text(stringResource(c.body), modifier = Modifier.reveal(2, after = 120).padding(top = 10.dp), style = org.desklink.mobile.ui.compose.DeskLinkType.lede, color = t.textDim)
                }
            }
        }
        if (wide) {
            Row(Modifier.fillMaxSize().padding(horizontal = 16.dp), horizontalArrangement = Arrangement.spacedBy(24.dp), verticalAlignment = Alignment.CenterVertically) {
                Box(Modifier.weight(1.1f)) { stage(Modifier.fillMaxWidth().heightIn(min = 220.dp).height((availableHeight - 96.dp).coerceIn(220.dp, SceneHeight.dp * 1.2f))) }
                Column(Modifier.weight(1f).verticalScroll(rememberScrollState())) {
                    TourHeader(current = page + 1, onPage = { onPage(it - 1) }, reduced = reduced, onSkip = if (last) null else onSkip, stackSkip = true)
                    words(Modifier)
                }
            }
        } else {
            Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 16.dp)) {
                // Not on the last page: nothing is left to skip.
                TourHeader(current = page + 1, onPage = { onPage(it - 1) }, reduced = reduced, onSkip = if (last) null else onSkip)
                // 40 % of the height on a phone, but at least 160 dp so a short landscape phone still shows the words under it.
                stage(Modifier.fillMaxWidth().height((LocalConfiguration.current.screenHeightDp * 0.40f).coerceIn(160f, SceneHeight.toFloat()).dp))
                words(Modifier)
            }
        }
        }
        Box(Modifier.fillMaxWidth().height(1.dp).background(t.hairline))
        // Side by side; at a large font one under the other (the primary first), where two buttons broke "computer" in the middle.
        val stacked = LocalDensity.current.fontScale > 1.3f
        val back = stringResource(R.string.ob_back)
        val primary: @Composable (Modifier) -> Unit = { m ->
            if (last) {
                PrimaryButton(stringResource(if (paired) R.string.ob_done else R.string.welcome_pair), onFinish, m, icon = if (paired) null else R.drawable.sym_qr_code_scanner)
            } else {
                PrimaryButton(stringResource(R.string.ob_next), { onPage(page + 1) }, m)
            }
        }
        // On the first page too: Back goes to the glance.
        val backButton: @Composable (Modifier) -> Unit = { m -> SecondaryButton(back, { onPage(page - 1) }, m.semantics { contentDescription = back }, tonal = true) }
        val foot = Modifier.fillMaxWidth().padding(start = 16.dp, end = 16.dp, bottom = 12.dp, top = 12.dp)
        if (stacked) {
            Column(foot, verticalArrangement = Arrangement.spacedBy(8.dp)) { primary(Modifier.fillMaxWidth()); backButton(Modifier.fillMaxWidth()) }
        } else {
            Row(foot, horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) { backButton(Modifier); primary(Modifier.weight(1f)) }
        }
    }
    }
}

/** The top row of the tour and of the glance: the segment bars, and Skip beside them while there is something to skip. */
@Composable
internal fun TourHeader(current: Int, onPage: (Int) -> Unit, reduced: Boolean, onSkip: (() -> Unit)?, stackSkip: Boolean = false) {
    val count = TourPages.size + 1
    val pageLabel = stringResource(R.string.ob_page_of, current + 1, count)
    // Skip beside the bars; at a large font it goes under them, so each bar keeps its 48 dp to touch.
    val stacked = stackSkip || LocalDensity.current.fontScale > 1.3f
    val bars: @Composable (Modifier) -> Unit = { m ->
        Row(m.semantics(mergeDescendants = false) { stateDescription = pageLabel }, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            (0 until count).forEach { i -> SegmentBar(i, filled = i <= current, selected = i == current, reduced = reduced, modifier = Modifier.weight(1f).widthIn(min = 48.dp)) { onPage(i) } }
        }
    }
    if (stacked) {
        Column(Modifier.fillMaxWidth()) {
            bars(Modifier.fillMaxWidth())
            if (onSkip != null) Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.CenterEnd) { DeskTextButton(stringResource(R.string.ob_skip), onSkip) }
        }
    } else {
        Row(Modifier.fillMaxWidth().heightIn(min = 48.dp), verticalAlignment = Alignment.CenterVertically) {
            bars(Modifier.weight(1f))
            if (onSkip != null) DeskTextButton(stringResource(R.string.ob_skip), onSkip, Modifier.padding(start = 4.dp))
        }
    }
}

/**
 * One mark of the page indicator: a dot that is a bar while it is the current page (it stretches from a dot to the full slot on a spring and takes the accent) and
 * is dimmer once passed. 4 dp to look at, 48 dp tall to touch. The weight, colour and fill morph together; reduced motion jumps.
 */
@Composable
private fun RowScope.SegmentBar(index: Int, filled: Boolean, selected: Boolean, reduced: Boolean, modifier: Modifier, onClick: () -> Unit) {
    val t = tokens
    val grow by animateFloatAsState(if (selected) 1f else 0.4f, if (reduced) snap() else spring(dampingRatio = 0.7f, stiffness = 300f), label = "grow")
    val fill by animateFloatAsState(if (filled) 1f else 0f, if (reduced) snap() else tween(300), label = "fill")
    val bright by animateFloatAsState(if (selected) 1f else 0.5f, if (reduced) snap() else tween(300), label = "bright")
    val go = stringResource(R.string.ob_go_to_page, index + 1)
    Box(
        modifier.heightIn(min = 48.dp).clickable(role = Role.Button, onClick = onClick).semantics { contentDescription = go; this.selected = selected },
        contentAlignment = Alignment.TopCenter,
    ) {
        Box(Modifier.padding(top = 16.dp).fillMaxWidth(grow).height(4.dp).clip(RoundedCornerShape(2.dp)).background(t.hairlineStrong)) {
            Box(Modifier.fillMaxHeight().fillMaxWidth(fill).graphicsLayer { alpha = bright }.background(t.accent))
        }
    }
}
