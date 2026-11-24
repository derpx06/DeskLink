/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.mousepad

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.DeskTextButton
import org.desklink.mobile.ui.compose.SecondaryButton

/**
 * What the desk viewer shows before the picture. Mirror: a spinner and "Connecting to <desk>…". Extend: a card made
 * for a phone on its side (icon and words side by side, short enough for 360 dp), saying what is happening in terms of
 * the second display. A stage that is not progress ([waiting] false: a refusal, a timeout) has no spinner and offers
 * Try again / Close.
 */
@Composable
fun ViewerStatus(
    extend: Boolean,
    deviceName: String,
    stage: String,
    waiting: Boolean,
    onRetry: () -> Unit,
    onClose: () -> Unit,
    modifier: Modifier = Modifier,
    /** The computer never answered (the only stage that is about adding the display); any other stage is its own reason. */
    timedOut: Boolean = false,
) {
    if (!extend) {
        MirrorStatus(deviceName, stage, waiting, onRetry, onClose, modifier)
        return
    }
    val c = chrome()
    Surface(
        modifier = modifier.padding(horizontal = 24.dp, vertical = 12.dp).widthIn(max = 560.dp),
        shape = RoundedCornerShape(16.dp),
        color = c.bar,
        contentColor = c.ink,
        border = BorderStroke(1.dp, c.edge),
    ) {
        Row(
            Modifier.padding(20.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            // The second display, ringed by the spinner while it is being added.
            Box(Modifier.size(64.dp), contentAlignment = Alignment.Center) {
                if (waiting) CircularProgressIndicator(Modifier.size(64.dp), color = c.live, strokeWidth = 3.dp)
                Box(Modifier.size(48.dp).background(c.extendTint, CircleShape), contentAlignment = Alignment.Center) {
                    Icon(painterResource(R.drawable.sym_desktop_windows), contentDescription = null, tint = c.live, modifier = Modifier.size(24.dp))
                }
            }
            Column(Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState())) {
                Text(
                    stringResource(
                        when {
                            waiting -> R.string.remote_extend_connecting_to
                            timedOut -> R.string.remote_extend_failed
                            else -> R.string.remote_extend_stopped
                        },
                        deviceName,
                    ),
                    style = org.desklink.mobile.ui.compose.DeskLinkType.stateTitle,
                    fontWeight = FontWeight.SemiBold,
                    color = c.ink,
                )
                if (stage.isNotBlank()) {
                    Spacer(Modifier.height(4.dp))
                    Text(
                        stage,
                        style = MaterialTheme.typography.bodyMedium,
                        color = c.dim,
                        modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
                    )
                }
                if (waiting) {
                    Spacer(Modifier.height(8.dp))
                    Text(stringResource(R.string.remote_extend_hint), style = org.desklink.mobile.ui.compose.DeskLinkType.metaSmall, color = c.dim)
                } else {
                    Spacer(Modifier.height(12.dp))
                    TryAgainOrClose(onRetry, onClose)
                }
            }
        }
    }
}

/** Try again and Close side by side, wrapping under each other where a word would break (large text, a narrow card). */
@OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class)
@Composable
private fun TryAgainOrClose(onRetry: () -> Unit, onClose: () -> Unit) {
    androidx.compose.foundation.layout.FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        SecondaryButton(stringResource(R.string.device_try_again), onRetry, height = 48.dp, tonal = true)
        DeskTextButton(stringResource(R.string.remote_screen_close), onClose)
    }
}

/** The Mirror heading: "Connecting to <desk>…" only while it is (F46: it stayed above "This computer is locked" and Try again). */
internal fun mirrorHeading(waiting: Boolean): Int = if (waiting) R.string.remote_connecting_to else R.string.remote_not_shown

@Composable
private fun MirrorStatus(deviceName: String, stage: String, waiting: Boolean, onRetry: () -> Unit, onClose: () -> Unit, modifier: Modifier) {
    Column(
        modifier.padding(32.dp).widthIn(max = 520.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        if (waiting) {
            CircularProgressIndicator(Modifier.size(32.dp))
            Spacer(Modifier.height(16.dp))
        }
        Text(
            stringResource(mirrorHeading(waiting), deviceName),
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurface,
            textAlign = TextAlign.Center,
        )
        if (stage.isNotBlank()) {
            Spacer(Modifier.height(4.dp))
            Text(
                stage,
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                textAlign = TextAlign.Center,
                modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
            )
        }
        if (!waiting) {
            Spacer(Modifier.height(16.dp))
            TryAgainOrClose(onRetry, onClose)
        }
    }
}

/** The text of one viewer state for a phone or tablet's screen (the states of docs/ANY-TO-ANY.md section 4). */
internal fun viewerStateText(state: org.desklink.mobile.webrtc.ScreenViewerState): Int = when (state) {
    org.desklink.mobile.webrtc.ScreenViewerState.Requesting -> R.string.viewer_requesting
    org.desklink.mobile.webrtc.ScreenViewerState.WaitingForApproval -> R.string.viewer_waiting_for_approval
    org.desklink.mobile.webrtc.ScreenViewerState.Live -> R.string.viewer_live
    org.desklink.mobile.webrtc.ScreenViewerState.Declined -> R.string.viewer_declined
    org.desklink.mobile.webrtc.ScreenViewerState.TimedOut -> R.string.viewer_timed_out
    org.desklink.mobile.webrtc.ScreenViewerState.Stopped -> R.string.viewer_stopped
}

/** The reason line of a stopped share; null for no reason or one this build does not know (shown generically, never an error). */
internal fun stoppedReasonText(reason: String?): Int? = when (reason) {
    org.desklink.mobile.webrtc.ScreenExchange.STOP_DEVICE_LOCKED -> R.string.viewer_stopped_locked
    org.desklink.mobile.webrtc.ScreenExchange.STOP_USER -> R.string.viewer_stopped_user
    org.desklink.mobile.webrtc.ScreenExchange.STOP_SYSTEM -> R.string.viewer_stopped_system
    else -> null
}

/**
 * Before a phone or tablet's picture: a spinner while asking or waiting for its person; once it ended, what happened and
 * (Stopped) a primary Ask again with Back. [reason] is the peer's `screen-stopped` code.
 */
@Composable
fun PeerViewerStatus(
    state: org.desklink.mobile.webrtc.ScreenViewerState,
    deviceName: String,
    onRetry: () -> Unit,
    onClose: () -> Unit,
    modifier: Modifier = Modifier,
    reason: String? = null,
) {
    val waiting = !org.desklink.mobile.webrtc.ScreenExchange.isEnded(state)
    val stopped = state == org.desklink.mobile.webrtc.ScreenViewerState.Stopped
    Column(modifier.padding(32.dp).widthIn(max = 520.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        if (waiting) {
            CircularProgressIndicator(Modifier.size(32.dp))
            Spacer(Modifier.height(16.dp))
        }
        Text(
            stringResource(if (stopped) R.string.viewer_stopped_title else viewerStateText(state), deviceName),
            style = if (stopped) org.desklink.mobile.ui.compose.DeskLinkType.stateTitle else MaterialTheme.typography.bodyMedium,
            fontWeight = if (stopped) FontWeight.SemiBold else null,
            color = MaterialTheme.colorScheme.onSurface,
            textAlign = TextAlign.Center,
            modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
        )
        if (stopped) {
            Spacer(Modifier.height(4.dp))
            Text(
                stringResource(stoppedReasonText(reason) ?: R.string.viewer_stopped_generic, deviceName),
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                textAlign = TextAlign.Center,
            )
        }
        if (!waiting) {
            Spacer(Modifier.height(16.dp))
            if (stopped) AskAgainOrBack(onRetry, onClose) else TryAgainOrClose(onRetry, onClose)
        }
    }
}

@OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class)
@Composable
private fun AskAgainOrBack(onAsk: () -> Unit, onBack: () -> Unit) {
    androidx.compose.foundation.layout.FlowRow(
        horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally),
    ) {
        org.desklink.mobile.ui.compose.PrimaryButton(stringResource(R.string.viewer_ask_again), onAsk, height = 48.dp)
        DeskTextButton(stringResource(R.string.viewer_back), onBack)
    }
}
