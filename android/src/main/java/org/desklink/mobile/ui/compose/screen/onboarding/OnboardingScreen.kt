/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.ui.compose.screen.onboarding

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
    val steps = listOf(R.string.ob_glance_step_install, R.string.ob_glance_step_pair, R.string.ob_glance_step_done)
}

/**
 * The first run is one screen: what DeskLink is, how it works, and "Pair with a computer" ([onPair]). [onSkip] ("Explore first", pinned
 * top right) leaves for Home. Replayed on a paired phone ([paired]) the button is Done and there is nothing to skip.
 * Nothing is asked here: notifications are asked as pairing starts, the camera on the scan screen, the rest when a feature is used.
 */
@Composable
fun OnboardingRoute(paired: Boolean, onPair: () -> Unit, onSkip: () -> Unit) {
    var installSheet by rememberSaveable { mutableStateOf(false) }
    OnboardingScreen(paired, onPair, onSkip, onInstall = { installSheet = true })
    if (installSheet) DeskBottomSheet(onDismiss = { installSheet = false }) { InstallLinkContent() }
}

/** The welcome, laid out for its window: the picture beside the words when the window is wider than tall, else above them. */
@Composable
fun OnboardingScreen(paired: Boolean, onPair: () -> Unit, onSkip: () -> Unit, onInstall: () -> Unit = {}) {
    OnboardingFrame(onSkip = if (paired) null else onSkip, skipLabel = stringResource(R.string.ob_explore_first)) {
        val wide = maxWidth >= 600.dp && maxWidth >= maxHeight
        val actions: @Composable ColumnScope.() -> Unit = { WelcomeActions(paired, onPair, onInstall) }
        if (wide) {
            // Two panes that fill the window: the picture takes the height, the words keep a readable 360-560 dp column.
            val column = (maxWidth * 0.42f).coerceIn(360.dp, 560.dp)
            val bodyHeight = maxHeight
            Row(Modifier.fillMaxSize().padding(start = 24.dp, end = 24.dp, bottom = 16.dp), horizontalArrangement = Arrangement.spacedBy(40.dp)) {
                SceneStage(Modifier.weight(1f).fillMaxHeight(), maxScale = 2f)
                // The words and their button as one group, centred on the picture; on a short window it all scrolls as one.
                Column(
                    Modifier.width(column).fillMaxHeight().verticalScroll(rememberScrollState()).heightIn(min = bodyHeight - 16.dp),
                    verticalArrangement = Arrangement.Center,
                ) {
                    WelcomeWords(headline = if (bodyHeight < 480.dp) 36.sp else 52.sp)
                    Spacer(Modifier.height(32.dp))
                    actions()
                }
            }
        } else {
            // One column: the picture takes 40 % of the room (180 dp at least), the words follow and scroll; the buttons stay at the foot.
            Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally) {
                BoxWithConstraints(Modifier.weight(1f).widthIn(max = 640.dp).fillMaxWidth()) {
                    val viewport = maxHeight
                    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 24.dp)) {
                        SceneStage(Modifier.fillMaxWidth().height((viewport * 0.4f).coerceIn(180.dp, 560.dp)), maxScale = 1.8f)
                        WelcomeWords(headline = 36.sp, Modifier.padding(top = 24.dp, bottom = 16.dp))
                    }
                }
                FootDivider()
                Column(Modifier.widthIn(max = 640.dp).fillMaxWidth().padding(start = 24.dp, end = 24.dp, top = 12.dp, bottom = 8.dp), content = actions)
            }
        }
    }
}

@Composable
private fun WelcomeWords(headline: androidx.compose.ui.unit.TextUnit, modifier: Modifier = Modifier) {
    val t = tokens
    Column(modifier.fillMaxWidth()) {
        Text(stringResource(R.string.ob_glance_kicker), style = DeskLinkType.section, color = t.accentText)
        SerifHeadline(stringResource(R.string.ob_glance_title), "", size = headline, modifier = Modifier.padding(top = 8.dp))
        Text(stringResource(R.string.ob_welcome_body), style = DeskLinkType.lede, color = t.textDim, modifier = Modifier.padding(top = 12.dp))
        Column(Modifier.padding(top = 28.dp).fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Text(stringResource(R.string.ob_glance_steps), style = DeskLinkType.rowTitle, color = t.text, modifier = Modifier.semantics { heading() })
            Welcome.steps.forEachIndexed { i, step -> StepRow(i + 1, stringResource(step)) }
        }
        Row(Modifier.padding(top = 24.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            Icon(painterResource(R.drawable.sym_encrypted), contentDescription = null, tint = t.textDim, modifier = Modifier.size(18.dp))
            Text(stringResource(R.string.ob_glance_private), style = DeskLinkType.meta, color = t.textDim, modifier = Modifier.weight(1f))
        }
    }
}

/** The one primary button, then the install link as quiet text (not when replayed on a paired phone). */
@Composable
private fun ColumnScope.WelcomeActions(paired: Boolean, onPair: () -> Unit, onInstall: () -> Unit) {
    if (paired) {
        PrimaryButton(stringResource(R.string.ob_done), onPair, Modifier.fillMaxWidth())
        return
    }
    PrimaryButton(stringResource(R.string.welcome_pair), onPair, Modifier.fillMaxWidth(), icon = R.drawable.sym_qr_code_scanner)
    DeskTextButton(stringResource(R.string.welcome_send_install_link), onInstall, Modifier.align(Alignment.CenterHorizontally).padding(top = 4.dp))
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
