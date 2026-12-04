/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.screen.onboarding

import org.desklink.mobile.ui.compose.screenTopPadding
import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.wrapContentSize
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.desklink.mobile.R
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.draw.clip
import androidx.compose.foundation.layout.BoxWithConstraints
import org.desklink.mobile.ui.compose.components.safeContentHorizontal
import org.desklink.mobile.ui.compose.DeskLinkShape
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.DeskTextButton
import org.desklink.mobile.ui.compose.PrimaryButton
import org.desklink.mobile.ui.compose.components.StepRow
import org.desklink.mobile.ui.compose.components.glass
import org.desklink.mobile.ui.compose.components.rememberReducedMotion
import org.desklink.mobile.ui.compose.tokens

/** The first screen's words: what DeskLink does and the steps to start. The desk's glance says the same (both apps' tests pin it). */
object Glance {
    class Line(@DrawableRes val icon: Int, @StringRes val text: Int)

    val lines = listOf(
        Line(R.drawable.sym_desktop_windows, R.string.ob_glance_line_screens),
        Line(R.drawable.sym_upload_file, R.string.ob_glance_line_share),
        Line(R.drawable.sym_notifications_active, R.string.ob_glance_line_more),
    )

    val steps = listOf(R.string.ob_glance_step_install, R.string.ob_glance_step_pair, R.string.ob_glance_step_done)
}

/**
 * The very first screen: the progress bars with Skip beside them, one headline, three lines saying what DeskLink does (a plain
 * glyph each), the three steps to start as a flat rail, and one button ([onStart], the tour). [onSkip] is always on screen; a bar
 * jumps to its page through [onPage]. On a tablet it is one 720 dp column.
 */
@Composable
fun GlanceScreen(onStart: () -> Unit, onSkip: () -> Unit, onPage: (Int) -> Unit = {}) {
    val t = tokens
    val reduced = rememberReducedMotion()
    Box(Modifier.fillMaxSize().background(t.bg).safeContentHorizontal(), contentAlignment = Alignment.TopCenter) {
    org.desklink.mobile.ui.compose.Atmosphere()
    Column(Modifier.widthIn(max = 1040.dp).fillMaxSize().screenTopPadding().navigationBarsPadding()) {
        // Outside the scroll: Skip never scrolls away.
        Box(Modifier.padding(start = 16.dp, end = 16.dp)) { TourHeader(current = 0, onPage = { onPage(it - 1) }, reduced = reduced, onSkip = onSkip) }
        BoxWithConstraints(Modifier.weight(1f).fillMaxWidth()) {
            val wide = maxWidth >= 600.dp
            val availableHeight = maxHeight
            // The first stage: the computer and the phone with the link between them. Drawn, settles in once, packets travel gently.
            val stage: @Composable (Modifier) -> Unit = { m ->
                Box(m.clip(DeskLinkShape.hero).glass(DeskLinkShape.hero).clearAndSetSemantics { }) {
                    androidx.compose.runtime.CompositionLocalProvider(androidx.compose.ui.platform.LocalDensity provides androidx.compose.ui.unit.Density(androidx.compose.ui.platform.LocalDensity.current.density, 1f)) {
                        BoxWithConstraints(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                            val k = minOf(maxWidth.value / SceneWidth, maxHeight.value / SceneHeight).coerceIn(0.4f, 1.4f)
                            OnboardingScene(Scene.WELCOME, reduced, Modifier.graphicsLayer { scaleX = k; scaleY = k })
                        }
                    }
                }
            }
            val copy: @Composable (Modifier, Boolean) -> Unit = { m, scroll ->
                Column((if (scroll) m.verticalScroll(rememberScrollState()) else m).padding(horizontal = if (wide) 8.dp else 24.dp)) {
                // The mark settles in with its glow, then the words arrive one after another (once; a fade under reduced motion).
                Box(Modifier.padding(top = 8.dp).height(56.dp).wrapContentSize(Alignment.CenterStart, unbounded = true).offset(x = (-34).dp)) { LogoSettle(56.dp) }
            Text(stringResource(R.string.ob_glance_kicker), style = DeskLinkType.section, color = t.accentText, modifier = Modifier.reveal(0, after = 250).padding(top = 12.dp))
                Text(
                    stringResource(R.string.ob_glance_title),
                    style = DeskLinkType.screenTitle,
                    color = t.text,
                    modifier = Modifier.reveal(1, after = 250).padding(top = 6.dp).semantics { heading() },
                )
                Column(Modifier.padding(top = 20.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    Glance.lines.forEachIndexed { i, line ->
                        Row(Modifier.reveal(2 + i, after = 250), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(16.dp)) {
                            Icon(painterResource(line.icon), contentDescription = null, tint = t.textDim, modifier = Modifier.size(24.dp).clearAndSetSemantics { })
                            Text(stringResource(line.text), style = org.desklink.mobile.ui.compose.DeskLinkType.rowTitle, color = t.text, modifier = Modifier.weight(1f))
                        }
                    }
                }
                // The steps are flat on the page: a heading, then numbered lines.
                Column(Modifier.reveal(5, after = 250).padding(top = 28.dp).fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    Text(stringResource(R.string.ob_glance_steps), style = DeskLinkType.rowTitle, color = t.text, modifier = Modifier.semantics { heading() })
                    Glance.steps.forEachIndexed { i, step -> StepRow(i + 1, stringResource(step)) }
                }
                Row(Modifier.padding(top = 24.dp, bottom = 16.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Icon(painterResource(R.drawable.sym_encrypted), contentDescription = null, tint = t.textDim, modifier = Modifier.size(18.dp))
                    Text(stringResource(R.string.ob_glance_private), style = org.desklink.mobile.ui.compose.DeskLinkType.meta, color = t.textDim, modifier = Modifier.weight(1f))
                }
                }
            }
            if (wide) {
                Row(Modifier.fillMaxSize().padding(horizontal = 16.dp), horizontalArrangement = Arrangement.spacedBy(24.dp), verticalAlignment = Alignment.CenterVertically) {
                    stage(Modifier.weight(1.1f).fillMaxWidth().height((availableHeight - 32.dp).coerceIn(220.dp, 460.dp)))
                    copy(Modifier.weight(1f), true)
                }
            } else {
                Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState())) {
                    stage(Modifier.padding(horizontal = 16.dp, vertical = 8.dp).fillMaxWidth().height(176.dp))
                    copy(Modifier, false)
                }
            }
        }
        Box(Modifier.fillMaxWidth().height(1.dp).background(t.hairline))
        PrimaryButton(stringResource(R.string.ob_glance_start), onStart, Modifier.fillMaxWidth().padding(start = 16.dp, end = 16.dp, bottom = 12.dp, top = 12.dp))
    }
    }
}
