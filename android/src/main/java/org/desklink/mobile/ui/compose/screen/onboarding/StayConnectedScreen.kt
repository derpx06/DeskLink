/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.ui.compose.screen.onboarding

import android.content.Context
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.DeskLinkShape
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.DeskTextButton
import org.desklink.mobile.ui.compose.PrimaryButton
import org.desklink.mobile.ui.compose.components.ChecklistRow
import org.desklink.mobile.ui.compose.components.ChecklistState
import org.desklink.mobile.ui.compose.screen.settings.PermissionNeeds
import org.desklink.mobile.ui.compose.screen.settings.PermissionRow
import org.desklink.mobile.ui.compose.screen.settings.actionLabel
import org.desklink.mobile.ui.compose.screen.settings.permissionRows
import org.desklink.mobile.ui.compose.screen.settings.rememberPermissionAsker
import org.desklink.mobile.ui.compose.screen.settings.rememberResumeTick
import org.desklink.mobile.ui.compose.tokens

/** The rows a checklist lists: what the app really asks for, from the same list as Settings, minus what nothing the person turned on uses. */
internal fun checklistRows(rows: List<PermissionRow>): List<PermissionRow> = rows.filter { it.relevant }

/**
 * Rows that count towards done: a row whose state Android cannot tell (the OEM background setting) is shown with "Open" but is never
 * "not done", so it neither brings a screen up after every pairing nor keeps a card on Home.
 */
internal fun checklistCounted(rows: List<PermissionRow>): List<PermissionRow> = checklistRows(rows).filter { !it.unknown || it.granted }

/** Whether there is anything to offer: a listed permission whose state is known and that is not granted yet. */
internal fun hasChecklistWork(rows: List<PermissionRow>): Boolean = checklistCounted(rows).any { !it.granted }

/** The listed rows not granted yet. */
internal fun stillMissing(rows: List<PermissionRow>): List<String> = checklistRows(rows).filter { !it.granted }.map { it.id }

/** What keeps the link alive with the screen off: the only things asked right after pairing. Every feature asks for its own when it is used. */
internal val StayConnectedIds = setOf("battery", "oem")

internal fun stayConnectedRows(rows: List<PermissionRow>): List<PermissionRow> = rows.filter { it.id in StayConnectedIds }

/** Read once when a pairing completes, to decide whether to show "Stay connected" at all. */
internal fun needsStayConnected(context: Context, deskName: String): Boolean =
    hasChecklistWork(stayConnectedRows(permissionRows(context, deskName, request = { }, needs = PermissionNeeds.remaining(context))))

/**
 * After pairing, once: "Stay connected", the background reliability settings (unrestricted battery, and the vendor's own switches where
 * it has them). Recommended, never required: Skip and Done both go Home. It follows the system's answers when the person comes back.
 */
@Composable
fun StayConnectedRoute(deskName: String, onSeeWhatYouCanDo: () -> Unit = {}, onDone: () -> Unit) {
    val context = LocalContext.current
    val tick = rememberResumeTick()
    val asker = rememberPermissionAsker()
    val rows = remember(tick, asker.asked) { stayConnectedRows(permissionRows(context, deskName, asker.ask, PermissionNeeds.remaining(context))) }
    StayConnectedScreen(deskName, rows, onSeeWhatYouCanDo, onDone = onDone)
}

@Composable
internal fun StayConnectedScreen(
    deskName: String,
    rows: List<PermissionRow>,
    onSeeWhatYouCanDo: () -> Unit = {},
    manufacturer: String = android.os.Build.MANUFACTURER,
    onDone: () -> Unit,
) {
    val t = tokens
    val shown = checklistRows(rows)
    val next = shown.firstOrNull { !it.granted }
    OnboardingFrame(onSkip = if (next == null) null else onDone) {
        Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally) {
            Column(Modifier.weight(1f).widthIn(max = 640.dp).fillMaxWidth().verticalScroll(rememberScrollState())) {
                Column(Modifier.padding(start = 24.dp, end = 24.dp, top = 8.dp)) {
                    // The paired computer's name, whole: the chip wraps onto a second line at a large font instead of cutting it.
                    Row(
                        Modifier
                            .background(t.mint.copy(alpha = 0.16f).compositeOver(t.bg), DeskLinkShape.stadium)
                            .padding(start = 10.dp, end = 14.dp, top = 6.dp, bottom = 6.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Icon(painterResource(R.drawable.ic_stroke_check), contentDescription = null, tint = t.mintText, modifier = Modifier.size(18.dp))
                        Text(stringResource(R.string.pair_paired_with, deskName), style = DeskLinkType.label, color = t.mintText)
                    }
                    SerifHeadline(stringResource(R.string.ob_stay_title), "", size = 36.sp, modifier = Modifier.padding(top = 20.dp))
                    Text(stringResource(R.string.ob_stay_body, deskName), style = DeskLinkType.lede, color = t.textDim, modifier = Modifier.padding(top = 12.dp))
                }
                // 16 dp of its own: the rows line up with the words above and the button below, 24 dp in.
                Column(Modifier.padding(start = 8.dp, end = 12.dp, top = 16.dp, bottom = 8.dp)) {
                    shown.forEachIndexed { i, row ->
                        ChecklistRow(
                            icon = row.icon,
                            title = row.title,
                            description = row.summary,
                            state = if (row.granted) ChecklistState.Done else ChecklistState.Todo,
                            actionLabel = stringResource(row.actionLabel()),
                            doneLabel = stringResource(R.string.perm_on),
                            onClick = if (row.granted) null else row.allow,
                            last = i == shown.lastIndex,
                        )
                        // HyperOS and MIUI keep their own switches: the three that matter, in the order they are found.
                        if (row.id == "oem" && !row.granted && org.desklink.mobile.helpers.OemBackground.isXiaomi(manufacturer)) XiaomiSteps()
                    }
                }
                Text(stringResource(R.string.ob_stay_later), style = DeskLinkType.meta, color = t.textDim, modifier = Modifier.padding(horizontal = 24.dp))
                DeskTextButton(stringResource(R.string.guide_see_what), onSeeWhatYouCanDo, Modifier.padding(start = 12.dp, top = 4.dp, bottom = 16.dp), icon = R.drawable.sym_info)
            }
            FootDivider()
            // One primary action: the next thing still to allow, then Done.
            Column(Modifier.widthIn(max = 640.dp).fillMaxWidth().padding(start = 24.dp, end = 24.dp, top = 12.dp, bottom = 12.dp)) {
                if (next == null) PrimaryButton(stringResource(R.string.ob_done), onDone, Modifier.fillMaxWidth())
                else PrimaryButton(stringResource(R.string.ob_stay_allow), next.allow, Modifier.fillMaxWidth())
            }
        }
    }
}

/** Xiaomi / HyperOS: the three switches that keep the link alive with the screen off. Steps of a list, no row chrome. */
@Composable
private fun XiaomiSteps() {
    val t = tokens
    Column(Modifier.padding(start = 56.dp, end = 24.dp, bottom = 12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(stringResource(R.string.perm_xiaomi_title), style = DeskLinkType.label, color = t.text, modifier = Modifier.semantics { heading() })
        listOf(R.string.perm_xiaomi_step_autostart, R.string.perm_xiaomi_step_battery, R.string.perm_xiaomi_step_popups).forEachIndexed { i, step ->
            org.desklink.mobile.ui.compose.components.StepRow(i + 1, stringResource(step))
        }
    }
}
