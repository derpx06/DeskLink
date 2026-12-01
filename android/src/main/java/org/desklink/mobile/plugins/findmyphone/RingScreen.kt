/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.findmyphone

import org.desklink.mobile.ui.compose.screenTopPadding
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.DeskButtonStyle
import org.desklink.mobile.ui.compose.StadiumButton
import org.desklink.mobile.ui.compose.components.rememberReducedMotion
import org.desklink.mobile.ui.compose.tokens

/**
 * The ring screen, drawn in the dark tokens: pulsing rings round a bell (still when the person asked for less motion), who is ringing,
 * and the two ways to end it. The rings are decoration; the screen reader gets the sentence, said as soon as the screen opens.
 */
@Composable
fun RingScreen(computer: String, onStop: () -> Unit, onFound: () -> Unit, reduced: Boolean = rememberReducedMotion()) {
    val t = tokens
    Box(Modifier.fillMaxSize().background(t.bg)) {
        Column(
            Modifier.fillMaxSize().screenTopPadding().navigationBarsPadding().padding(horizontal = 24.dp, vertical = 16.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Column(
                Modifier.weight(1f).fillMaxWidth().verticalScroll(rememberScrollState()),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.Center,
            ) {
                RingRings(reduced)
                Text(
                    stringResource(R.string.ring_from, computer),
                    Modifier.padding(top = 24.dp).semantics { heading(); liveRegion = LiveRegionMode.Assertive },
                    color = t.text, style = org.desklink.mobile.ui.compose.DeskLinkType.displaySerif, textAlign = TextAlign.Center,
                )
                Text(stringResource(R.string.ring_phone_is_ringing), Modifier.padding(top = 8.dp), color = t.textDim, style = org.desklink.mobile.ui.compose.DeskLinkType.lede, textAlign = TextAlign.Center)
            }
            Column(Modifier.fillMaxWidth().padding(top = 16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                StadiumButton(stringResource(R.string.ring_stop), onStop, Modifier.fillMaxWidth(), style = DeskButtonStyle.Danger, height = 64.dp)
                StadiumButton(stringResource(R.string.findmyphone_found), onFound, Modifier.fillMaxWidth(), style = DeskButtonStyle.Outlined, height = 56.dp)
            }
        }
    }
}

/** Three rings growing out of the bell and fading, one third of a cycle apart; one still ring when [reduced]. */
@Composable
private fun RingRings(reduced: Boolean) {
    val t = tokens
    // Not started at all when reduced: the transition would still wake every frame.
    val phase = if (reduced) 0f else rememberInfiniteTransition(label = "ring").animateFloat(0f, 1f, infiniteRepeatable(tween(2400, easing = LinearEasing), RepeatMode.Restart), label = "phase").value
    val ring = t.accent
    // At most 288 dp and never more than 70 % of the width, so a narrow screen at a large font is not filled by it.
    Box(Modifier.fillMaxWidth(0.7f).widthIn(max = 288.dp).aspectRatio(1f), contentAlignment = Alignment.Center) {
        Canvas(Modifier.fillMaxSize()) {
            val centre = Offset(size.width / 2, size.height / 2)
            val max = size.minDimension / 2
            if (reduced) {
                // One clear ring round the bell, well apart from it.
                drawCircle(ring.copy(alpha = 0.6f), max * 0.85f, centre, style = Stroke(4.dp.toPx()))
            } else {
                for (i in 0..2) {
                    val p = (phase + i / 3f) % 1f
                    drawCircle(ring.copy(alpha = (1f - p) * 0.85f), max * (0.4f + 0.6f * p), centre, style = Stroke(4.dp.toPx()))
                }
            }
        }
        Box(Modifier.fillMaxSize(0.4f).background(ring, androidx.compose.foundation.shape.CircleShape), contentAlignment = Alignment.Center) {
            Icon(painterResource(R.drawable.sym_notifications_active), contentDescription = null, tint = t.bg, modifier = Modifier.fillMaxSize(0.5f))
        }
    }
}
