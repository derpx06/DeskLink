/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.ui.compose.screen.home

import android.content.Intent
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.heightIn
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import org.desklink.mobile.R
import org.desklink.mobile.plugins.mousereceiver.AccessibilitySetupActivity
import org.desklink.mobile.plugins.permissions.Neutral
import org.desklink.mobile.plugins.permissions.PeerKind
import org.desklink.mobile.plugins.permissions.PermissionReport
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.SecondaryButton
import org.desklink.mobile.ui.compose.components.glass
import androidx.compose.foundation.shape.RoundedCornerShape
import org.desklink.mobile.ui.compose.tokens

private val Radius20 = RoundedCornerShape(20.dp)

/** When the guided Accessibility card shows (Home and Settings read this one function). */
object GlideSetup {
    /**
     * Glide is wanted (this phone's grant is on) and the only thing in the way is DeskLink's accessibility service
     * ([Neutral.ACCESSIBILITY_OFF] in the effective view of this phone's own report), and the peer is a computer: a phone or a
     * tablet never glides onto this one, so its Glide row is greyed instead and no setup is asked for.
     */
    fun needed(report: PermissionReport, peer: PeerKind): Boolean =
        peer == PeerKind.DESKTOP && report.blockedReason(Neutral.GLIDE) == Neutral.ACCESSIBILITY_OFF

    /** Android 13 and later grey out a sideloaded app's accessibility service until "Allow restricted settings". */
    fun restrictedStep(sdk: Int = Build.VERSION.SDK_INT): Boolean = sdk >= Build.VERSION_CODES.TIRAMISU
}

/**
 * Numbered steps to turn on DeskLink's accessibility service, with the exact Settings route (generic Android, then ColorOS) and a
 * button for each screen. It disappears by itself once the service runs (the caller shows it only while [GlideSetup.needed]);
 * [enabledInSettings] changes its last line from "waiting" to "switch it off and on".
 */
@Composable
fun GlideSetupCard(
    computerName: String,
    modifier: Modifier = Modifier,
    enabledInSettings: Boolean = false,
    restrictedStep: Boolean = GlideSetup.restrictedStep(),
    onOpenAccessibility: () -> Unit = openAccessibilitySettings(),
    onOpenAppInfo: () -> Unit = openAppInfo(),
    /** Home keeps it to one line until tapped, so the steps never push the page down; Settings opens it. */
    initiallyExpanded: Boolean = false,
) {
    val t = tokens
    var expanded by rememberSaveable { mutableStateOf(initiallyExpanded) }
    val status = stringResource(if (enabledInSettings) R.string.glide_setup_status_restart else R.string.glide_setup_status_waiting)
    val stateText = stringResource(if (expanded) R.string.home_setup_expanded else R.string.home_setup_collapsed)
    Column(modifier.fillMaxWidth().glass(Radius20).padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Row(
            Modifier.fillMaxWidth().heightIn(min = 48.dp).clickable(role = Role.Button) { expanded = !expanded }
                .semantics { stateDescription = stateText },
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(stringResource(R.string.glide_setup_title, computerName), style = DeskLinkType.rowTitle, color = t.text, maxLines = if (expanded) Int.MAX_VALUE else 2, overflow = TextOverflow.Ellipsis)
                if (!expanded) Text(status, style = DeskLinkType.rowSummary, color = t.accentText, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            Icon(painterResource(if (expanded) R.drawable.sym_expand_less else R.drawable.sym_expand_more), contentDescription = null, tint = t.textDim, modifier = Modifier.size(22.dp))
        }
        if (!expanded) return@Column
        Text(stringResource(R.string.glide_setup_why), style = DeskLinkType.rowSummary, color = t.textDim)
        Step(1, stringResource(R.string.glide_setup_step_open), stringResource(R.string.glide_setup_route_open), stringResource(R.string.glide_setup_open_accessibility), onOpenAccessibility)
        if (restrictedStep) {
            Step(2, stringResource(R.string.glide_setup_step_restricted), stringResource(R.string.glide_setup_route_restricted), stringResource(R.string.glide_setup_open_app_info), onOpenAppInfo)
        }
        // Live: the card is replaced by nothing when the service starts; until then this line says where it is.
        Text(
            status,
            style = DeskLinkType.rowSummary, color = t.accentText,
            modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
        )
    }
}

@Composable
private fun Step(number: Int, title: String, route: String, button: String, onClick: () -> Unit) {
    val t = tokens
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        Box(Modifier.size(28.dp).background(t.accent, CircleShape), contentAlignment = Alignment.Center) {
            Text(number.toString(), style = DeskLinkType.metaSmall, color = t.onAccent)
        }
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Text(title, style = DeskLinkType.body, color = t.text)
            Text(route, style = DeskLinkType.rowSummary, color = t.textDim)
            SecondaryButton(button, onClick, tonal = true, height = 48.dp)
        }
    }
}

@Composable
private fun openAccessibilitySettings(): () -> Unit {
    val context = LocalContext.current
    // Never straight to Android's page: the app's own explanation and its consent come first (Google Play requires it).
    return { org.desklink.mobile.plugins.mousereceiver.AccessibilitySetupActivity.open(context) }
}

@Composable
private fun openAppInfo(): () -> Unit {
    val context = LocalContext.current
    return {
        org.desklink.mobile.helpers.SystemSettingsOpener.open(
            context,
            Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", context.packageName, null)),
        )
    }
}

/** [GlideSetupCard] for the current device state (reads whether Android lists the service on every recomposition). */
@Composable
fun GlideSetupCardLive(computerName: String, modifier: Modifier = Modifier): Unit {
    val context = LocalContext.current
    // Read again on every resume: the switch is turned in another screen, which recomposes nothing here.
    val tick = org.desklink.mobile.ui.compose.screen.settings.rememberResumeTick()
    GlideSetupCard(computerName, modifier, enabledInSettings = androidx.compose.runtime.remember(tick) { AccessibilitySetupActivity.enabled(context) }, initiallyExpanded = true)
}
