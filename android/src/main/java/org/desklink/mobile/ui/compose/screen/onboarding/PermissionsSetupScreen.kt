/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.ui.compose.screen.onboarding

import org.desklink.mobile.ui.compose.screenTopPadding
import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.widthIn
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Icon
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.components.glass
import org.desklink.mobile.ui.compose.components.safeContentHorizontal
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.DeskTextButton
import org.desklink.mobile.ui.compose.PrimaryButton
import org.desklink.mobile.ui.compose.components.ChecklistRow
import org.desklink.mobile.ui.compose.components.ChecklistState
import org.desklink.mobile.ui.compose.components.DeskDialog
import org.desklink.mobile.ui.compose.components.DialogAction
import org.desklink.mobile.ui.compose.components.GroupRow
import org.desklink.mobile.ui.compose.components.DeskProgressBar
import org.desklink.mobile.ui.compose.components.FlatDivider
import org.desklink.mobile.ui.compose.components.SectionLabel
import org.desklink.mobile.ui.compose.screen.settings.KEY_OEM_VISITED
import org.desklink.mobile.ui.compose.screen.settings.PermissionAsker
import org.desklink.mobile.ui.compose.screen.settings.PermissionNeeds
import org.desklink.mobile.ui.compose.screen.settings.PermissionRow
import org.desklink.mobile.ui.compose.screen.settings.actionLabel
import org.desklink.mobile.ui.compose.screen.settings.permissionRows
import org.desklink.mobile.ui.compose.screen.settings.rememberPermissionAsker
import org.desklink.mobile.ui.compose.screen.settings.rememberResumeTick
import org.desklink.mobile.ui.compose.tokens

/** Rows of the first group: what pairing and a link that survives the screen going off need. The rest is per feature. */
internal val SetupConnectIds = setOf("notifications", "camera", "battery", "oem")

/** The setup's two groups (to pair and stay connected, for the features), each in [permissionRows] order. */
internal fun setupGroups(rows: List<PermissionRow>): Pair<List<PermissionRow>, List<PermissionRow>> =
    checklistRows(rows).partition { it.id in SetupConnectIds }

/** "Allow all": every runtime permission still missing, in one system request. Those Android will not ask for again are left to their row's "Open settings". */
internal fun allowAllRequest(rows: List<PermissionRow>): List<String> =
    checklistRows(rows).filter { !it.granted && !it.blocked }.flatMap { it.permissions }.distinct()

/** Then the special accesses, one system page each, in list order (notification access, battery, the OEM's background setting). */
internal fun specialSteps(rows: List<PermissionRow>, oemVisited: Boolean = false): List<String> =
    checklistRows(rows).filter { it.permissions.isEmpty() && !it.granted && !(oemVisited && it.id == "oem") }.map { it.id }

/** The step to show now: the first of [steps] whose row is still not granted (one granted meanwhile is passed over). */
internal fun currentStep(steps: List<String>, rows: List<PermissionRow>): PermissionRow? =
    steps.firstNotNullOfOrNull { id -> rows.firstOrNull { it.id == id && !it.granted } }

/** What a special-access step says before its system page opens. */
@StringRes
internal fun stepExplanation(id: String): Int? = when (id) {
    "notification_access" -> R.string.setup_step_notification_access
    "battery" -> R.string.setup_step_battery
    "oem" -> R.string.setup_step_oem
    else -> null
}

/** Accesses asked in context, listed so nothing comes as a surprise: none of them has a button here. */
internal class LaterItem(@DrawableRes val icon: Int, @StringRes val title: Int, @StringRes val summary: Int)

internal val SetupLater = listOf(
    LaterItem(R.drawable.sym_mobile_screen_share, R.string.setup_later_screen, R.string.setup_later_screen_summary),
    LaterItem(R.drawable.sym_accessibility_new, R.string.settings_perm_accessibility, R.string.setup_later_accessibility_summary),
    LaterItem(R.drawable.sym_notifications, R.string.setup_later_dnd, R.string.setup_later_dnd_summary),
    LaterItem(R.drawable.sym_public, R.string.setup_later_location, R.string.setup_later_location_summary),
)

/**
 * Before the first pairing: everything DeskLink's features use, with "Allow all" (one system request for the runtime permissions,
 * then each special access with a line of explanation) and an Allow per row. Nothing is asked without a tap and nothing blocks
 * pairing: [onDone] ("Skip for now" or "Continue") goes on to the scan screen. The rows follow the system when the person comes back.
 */
@Composable
fun PermissionsSetupRoute(onDone: () -> Unit) {
    val context = LocalContext.current
    val tick = rememberResumeTick()
    val asker = rememberPermissionAsker()
    val desk = stringResource(R.string.settings_your_computer)
    val rows = remember(tick, asker.asked) { permissionRows(context, desk, asker.ask, PermissionNeeds.setup) }
    PermissionsSetupScreen(rows, rememberAllowAll(rows, asker), onDone)
}

/**
 * What "Allow all" runs: one system request for every missing runtime permission, then, once it is answered, each special access
 * in turn behind a dialog saying what the next system page is for ("Open" or "Not now"; back ends the walk). Draws that dialog.
 */
@Composable
internal fun rememberAllowAll(rows: List<PermissionRow>, asker: PermissionAsker): () -> Unit {
    // The special accesses still to walk through, and whether the system request is still on screen.
    var steps by rememberSaveable { mutableStateOf(emptyList<String>()) }
    var asking by rememberSaveable { mutableStateOf(false) }
    LaunchedEffect(asker.asked) { if (asker.asked > 0) asking = false }
    // Back in front means no system request is up (also after a restart that saved asking = true with its request lost).
    val resumed = rememberResumeTick()
    LaunchedEffect(resumed) { asking = false }
    val prefs = androidx.preference.PreferenceManager.getDefaultSharedPreferences(LocalContext.current)
    val step = if (asking) null else currentStep(steps, rows)
    if (step != null) {
        val rest = steps.dropWhile { it != step.id }.drop(1)
        DeskDialog(
            onDismissRequest = { steps = emptyList() },
            title = step.title,
            text = { Text(stringResource(stepExplanation(step.id) ?: R.string.perm_body)) },
            confirm = DialogAction(stringResource(R.string.settings_open)) { steps = rest; step.allow() },
            dismiss = DialogAction(stringResource(R.string.setup_not_now)) { steps = rest },
        )
    }
    return {
        steps = specialSteps(rows, prefs.getBoolean(KEY_OEM_VISITED, false))
        val request = allowAllRequest(rows)
        // Waits for the answer only when a request is really up: otherwise the walk starts at once.
        if (request.isNotEmpty()) asking = asker.request(request.toTypedArray())
    }
}

@Composable
internal fun PermissionsSetupScreen(rows: List<PermissionRow>, onAllowAll: () -> Unit, onDone: () -> Unit) {
    val t = tokens
    val (connect, features) = setupGroups(rows)
    val counted = checklistCounted(rows)
    val allDone = counted.all { it.granted }
    val granted = counted.count { it.granted }
    Box(Modifier.fillMaxSize().background(t.bg).safeContentHorizontal(), contentAlignment = Alignment.TopCenter) {
    org.desklink.mobile.ui.compose.Atmosphere()
    Column(Modifier.widthIn(max = 720.dp).fillMaxSize().screenTopPadding().navigationBarsPadding()) {
        Column(Modifier.weight(1f).verticalScroll(rememberScrollState())) {
            Row(Modifier.padding(start = 24.dp, end = 24.dp, top = 20.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(16.dp)) {
                if (counted.isNotEmpty()) ProgressRing(granted, counted.size)
                Column(Modifier.weight(1f)) {
                    Text(stringResource(R.string.setup_kicker), style = DeskLinkType.section, color = t.accentText)
                    Text(stringResource(R.string.setup_title), style = DeskLinkType.screenTitle, color = t.text, modifier = Modifier.padding(top = 2.dp).semantics { heading() })
                }
            }
            Text(stringResource(R.string.setup_body), style = DeskLinkType.lead, color = t.textDim, modifier = Modifier.padding(start = 24.dp, end = 24.dp, top = 8.dp))
            // One grouped surface for every row, as on the mockup; the "asked later" lines are quiet text under it.
            Column(Modifier.padding(horizontal = 16.dp).padding(top = 16.dp, bottom = 16.dp)) {
                Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(24.dp)).background(t.surface).border(1.dp, t.hairline, RoundedCornerShape(24.dp)).padding(vertical = 4.dp)) {
                    SetupGroup(stringResource(R.string.setup_group_connect), connect)
                    SetupGroup(stringResource(R.string.setup_group_features), features)
                }
                SectionLabel(stringResource(R.string.setup_group_later), Modifier.padding(start = 8.dp, top = 20.dp))
                SetupLater.forEachIndexed { i, item ->
                    GroupRow(stringResource(item.title), icon = item.icon, subtitle = stringResource(item.summary), plain = true, wide = true)
                    if (i < SetupLater.lastIndex) FlatDivider(start = 56.dp)
                }
            }
        }
        SetupButtons(allDone, onAllowAll, onDone)
    }
    }
}

/** The foot of the setup and of the checklist, under a hairline: "Allow all" over "Skip for now" while something is missing, then "Continue". */
@Composable
internal fun SetupButtons(allDone: Boolean, onAllowAll: () -> Unit, onDone: () -> Unit) {
    val t = tokens
    Box(Modifier.fillMaxWidth().height(1.dp).background(t.hairline))
    Column(Modifier.fillMaxWidth().padding(start = 24.dp, end = 24.dp, bottom = 10.dp, top = 12.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        if (allDone) {
            PrimaryButton(stringResource(R.string.perm_continue), onDone, Modifier.fillMaxWidth())
        } else {
            PrimaryButton(stringResource(R.string.setup_allow_all), onAllowAll, Modifier.fillMaxWidth())
            DeskTextButton(stringResource(R.string.perm_skip), onDone, Modifier.padding(top = 4.dp))
        }
    }
}

/** Home's "Finish setting up" rows: what is still missing, with what it unlocks; the card shows while [hasChecklistWork] says so. */
internal fun finishSetupRows(rows: List<PermissionRow>): List<PermissionRow> = checklistRows(rows).filter { !it.granted }

/**
 * On Home, until everything a feature can use is allowed: a card that says how many are left, opens to the rows (each with its own
 * Allow, or Open settings once Android stops asking) and "Allow all". [expanded] is the person's choice and is kept.
 */
@Composable
internal fun FinishSetupCard(rows: List<PermissionRow>, expanded: Boolean, onExpanded: (Boolean) -> Unit, onAllowAll: () -> Unit) {
    val t = tokens
    val missing = finishSetupRows(rows)
    // The number is the rows listed, so it never reads "5 left" over 6 rows.
    val left = missing.size
    // The same glass card and 20 dp corner as the other Home banners ("Background keeps stopping"), so stacked they read as one family.
    val shape = if (expanded) androidx.compose.foundation.shape.RoundedCornerShape(28.dp) else androidx.compose.foundation.shape.RoundedCornerShape(30.dp)
    // At a large font the title and its sentence need the whole width: the Open button goes under them.
    val crowded = androidx.compose.ui.platform.LocalDensity.current.fontScale >= 1.3f
    val state = stringResource(if (expanded) R.string.home_setup_expanded else R.string.home_setup_collapsed)
    // A quiet card: a hairline, amber only on the glyph. It names the first permission missing, as the desktop's Settings dot does.
    Column(Modifier.fillMaxWidth().clip(shape).background(t.accentContainer)) {
        Row(
            Modifier
                .fillMaxWidth()
                .clickable(role = Role.Button) { onExpanded(!expanded) }
                .semantics { stateDescription = state }
                .heightIn(min = 56.dp)
                .padding(start = 16.dp, end = 12.dp, top = 12.dp, bottom = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            // A small progress ring: what is allowed so far of everything the checklist lists.
            val all = checklistRows(rows).size.coerceAtLeast(1)
            val frac = ((all - left).toFloat() / all).coerceIn(0f, 1f)
            androidx.compose.foundation.Canvas(Modifier.size(34.dp)) {
                val w = 4.dp.toPx()
                val arc = androidx.compose.ui.geometry.Size(size.width - w, size.height - w)
                val at = androidx.compose.ui.geometry.Offset(w / 2, w / 2)
                drawArc(t.accent.copy(alpha = 0.25f), 0f, 360f, false, at, arc, style = androidx.compose.ui.graphics.drawscope.Stroke(w))
                drawArc(t.accent, -90f, (frac * 360f).coerceAtLeast(40f), false, at, arc, style = androidx.compose.ui.graphics.drawscope.Stroke(w, cap = androidx.compose.ui.graphics.StrokeCap.Round))
            }
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(stringResource(R.string.home_setup_title), style = org.desklink.mobile.ui.compose.DeskLinkType.cardTitle, color = t.accentText, modifier = Modifier.semantics { heading() })
                Text(
                    pluralStringResource(R.plurals.home_setup_names, left, left, missing.first().title, left - 1),
                    style = org.desklink.mobile.ui.compose.DeskLinkType.meta, color = t.textDim,
                )
                if (!expanded && missing.isNotEmpty() && crowded) org.desklink.mobile.ui.compose.DeskTextButton(stringResource(missing.first().actionLabel()), missing.first().allow)
            }
            // Collapsed, the first missing one opens its own screen from here; open, the rows have their own buttons.
            if (!expanded && missing.isNotEmpty() && !crowded) org.desklink.mobile.ui.compose.DeskTextButton(stringResource(missing.first().actionLabel()), missing.first().allow)
            Icon(painterResource(if (expanded) R.drawable.sym_expand_less else R.drawable.sym_expand_more), contentDescription = null, tint = t.textDim, modifier = Modifier.size(22.dp))
        }
        if (expanded) {
            val counted = checklistCounted(rows)
            if (counted.isNotEmpty()) ProgressSummary(counted.count { it.granted }, counted.size, Modifier.padding(horizontal = 16.dp, vertical = 4.dp))
            Column(modifier = Modifier.padding(top = 2.dp)) {
                missing.forEachIndexed { i, row ->
                    ChecklistRow(
                        icon = row.icon,
                        title = row.title,
                        description = row.summary,
                        state = ChecklistState.Todo,
                        actionLabel = stringResource(row.actionLabel()),
                        doneLabel = stringResource(R.string.perm_on),
                        onClick = row.allow,
                        last = i == missing.lastIndex,
                    )
                }
            }
            org.desklink.mobile.ui.compose.SecondaryButton(stringResource(R.string.setup_allow_all), onAllowAll, Modifier.fillMaxWidth().padding(16.dp), height = 48.dp, tonal = true)
        }
    }
}

@Composable
private fun SetupGroup(label: String, rows: List<PermissionRow>) {
    if (rows.isEmpty()) return
    SectionLabel(label, Modifier.padding(start = 8.dp, top = 4.dp))
    rows.forEachIndexed { i, row ->
        ChecklistRow(
            icon = row.icon,
            title = row.title,
            description = row.summary,
            state = if (row.granted) ChecklistState.Done else ChecklistState.Todo,
            actionLabel = stringResource(row.actionLabel()),
            doneLabel = stringResource(R.string.perm_on),
            onClick = if (row.granted) null else row.allow,
            last = i == rows.lastIndex,
        )
    }
}

/** "2 of 6 allowed" with its bar: one line of words over a thin rail, the same on the setup screen and on Home's card. */
@Composable
internal fun ProgressSummary(granted: Int, total: Int, modifier: Modifier = Modifier) {
    val t = tokens
    Column(modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(stringResource(R.string.setup_progress, granted, total), style = org.desklink.mobile.ui.compose.DeskLinkType.rowSummary.copy(fontWeight = FontWeight.Medium), color = t.text)
        DeskProgressBar(granted.toFloat() / total, Modifier.clearAndSetSemantics { })
    }
}

/** "2/6" inside a ring drawn from the accent over a quiet track: how far along, at a glance. The words ("2 of 6 allowed") are for a screen reader. */
@Composable
internal fun ProgressRing(granted: Int, total: Int, modifier: Modifier = Modifier) {
    val t = tokens
    val words = stringResource(R.string.setup_progress, granted, total)
    Box(modifier.size(64.dp).semantics { contentDescription = words }, contentAlignment = Alignment.Center) {
        androidx.compose.foundation.Canvas(Modifier.fillMaxSize()) {
            val w = 3.5.dp.toPx()
            val inset = w / 2
            val arc = androidx.compose.ui.geometry.Size(size.width - w, size.height - w)
            val at = androidx.compose.ui.geometry.Offset(inset, inset)
            drawArc(t.hairlineStrong, 0f, 360f, false, at, arc, style = androidx.compose.ui.graphics.drawscope.Stroke(w))
            drawArc(t.accent, -90f, 360f * granted / total.coerceAtLeast(1), false, at, arc, style = androidx.compose.ui.graphics.drawscope.Stroke(w, cap = androidx.compose.ui.graphics.StrokeCap.Round))
        }
        Text("$granted/$total", style = org.desklink.mobile.ui.compose.DeskLinkType.meta.copy(fontFamily = org.desklink.mobile.ui.compose.MonoFamily, fontWeight = FontWeight.Medium), color = t.text)
    }
}
