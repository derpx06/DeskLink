/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.ui.compose.screen.onboarding

import androidx.activity.compose.BackHandler
import androidx.compose.animation.Crossfade
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.PagerState
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.semantics.contentDescription
import kotlinx.coroutines.launch
import org.desklink.mobile.ui.compose.IconHues
import org.desklink.mobile.ui.compose.components.GroupRow
import org.desklink.mobile.ui.compose.components.rememberReducedMotion
import org.desklink.mobile.ui.compose.screen.settings.SettingsGroup
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.BoxWithConstraintsScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.Atmosphere
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.DeskTextButton
import org.desklink.mobile.ui.compose.MonoFamily
import org.desklink.mobile.ui.compose.PrimaryButton
import org.desklink.mobile.ui.compose.components.DeskBottomSheet
import org.desklink.mobile.ui.compose.components.StepRow
import org.desklink.mobile.ui.compose.components.safeContentHorizontal
import org.desklink.mobile.ui.compose.screen.pairing.InstallLinkContent
import org.desklink.mobile.ui.compose.screenTopPadding
import org.desklink.mobile.ui.compose.tokens

/** The welcome's words. The kicker, title, steps and privacy line are the desk's glance words too (both apps' tests pin them). */
object Welcome {
    const val PAGES = 3
    val steps = listOf(R.string.ob_glance_step_install, R.string.ob_glance_step_pair, R.string.ob_glance_step_done)
}

/**
 * The first run is three short pages: what DeskLink is, what it does, how to start. The last ends in "Pair with a computer" ([onPair]).
 * [onSkip] ("Explore first", pinned top right on every page) leaves for Home. Replayed on a paired phone ([paired]) the last button is
 * Done and there is nothing to skip.
 * Nothing is asked here: notifications are asked as pairing starts, the camera on the scan screen, the rest when a feature is used.
 */
@Composable
fun OnboardingRoute(paired: Boolean, onPair: () -> Unit, onSkip: () -> Unit) {
    var installSheet by rememberSaveable { mutableStateOf(false) }
    OnboardingScreen(paired, onPair, onSkip, onInstall = { installSheet = true })
    if (installSheet) DeskBottomSheet(onDismiss = { installSheet = false }) { InstallLinkContent() }
}

/** The welcome's pages, laid out for the window: the picture beside the words when the window is wider than tall, else above them. */
@Composable
fun OnboardingScreen(paired: Boolean, onPair: () -> Unit, onSkip: () -> Unit, onInstall: () -> Unit = {}, startPage: Int = 0) {
    val pager = rememberPagerState(startPage) { Welcome.PAGES }
    val scope = rememberCoroutineScope()
    val reduced = rememberReducedMotion()
    fun turnTo(page: Int) { scope.launch { if (reduced) pager.scrollToPage(page) else pager.animateScrollToPage(page) } }
    BackHandler(pager.currentPage > 0) { turnTo(pager.currentPage - 1) }
    OnboardingFrame(onSkip = if (paired) null else onSkip, skipLabel = stringResource(R.string.ob_explore_first)) {
        val wide = maxWidth >= 600.dp && maxWidth >= maxHeight
        val foot: @Composable () -> Unit = { WelcomeFoot(pager, paired, onNext = { turnTo(pager.settledPage + 1) }, onPair) }
        val install = onInstall.takeIf { !paired }
        if (wide) {
            // Two panes that fill the window: the picture takes the height, the words keep a readable 360-560 dp column.
            val column = (maxWidth * 0.42f).coerceIn(360.dp, 560.dp)
            val headline = if (maxHeight < 480.dp) 36.sp else 52.sp
            Row(Modifier.fillMaxSize().padding(start = 24.dp, end = 24.dp, bottom = 16.dp), horizontalArrangement = Arrangement.spacedBy(40.dp)) {
                Crossfade(pager.targetPage == Welcome.PAGES - 1, Modifier.weight(1f).fillMaxHeight(), animationSpec = tween(if (reduced) 0 else 280), label = "scene") { last ->
                    SceneStage(Modifier.fillMaxSize(), maxScale = 2f, pairing = last)
                }
                Column(Modifier.width(column).fillMaxHeight()) {
                    HorizontalPager(pager, Modifier.weight(1f).fillMaxWidth()) { page ->
                        BoxWithConstraints(Modifier.fillMaxSize()) {
                            val room = maxHeight
                            Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).heightIn(min = room), verticalArrangement = Arrangement.Center) {
                                WelcomePage(page, headline, install)
                            }
                        }
                    }
                    foot()
                }
            }
        } else {
            // One column: a page's picture takes half the room (40 % on a short window or at a large font, 180 dp at least), its words follow and
            // scroll; the page without a picture sits in the middle. The dots and the button stay at the foot.
            val roomy = androidx.compose.ui.platform.LocalDensity.current.fontScale < 1.3f
            Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally) {
                HorizontalPager(pager, Modifier.weight(1f).fillMaxWidth()) { page ->
                    BoxWithConstraints(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
                        val viewport = maxHeight
                        Column(Modifier.widthIn(max = 640.dp).fillMaxSize().verticalScroll(rememberScrollState()).heightIn(min = viewport).padding(horizontal = 24.dp), verticalArrangement = if (page == 1) Arrangement.Center else Arrangement.Top) {
                            if (page != 1) SceneStage(Modifier.fillMaxWidth().height((viewport * if (roomy && viewport > 560.dp) 0.5f else 0.4f).coerceIn(180.dp, 560.dp)), maxScale = 1.8f, pairing = page == Welcome.PAGES - 1)
                            WelcomePage(page, 36.sp, install, Modifier.padding(top = if (page == 1) 8.dp else 24.dp, bottom = 16.dp))
                        }
                    }
                }
                Column(Modifier.widthIn(max = 640.dp).fillMaxWidth().padding(start = 24.dp, end = 24.dp, bottom = 12.dp)) { foot() }
            }
        }
    }
}

/** One page's words: a small line, the headline, then what the page is about. */
@Composable
private fun WelcomePage(page: Int, headline: androidx.compose.ui.unit.TextUnit, onInstall: (() -> Unit)?, modifier: Modifier = Modifier) {
    val t = tokens
    val (kicker, title) = when (page) {
        0 -> R.string.ob_glance_kicker to R.string.ob_glance_title
        1 -> R.string.ob_welcome_can to R.string.ob_welcome_can_title
        else -> R.string.ob_welcome_start to R.string.ob_glance_steps
    }
    Column(modifier.fillMaxWidth()) {
        Text(stringResource(kicker), style = DeskLinkType.section, color = t.accentText)
        SerifHeadline(stringResource(title), "", size = headline, modifier = Modifier.padding(top = 8.dp))
        when (page) {
            0 -> {
                Text(stringResource(R.string.ob_welcome_body), style = DeskLinkType.lede, color = t.textDim, modifier = Modifier.padding(top = 12.dp))
                Row(Modifier.padding(top = 24.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    Icon(painterResource(R.drawable.sym_encrypted), contentDescription = null, tint = t.textDim, modifier = Modifier.size(18.dp))
                    Text(stringResource(R.string.ob_glance_private), style = DeskLinkType.meta, color = t.textDim, modifier = Modifier.weight(1f))
                }
            }
            1 -> SettingsGroup(Modifier.padding(top = 24.dp)) {
                GroupRow(stringResource(R.string.ob_chip_screen), icon = R.drawable.sym_desktop_windows, subtitle = stringResource(R.string.ob_welcome_can_screen))
                GroupRow(stringResource(R.string.ob_welcome_can_files), icon = R.drawable.sym_upload_file, subtitle = stringResource(R.string.ob_welcome_can_files_line))
                GroupRow(stringResource(R.string.ob_welcome_can_alerts), icon = R.drawable.sym_notifications, subtitle = stringResource(R.string.ob_welcome_can_alerts_line))
                GroupRow(stringResource(R.string.ob_chip_terminals), icon = R.drawable.sym_terminal, subtitle = stringResource(R.string.ob_welcome_can_terminals_line), hue = IconHues.bucket)
            }
            else -> {
                Column(Modifier.padding(top = 20.dp).fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    Welcome.steps.forEachIndexed { i, step -> StepRow(i + 1, stringResource(step)) }
                }
                if (onInstall != null) DeskTextButton(stringResource(R.string.welcome_send_install_link), onInstall, Modifier.padding(top = 8.dp).offset(x = (-16).dp))
            }
        }
    }
}

/** Where you are, and the one button: Next, then Pair with a computer (Done when replayed on a paired phone). It never moves between the pages. */
@Composable
private fun WelcomeFoot(pager: PagerState, paired: Boolean, onNext: () -> Unit, onPair: () -> Unit) {
    val t = tokens
    val here = stringResource(R.string.ob_welcome_page, pager.currentPage + 1, Welcome.PAGES)
    Row(
        Modifier.fillMaxWidth().padding(top = 8.dp, bottom = 16.dp).clearAndSetSemantics { contentDescription = here },
        horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally),
    ) {
        repeat(Welcome.PAGES) { i ->
            val on = i == pager.currentPage
            val w by animateDpAsState(if (on) 24.dp else 8.dp, tween(if (rememberReducedMotion()) 0 else 220), label = "dot")
            Box(Modifier.size(w, 8.dp).background(if (on) t.accent else t.hairlineStrong, CircleShape))
        }
    }
    // The page that has come to rest: the last page's own button never slides in under a second tap on Next.
    when {
        pager.settledPage < Welcome.PAGES - 1 -> PrimaryButton(stringResource(R.string.ob_welcome_next), onNext, Modifier.fillMaxWidth())
        paired -> PrimaryButton(stringResource(R.string.ob_done), onPair, Modifier.fillMaxWidth())
        else -> PrimaryButton(stringResource(R.string.welcome_pair), onPair, Modifier.fillMaxWidth(), icon = R.drawable.sym_qr_code_scanner)
    }
}

/**
 * The frame every first-run step shares, so nothing moves between them: the mark and name on the left and the skip action on the
 * right of one pinned 56 dp row, then [body] with the rest of the window (top-aligned by the caller).
 */
@Composable
internal fun OnboardingFrame(onSkip: (() -> Unit)?, skipLabel: String = stringResource(R.string.ob_skip), body: @Composable BoxWithConstraintsScope.() -> Unit) {
    val t = tokens
    Box(Modifier.fillMaxSize().background(t.bg).safeContentHorizontal(), contentAlignment = Alignment.TopCenter) {
        Atmosphere()
        Column(Modifier.widthIn(max = 1280.dp).fillMaxSize().screenTopPadding().navigationBarsPadding()) {
            Row(Modifier.fillMaxWidth().heightIn(min = 56.dp).padding(start = 24.dp, end = 12.dp), verticalAlignment = Alignment.CenterVertically) {
                LogoTile(28.dp, Modifier.clearAndSetSemantics { })
                // The wordmark is a logo: it keeps its size at a large font, so it never breaks beside the skip action.
                Box(Modifier.padding(start = 10.dp).weight(1f)) {
                    org.desklink.mobile.ui.compose.components.CappedFontScale(1f) {
                        Text(stringResource(R.string.app_name).uppercase(), style = DeskLinkType.meta.copy(fontFamily = MonoFamily, letterSpacing = 1.4.sp), color = t.textDim, maxLines = 1)
                    }
                }
                if (onSkip != null) DeskTextButton(skipLabel, onSkip)
            }
            BoxWithConstraints(Modifier.weight(1f).fillMaxWidth(), content = body)
        }
    }
}

/** The hairline over a pinned foot. */
@Composable
internal fun FootDivider() = Box(Modifier.fillMaxWidth().height(1.dp).background(tokens.hairline))
