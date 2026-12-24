/* SPDX-License-Identifier: GPL-3.0-or-later */
@file:OptIn(androidx.compose.foundation.ExperimentalFoundationApi::class)

package org.desklink.mobile.ui.compose.shell

import android.os.Build
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.fadeOut
import androidx.compose.animation.fadeIn
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.animation.togetherWith
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import org.desklink.mobile.ui.compose.components.frosted
import org.desklink.mobile.ui.compose.components.frostSource
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.TileMode
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.graphics.rememberGraphicsLayer
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInParent
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onLongClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.Atmosphere
import org.desklink.mobile.ui.compose.AtmosphereScroll
import org.desklink.mobile.ui.compose.AtmosphereTone
import org.desklink.mobile.ui.compose.DeskLinkMotion
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.LocalAtmosphereScroll
import org.desklink.mobile.ui.compose.isHighContrast
import org.desklink.mobile.ui.compose.components.AppMark
import org.desklink.mobile.ui.compose.components.CappedFontScale
import org.desklink.mobile.ui.compose.components.Haptic
import org.desklink.mobile.ui.compose.components.rememberDeskHaptics
import org.desklink.mobile.ui.compose.components.rememberReducedMotion
import org.desklink.mobile.ui.compose.model.device.DeviceConnection
import org.desklink.mobile.ui.compose.screenTopPadding
import org.desklink.mobile.ui.compose.tokens

/** Width from which the tabs become a rail on the side and the content a centred column. */
const val WIDE_DP = 600

/** The widest a screen's content gets on a tablet. */
val MaxContentWidth = 840.dp

/** The three list-and-detail tabs (Files, Notes, Terminals) use this much: two panes need more than one column. */
val MaxTwoPaneWidth = 1280.dp

/** The docked bar: 64 dp tall, 20 dp top corners, full width, flush with the bottom edge (the glass also covers the system navigation inset). */
val FloatingBarHeight = 64.dp
val FloatingBarRadius = 20.dp
val FloatingBarMargin = 0.dp

/** What the bar takes from the bottom of the screen (bar and its gap; the system navigation inset is extra). */
val TabBarPillHeight = FloatingBarHeight + FloatingBarMargin
val TabBarHeight = TabBarPillHeight

/** Kept for source compatibility: there is no fade behind the floating bar any more. */
val ScrollFadeHeight = 0.dp

/**
 * How much of the bottom of a tab's page the floating bar covers (the bar, its gap, the system navigation inset); 0 on a tablet.
 * A tab listed in `contentBehindBar` lets its page run under the bar and pads its own scroll content by this.
 */
val LocalFloatingBarInset = compositionLocalOf { 0.dp }

/** Keeps [content] above the floating bar: a page of a tab that runs behind it but does not pad its own scroll content. */
@Composable
fun AboveFloatingBar(content: @Composable () -> Unit) {
    val inset = LocalFloatingBarInset.current
    Box(if (inset > 0.dp) Modifier.padding(bottom = inset).consumeWindowInsets(PaddingValues(bottom = TabBarPillHeight)) else Modifier) {
        CompositionLocalProvider(LocalFloatingBarInset provides 0.dp) { content() }
    }
}

/** The tab changes, as motion: a neighbour slides, a far jump crossfades. Pure, so a test can pin the rule. */
object TabMotion {
    const val CROSSFADE_MS = DeskLinkMotion.BASE
    /** A neighbour slides over this long (Material 3 emphasized easing, [DeskLinkMotion.emphasized]). */
    const val SLIDE_MS = DeskLinkMotion.NAV
    fun slides(from: Int, to: Int) = kotlin.math.abs(from - to) <= 1

    /** How far a page that is [distance] pages from the front (0 = in front, 1 = a whole page away) is faded: 1 in front, 0.5 a page away. */
    fun pageAlpha(distance: Float) = 1f - 0.5f * distance.coerceIn(0f, 1f)

    /** The scale of such a page: 1 in front, 0.94 a page away (the page behind the swipe recedes a little). */
    fun pageScale(distance: Float) = 1f - 0.06f * distance.coerceIn(0f, 1f)
}

/** Which way a screen over the tabs moves: pure, so a test can pin it. */
object RouteMotion {
    /** +1 when [to] was opened over [from] (forward), -1 when [from] was left for the one under it (back), 0 when unrelated (a reset, a swap). */
    fun direction(stack: List<String>, from: String, to: String): Int {
        val a = stack.indexOf(from)
        val b = stack.indexOf(to)
        return when {
            a >= 0 && b > a -> 1
            a < 0 && b >= 0 -> -1
            else -> 0
        }
    }

    /** The move itself for [dir] (as [direction]): in from the side while the old one drifts back, reversed going back, a fade through for 0. */
    fun transform(dir: Int, reduced: Boolean, rtl: Boolean): androidx.compose.animation.ContentTransform {
        val ease = DeskLinkMotion.emphasized
        val ms = DeskLinkMotion.NAV
        return when {
            reduced -> fadeIn(tween(DeskLinkMotion.REDUCED_FADE)) togetherWith fadeOut(tween(0))
            dir == 0 -> fadeIn(tween(ms - 100, delayMillis = 90)) togetherWith fadeOut(tween(90)) // unrelated: fade through
            else -> {
                val s = if (rtl) -dir else dir
                (slideInHorizontally(tween(ms, easing = ease)) { s * it / 8 } + fadeIn(tween(ms, easing = ease))) togetherWith
                    (slideOutHorizontally(tween(ms, easing = ease)) { -s * it / 8 } + fadeOut(tween(ms * 2 / 3, easing = ease)))
            }
        }.apply { targetContentZIndex = if (dir < 0) 0f else 1f }
    }
}

/**
 * A page that replaces another inside a tab (a note over the list, a settings page over the list of pages) moves as a route does:
 * a greater [depth] comes in from the side, a smaller one goes back, the same one fades through. Pages with one [contentKey] swap
 * at once, for content that must never be on screen twice.
 */
@Composable
fun <T> PageSwap(target: T, depth: (T) -> Int, contentKey: (T) -> Any? = { it }, content: @Composable (T) -> Unit) {
    val reduced = rememberReducedMotion()
    val rtl = androidx.compose.ui.platform.LocalLayoutDirection.current == LayoutDirection.Rtl
    androidx.compose.animation.AnimatedContent(
        targetState = target,
        modifier = Modifier.fillMaxSize(),
        transitionSpec = { RouteMotion.transform(depth(targetState).compareTo(depth(initialState)), reduced, rtl) },
        contentKey = contentKey,
        label = "page",
    ) { content(it) }
}

/** The glow's colour for a link state: calm blue, amber while connecting, red when it cannot be reached. */
fun atmosphereTone(link: DeviceConnection) = when (link) {
    DeviceConnection.CONNECTING -> AtmosphereTone.CONNECTING
    DeviceConnection.UNAVAILABLE -> AtmosphereTone.UNREACHABLE
    else -> AtmosphereTone.CALM
}

/** The slot (0-based, left to right on screen) of tab [index] in a row of [count] under [direction]. */
fun visualSlot(index: Int, count: Int, direction: LayoutDirection) = if (direction == LayoutDirection.Rtl) count - 1 - index else index

/**
 * False for a tab that is only peeking in while the pager is swiped (its page is composed, but is not the selected tab yet).
 * A tab that asks something of the person (a fingerprint prompt) waits for true.
 */
val LocalPageSettled = compositionLocalOf { true }

private val TwoPaneTabs = setOf(AppTab.HOME, AppTab.FILES, AppTab.NOTES, AppTab.TERMINALS, AppTab.SETTINGS)

@Suppress("ConfigurationScreenWidthHeight") // the one question asked: tab bar or rail
@Composable
fun isWide(): Boolean = LocalConfiguration.current.screenWidthDp >= WIDE_DP

/**
 * Home · Files · Notes · Terminals · Settings. A floating frosted bar on a phone (a borderless rail on a tablet), swiping between tabs,
 * and a long-press on a tab for its quick action. The page glow ([Atmosphere]) sits behind it all: on a phone it belongs to each page
 * and scrolls away with it; on a wide window it is fixed behind the rail and the page alike.
 *
 * [contentBehindBar]: the tabs whose page runs under the bar (they pad their scroll content by [LocalFloatingBarInset]); every other tab
 * stops above it.
 */
@Composable
fun TabsShell(
    nav: TabNav,
    badges: TabBadges,
    onQuickAction: (QuickAction) -> Unit,
    modifier: Modifier = Modifier,
    wide: Boolean = isWide(),
    contentBehindBar: Set<AppTab> = emptySet(),
    blurBar: Boolean = Build.VERSION.SDK_INT >= Build.VERSION_CODES.S,
    /** False while something under the pager needs horizontal drags (the note editor): no tab change by swiping then. */
    swipeEnabled: Boolean = true,
    content: @Composable (AppTab) -> Unit,
) {
    val tabs = AppTab.entries
    val pager = rememberPagerState(initialPage = nav.selected.ordinal) { tabs.size }
    val reduced = rememberReducedMotion()
    val haptics = rememberDeskHaptics()
    val t = tokens
    val tone = atmosphereTone(badges.link)
    // A jump of more than one tab crossfades instead of sliding through every tab in between (which would build them all).
    val fade = remember { Animatable(1f) }
    // Tapping a tab scrolls the pager; swiping the pager selects the tab.
    LaunchedEffect(nav.selected) {
        val target = nav.selected.ordinal
        if (!wide && pager.currentPage != target && !pager.isScrollInProgress) {
            when {
                reduced -> pager.scrollToPage(target)
                TabMotion.slides(pager.currentPage, target) -> pager.animateScrollToPage(target, animationSpec = tween(TabMotion.SLIDE_MS, easing = DeskLinkMotion.emphasized))
                else -> {
                    // Out, swap, in: the old page does not vanish in one frame.
                    fade.animateTo(0f, tween(DeskLinkMotion.FAST * 3 / 4))
                    pager.scrollToPage(target)
                    fade.animateTo(1f, tween(TabMotion.CROSSFADE_MS, easing = DeskLinkMotion.emphasized))
                }
            }
        }
        // A jump cut short by another tap left the pages part faded: whichever way this one went, they come back.
        if (fade.value < 1f) fade.animateTo(1f, tween(DeskLinkMotion.FAST))
    }
    // The pager is only on screen on a phone. Coming back to it (a rotation) it first goes to the selected tab, then follows swipes again.
    LaunchedEffect(pager, wide) {
        if (wide) return@LaunchedEffect
        if (pager.currentPage != nav.selected.ordinal) pager.scrollToPage(nav.selected.ordinal)
        snapshotFlow { pager.settledPage }.collect { nav.select(tabs[it]) }
    }
    // One holder for both layouts: a page's remembered state goes in when it leaves and comes out when it returns, across the bar <-> rail flip.
    val holder = androidx.compose.runtime.saveable.rememberSaveableStateHolder()
    val onSelect: (AppTab) -> Unit = { tab -> if (tab != nav.selected) haptics.perform(Haptic.TICK); nav.select(tab) }
    val onQuick: (QuickAction) -> Unit = { action -> haptics.perform(Haptic.LONG_PRESS); onQuickAction(action) }
    val navInset = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()
    val barInset = if (wide) 0.dp else TabBarPillHeight + navInset
    val source = org.desklink.mobile.ui.compose.components.rememberFrostSource(blurBar)
    val backdrop = org.desklink.mobile.ui.compose.components.rememberFrostSource()

    // One call site for a page, whatever the layout: a pager page on a phone, the one selected tab on a wide window.
    val page: @Composable (AppTab, Modifier) -> Unit = { tab, layer ->
        holder.SaveableStateProvider(tab.key) {
            val scroll = remember { AtmosphereScroll() }
            val glow = org.desklink.mobile.ui.compose.components.rememberFrostSource()
            Box(layer.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
                // On a phone the glow is part of the page (it scrolls away with it); on a wide window it is fixed behind everything.
                if (!wide) Atmosphere(Modifier.frostSource(glow), tone = tone, scroll = { scroll.px })
                val behind = !wide && tab in contentBehindBar
                Box(
                    Modifier.widthIn(max = if (tab in TwoPaneTabs) MaxTwoPaneWidth else MaxContentWidth).fillMaxSize()
                        // The bar is taken off the keyboard's inset too, so a screen above it pads for the keyboard alone (imePadding).
                        .consumeWindowInsets(WindowInsets.navigationBars)
                        .then(if (wide || behind) Modifier else Modifier.padding(bottom = barInset).consumeWindowInsets(PaddingValues(bottom = TabBarPillHeight))),
                ) {
                    CompositionLocalProvider(
                        LocalPageSettled provides (nav.selected == tab),
                        LocalAtmosphereScroll provides scroll,
                        org.desklink.mobile.ui.compose.components.LocalPageGlow provides if (wide) backdrop else glow,
                        LocalFloatingBarInset provides (if (behind) barInset else 0.dp),
                    ) { content(tab) }
                }
            }
        }
    }
    val pages: @Composable (Modifier) -> Unit = { mod ->
        if (wide) {
            // No pager and no swiping on a rail: the tab is chosen on the rail, the page fades through.
            androidx.compose.animation.AnimatedContent(
                targetState = nav.selected,
                modifier = mod,
                transitionSpec = {
                    val ms = if (reduced) 0 else TabMotion.CROSSFADE_MS
                    androidx.compose.animation.fadeIn(tween(ms, delayMillis = ms / 3, easing = DeskLinkMotion.emphasized)) togetherWith
                        androidx.compose.animation.fadeOut(tween(ms / 3))
                },
                label = "tab",
            ) { tab -> page(tab, Modifier) }
        } else {
            HorizontalPager(
                state = pager,
                modifier = mod,
                userScrollEnabled = swipeEnabled,
                // One page each side stays composed: the page about to come in is built before the slide starts, not in its first frame.
                beyondViewportPageCount = 1,
                key = { tabs[it].key },
            ) { index ->
                page(
                    tabs[index],
                    Modifier.graphicsLayer {
                        // Read here, in the draw phase: a swipe moves the offset every frame without recomposing the page.
                        val distance = if (reduced) 0f else kotlin.math.abs(pager.currentPage - index + pager.currentPageOffsetFraction)
                        alpha = fade.value * TabMotion.pageAlpha(distance)
                        TabMotion.pageScale(distance).let { scaleX = it; scaleY = it }
                    },
                )
            }
        }
    }
    // One tree for both layouts, so the page host keeps its place when a rotation flips the bar to a rail.
    Box(modifier.fillMaxSize().background(t.bg)) {
        if (wide) Atmosphere(Modifier.frostSource(backdrop), tone = tone)
        Row(Modifier.fillMaxSize()) {
            if (wide) CappedFontScale(1.2f) { Rail(nav.selected, badges, onSelect, onQuick) }
            androidx.compose.runtime.CompositionLocalProvider(org.desklink.mobile.ui.compose.screen.tabs.LocalTitleMark provides !wide) {
                pages(Modifier.weight(1f).fillMaxHeight().then(if (wide) Modifier else Modifier.frostSource(source)))
            }
        }
        if (!wide) FloatingBar(nav.selected, badges, onSelect, onQuick, source, Modifier.align(Alignment.BottomCenter))
    }
}

/** The pill behind the current icon: a soft accent gradient (solid container with an edge in high contrast). */
@Composable
private fun PillShape(modifier: Modifier) {
    val t = tokens
    val shape = RoundedCornerShape(16.dp)
    if (t.isHighContrast) {
        Box(modifier.background(t.accentContainer, shape).border(1.dp, t.hairlineStrong, shape))
    } else {
        Box(modifier.background(Brush.linearGradient(listOf(t.accent.copy(alpha = if (t.isDark) 0.36f else 0.26f), t.accent.copy(alpha = if (t.isDark) 0.2f else 0.14f))), shape))
    }
}

private val PillWidth = 60.dp
private val PillHeight = 32.dp
private val BarTopPad = 8.dp

/**
 * The docked frosted bar: all five tabs labelled, the current one on a pill that slides with a spring. On Android 12+ what is
 * behind it (the page, from [backdrop]) is blurred through a RenderEffect; below that it is a translucent surface.
 */
@Composable
private fun FloatingBar(
    selected: AppTab,
    badges: TabBadges,
    onSelect: (AppTab) -> Unit,
    onQuick: (QuickAction) -> Unit,
    source: org.desklink.mobile.ui.compose.components.FrostSource?,
    modifier: Modifier,
) {
    val t = tokens
    val tabs = AppTab.entries
    val shape = RoundedCornerShape(topStart = FloatingBarRadius, topEnd = FloatingBarRadius)
    val navInset = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()
    val reduced = rememberReducedMotion()
    val direction = LocalLayoutDirection.current
    val density = LocalDensity.current
    // Docked: the glass runs to the screen's bottom edge (under the gesture area); the tabs sit above that inset.
    BoxWithConstraints(modifier.fillMaxWidth().height(FloatingBarHeight + navInset).frosted(source, shape)) {
        val barWidth = minOf(maxWidth, 560.dp)
        val slot = barWidth / tabs.size
        val slotPx = with(density) { slot.toPx() }
        val pillPx = with(density) { PillWidth.toPx() }
        val target = visualSlot(selected.ordinal, tabs.size, direction) * slotPx + (slotPx - pillPx) / 2
        val x = remember { Animatable(target) }
        LaunchedEffect(target, reduced) {
            if (reduced) x.snapTo(target) else x.animateTo(target, DeskLinkMotion.pill())
        }
        Box(Modifier.align(Alignment.TopCenter).width(barWidth).height(FloatingBarHeight)) {
            PillShape(Modifier.padding(top = BarTopPad).size(PillWidth, PillHeight).graphicsLayer { translationX = x.value })
            Row(Modifier.fillMaxSize().selectableGroup(), verticalAlignment = Alignment.Top) {
                CappedFontScale(if (slot < 72.dp) 1f else 1.2f) {
                    tabs.forEach { tab ->
                        TabItem(
                            tab, tab == selected, badges, Modifier.width(slot).fillMaxHeight(), vertical = false,
                            onClick = { onSelect(tab) }, onLongClick = tab.quickAction()?.let { a -> { onQuick(a) } },
                        )
                    }
                }
            }
        }
    }
}

/** The borderless rail of a wide window: the app mark on top, four tabs, Settings pinned at the bottom, the same sliding pill. */
@Composable
private fun Rail(selected: AppTab, badges: TabBadges, onSelect: (AppTab) -> Unit, onQuick: (QuickAction) -> Unit) {
    val tabs = AppTab.entries
    val reduced = rememberReducedMotion()
    val tops = remember { mutableStateMapOf<AppTab, Float>() }
    val y = remember { Animatable(0f) }
    var placed by remember { mutableStateOf(false) }
    val target = tops[selected]
    val lift = with(LocalDensity.current) { 6.dp.toPx() }
    LaunchedEffect(target, reduced) {
        if (target != null) {
            if (reduced || !placed) y.snapTo(target + lift) else y.animateTo(target + lift, DeskLinkMotion.pill())
            placed = true
        }
    }
    BoxWithConstraints(Modifier.width(88.dp).fillMaxHeight().screenTopPadding().navigationBarsPadding().padding(bottom = 12.dp)) {
        // Room for the mark, four tabs and Settings pinned below; a phone turned sideways has less, and then the rail scrolls.
        val roomy = maxHeight >= 440.dp
        val body: @Composable () -> Unit = {
            Box(if (roomy) Modifier.fillMaxSize() else Modifier.fillMaxWidth()) {
                PillShape(Modifier.align(Alignment.TopCenter).size(PillWidth, PillHeight).graphicsLayer { translationY = y.value; alpha = if (placed) 1f else 0f })
                Column(if (roomy) Modifier.fillMaxSize().selectableGroup() else Modifier.fillMaxWidth().selectableGroup(), horizontalAlignment = Alignment.CenterHorizontally) {
                    if (roomy) AppMark(size = 44.dp, modifier = Modifier.padding(bottom = 16.dp))
                    tabs.filter { it != AppTab.SETTINGS }.forEach { tab ->
                        TabItem(tab, tab == selected, badges, Modifier.onGloballyPositioned { tops[tab] = it.positionInParent().y }, vertical = true, onClick = { onSelect(tab) }, onLongClick = tab.quickAction()?.let { a -> { onQuick(a) } })
                    }
                    if (roomy) Spacer(Modifier.weight(1f))
                    TabItem(AppTab.SETTINGS, selected == AppTab.SETTINGS, badges, Modifier.onGloballyPositioned { tops[AppTab.SETTINGS] = it.positionInParent().y }, vertical = true, onClick = { onSelect(AppTab.SETTINGS) }, onLongClick = null)
                }
            }
        }
        if (roomy) body() else Box(Modifier.fillMaxSize().verticalScroll(rememberScrollState())) { body() }
    }
}

@Composable
private fun TabItem(
    tab: AppTab,
    selected: Boolean,
    badges: TabBadges,
    modifier: Modifier,
    vertical: Boolean,
    onClick: () -> Unit,
    onLongClick: (() -> Unit)?,
) {
    val t = tokens
    val label = stringResource(tab.label)
    val state = tabState(tab, badges)
    val quick = tab.quickAction()?.let { quickLabel(it) }
    val description = if (state != null) "$label, $state" else label
    val reduced = rememberReducedMotion()
    val ms = if (reduced) 0 else DeskLinkMotion.BASE
    val iconColor by animateColorAsState(if (selected) (if (t.isHighContrast) t.onAccentContainer else t.accentText) else t.textDim, tween(ms), label = "tab-icon")
    val textColor by animateColorAsState(if (selected) t.text else t.textDim, tween(ms), label = "tab-label")
    Box(
        modifier
            .heightIn(min = 48.dp)
            .clip(RoundedCornerShape(24.dp))
            .combinedClickable(onClick = onClick, onLongClick = onLongClick, onLongClickLabel = quick)
            .semantics(mergeDescendants = true) {
                role = Role.Tab
                this.selected = selected
                contentDescription = description
                if (onLongClick != null && quick != null) onLongClick(label = quick) { onLongClick(); true }
            },
        contentAlignment = if (vertical) Alignment.Center else Alignment.TopCenter,
    ) {
        Column(
            Modifier.padding(top = if (vertical) 6.dp else BarTopPad, bottom = if (vertical) 6.dp else 0.dp).then(if (vertical) Modifier.width(88.dp) else Modifier),
            horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(2.dp),
        ) {
            Box(Modifier.height(PillHeight).width(PillWidth), contentAlignment = Alignment.Center) {
                Icon(painterResource(tab.icon), contentDescription = null, tint = iconColor, modifier = Modifier.size(24.dp))
                TabBadge(tab, badges)
            }
            // One weight for both states: a bold selected word is wider than the slot it was measured in. Labels are always shown.
            Text(label, style = DeskLinkType.micro, color = textColor, maxLines = 1, softWrap = false, textAlign = TextAlign.Center)
        }
    }
}

@Composable
private fun BoxScope.TabBadge(tab: AppTab, badges: TabBadges) {
    val t = tokens
    when (tab) {
        AppTab.HOME -> Dot(linkColor(badges.link), Modifier.align(Alignment.TopEnd).padding(top = 2.dp, end = 10.dp))
        AppTab.TERMINALS -> if (badges.terminalsAttention) Dot(t.coral, Modifier.align(Alignment.TopEnd).padding(top = 2.dp, end = 10.dp))
        AppTab.SETTINGS -> if (badges.settingsAttention) Dot(t.amber, Modifier.align(Alignment.TopEnd).padding(top = 2.dp, end = 10.dp))
        AppTab.FILES -> if (badges.filesBusy || badges.filesProgress != null) ProgressRing(badges.filesProgress, t.accent, t.hairlineStrong)
        AppTab.NOTES -> Unit
    }
}

@Composable
private fun linkColor(link: DeviceConnection): Color {
    val t = tokens
    return when (link) {
        DeviceConnection.LOCAL, DeviceConnection.AWAY, DeviceConnection.CONNECTED -> t.mint
        DeviceConnection.CONNECTING -> t.accent
        DeviceConnection.UNAVAILABLE -> t.amber
        DeviceConnection.OFFLINE -> t.textFaint
    }
}

@Composable
private fun Dot(color: Color, modifier: Modifier = Modifier, size: Dp = 9.dp) {
    Box(modifier.size(size).background(tokens.navBar, CircleShape).padding(1.5.dp).background(color, CircleShape))
}

/** The Files icon's ring: a determinate arc when the size is known, a turning arc when it is not. */
@Composable
private fun ProgressRing(progress: Float?, color: Color, track: Color) {
    val reduced = rememberReducedMotion()
    val turn = if (progress == null && !reduced) {
        rememberInfiniteTransition(label = "files-ring").animateFloat(0f, 360f, infiniteRepeatable(tween(1100, easing = LinearEasing), RepeatMode.Restart), label = "turn").value
    } else {
        0f
    }
    Canvas(Modifier.size(34.dp)) {
        val stroke = Stroke(width = 2.5.dp.toPx(), cap = StrokeCap.Round)
        val inset = stroke.width / 2
        val arcSize = Size(size.width - stroke.width, size.height - stroke.width)
        drawArc(track, 0f, 360f, false, Offset(inset, inset), arcSize, style = stroke)
        val sweep = progress?.let { (it.coerceIn(0f, 1f) * 360f).coerceAtLeast(8f) } ?: 100f
        drawArc(color, -90f + turn, sweep, false, Offset(inset, inset), arcSize, style = stroke)
    }
}

@Composable
private fun tabState(tab: AppTab, badges: TabBadges): String? = when (tab) {
    AppTab.HOME -> stringResource(
        when (badges.link) {
            DeviceConnection.LOCAL, DeviceConnection.AWAY, DeviceConnection.CONNECTED -> R.string.connection_connected
            DeviceConnection.CONNECTING -> R.string.connection_connecting
            DeviceConnection.UNAVAILABLE -> R.string.connection_unavailable
            DeviceConnection.OFFLINE -> R.string.connection_offline
        },
    )
    AppTab.FILES -> when {
        badges.filesProgress != null -> stringResource(R.string.tab_files_syncing_percent, (badges.filesProgress * 100).toInt())
        badges.filesBusy -> stringResource(R.string.tab_files_syncing)
        else -> null
    }
    AppTab.TERMINALS -> stringResource(R.string.tab_terminals_attention).takeIf { badges.terminalsAttention }
    AppTab.SETTINGS -> (if (badges.settingsNeeds.isNotBlank()) stringResource(R.string.tab_settings_attention_named, badges.settingsNeeds) else stringResource(R.string.tab_settings_attention)).takeIf { badges.settingsAttention }
    AppTab.NOTES -> null
}

@Composable
fun quickLabel(action: QuickAction): String = stringResource(
    when (action) {
        QuickAction.SWITCH_COMPUTER -> R.string.tab_quick_switch
        QuickAction.SEND_FILES -> R.string.tab_quick_send_files
        QuickAction.NEW_NOTE -> R.string.tab_quick_new_note
        QuickAction.NEW_TERMINAL -> R.string.tab_quick_new_terminal
    },
)
