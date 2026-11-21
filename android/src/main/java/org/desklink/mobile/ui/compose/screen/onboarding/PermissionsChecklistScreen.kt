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
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.components.safeContentHorizontal
import org.desklink.mobile.ui.compose.DeskLinkShape
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.components.ChecklistRow
import org.desklink.mobile.ui.compose.components.ChecklistState
import org.desklink.mobile.ui.compose.screen.settings.PermissionNeeds
import org.desklink.mobile.ui.compose.screen.settings.PermissionRow
import org.desklink.mobile.ui.compose.screen.settings.actionLabel
import org.desklink.mobile.ui.compose.screen.settings.permissionRows
import org.desklink.mobile.ui.compose.screen.settings.rememberPermissionAsker
import org.desklink.mobile.ui.compose.screen.settings.rememberResumeTick
import org.desklink.mobile.ui.compose.DeskTextButton
import androidx.compose.foundation.layout.offset
import org.desklink.mobile.ui.compose.tokens

/** The rows this screen lists: what the app really asks for, from the same list as Settings, minus what nothing the person turned on uses. */
internal fun checklistRows(rows: List<PermissionRow>): List<PermissionRow> = rows.filter { it.relevant }

/**
 * Rows that count towards done: a row whose state Android cannot tell (the OEM background setting) is shown with "Open" but is never
 * "not done", so it neither brings the screen up after every pairing nor keeps its button on "Skip for now".
 */
internal fun checklistCounted(rows: List<PermissionRow>): List<PermissionRow> = checklistRows(rows).filter { !it.unknown || it.granted }

/** Whether the screen has anything to offer after pairing: a listed permission whose state is known and that is not granted yet. */
internal fun hasChecklistWork(rows: List<PermissionRow>): Boolean = checklistCounted(rows).any { !it.granted }

/** The listed rows not granted yet: what the checklist shows after pairing (the first-run setup may already have granted the rest). */
internal fun stillMissing(rows: List<PermissionRow>): List<String> = checklistRows(rows).filter { !it.granted }.map { it.id }

/** Read once when a pairing completes, to decide whether to show the checklist at all. */
internal fun needsPermissionsChecklist(context: Context, deskName: String): Boolean =
    hasChecklistWork(permissionRows(context, deskName, request = { }, needs = PermissionNeeds.remaining(context)))

/**
 * After pairing: the permissions DeskLink can use, each with its own button. Nothing is asked until a button is tapped, nothing is
 * required, and the same list stays in Settings under Advanced. It follows the system's answers when the person comes back.
 */
@Composable
fun PermissionsChecklistRoute(deskName: String, onSeeWhatYouCanDo: () -> Unit = {}, onDone: () -> Unit) {
    val context = LocalContext.current
    val tick = rememberResumeTick()
    val asker = rememberPermissionAsker()
    val rows = remember(tick, asker.asked) { permissionRows(context, deskName, asker.ask, PermissionNeeds.remaining(context)) }
    // The rows missing when it opened, kept as they turn "On", so a row does not vanish under the person's finger.
    val missing = rememberSaveable { ArrayList(stillMissing(rows)) }
    val shown = rows.filter { it.id in missing }
    PermissionsChecklistScreen(deskName, shown, rememberAllowAll(shown, asker), onSeeWhatYouCanDo, onDone = onDone)
}

@Composable
internal fun PermissionsChecklistScreen(deskName: String, rows: List<PermissionRow>, onAllowAll: () -> Unit = {}, onSeeWhatYouCanDo: () -> Unit = {}, manufacturer: String = android.os.Build.MANUFACTURER, onDone: () -> Unit) {
    val t = tokens
    val shown = checklistRows(rows)
    val allDone = checklistCounted(rows).all { it.granted }
    Box(Modifier.fillMaxSize().background(t.bg).safeContentHorizontal(), contentAlignment = Alignment.TopCenter) {
    Column(Modifier.widthIn(max = 720.dp).fillMaxSize().statusBarsPadding().navigationBarsPadding()) {
        Column(Modifier.weight(1f).verticalScroll(rememberScrollState())) {
            Column(Modifier.padding(start = 24.dp, end = 24.dp, top = 20.dp)) {
                // The paired computer's name, whole: the chip wraps onto a second line at a large font instead of cutting it.
                Row(
                    Modifier
                        .background(t.mint.copy(alpha = 0.16f).compositeOver(t.bg), DeskLinkShape.stadium)
                        .padding(start = 10.dp, end = 14.dp, top = 6.dp, bottom = 6.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Icon(painterResource(R.drawable.ic_stroke_check), contentDescription = null, tint = t.mintText, modifier = Modifier.size(18.dp))
                    Text(stringResource(R.string.pair_paired_with, deskName), fontSize = 13.sp, lineHeight = 18.sp, fontWeight = FontWeight.Medium, color = t.mintText)
                }
                Text(
                    stringResource(R.string.perm_title),
                    style = DeskLinkType.screenTitle.copy(fontSize = 32.sp, lineHeight = 38.sp),
                    color = t.text,
                    modifier = Modifier.padding(top = 16.dp).semantics { heading() },
                )
                Text(stringResource(R.string.perm_body), fontSize = 15.sp, lineHeight = 22.sp, color = t.textDim, modifier = Modifier.padding(top = 8.dp))
                DeskTextButton(stringResource(R.string.guide_see_what), onSeeWhatYouCanDo, Modifier.padding(top = 4.dp).offset(x = (-12).dp), icon = R.drawable.sym_info)
            }
            Column(Modifier.padding(top = 8.dp, bottom = 16.dp)) {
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
        }
        SetupButtons(allDone, onAllowAll, onDone)
    }
    }
}

/** Xiaomi / HyperOS: the three switches that keep the link alive with the screen off. Steps of a list, no row chrome. */
@Composable
private fun XiaomiSteps() {
    val t = tokens
    Column(Modifier.padding(start = 56.dp, end = 24.dp, bottom = 12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(stringResource(R.string.perm_xiaomi_title), fontSize = 13.sp, lineHeight = 18.sp, fontWeight = FontWeight.Medium, color = t.text, modifier = Modifier.semantics { heading() })
        listOf(R.string.perm_xiaomi_step_autostart, R.string.perm_xiaomi_step_battery, R.string.perm_xiaomi_step_popups).forEachIndexed { i, step ->
            org.desklink.mobile.ui.compose.components.StepRow(i + 1, stringResource(step))
        }
    }
}
