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
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.widthIn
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
import org.desklink.mobile.ui.compose.components.FlatDivider
import org.desklink.mobile.ui.compose.components.SectionLabel
import org.desklink.mobile.ui.compose.screen.settings.KEY_OEM_VISITED
import org.desklink.mobile.ui.compose.screen.settings.PermissionAsker
import org.desklink.mobile.ui.compose.screen.settings.PermissionNeeds
import org.desklink.mobile.ui.compose.screen.settings.PermissionRow
import org.desklink.mobile.ui.compose.screen.settings.actionLabel
import org.desklink.mobile.ui.compose.screen.settings.permissionRows
import org.desklink.mobile.ui.compose.screen.settings.rememberPermissionAsker
import org.desklink.mobile.ui.compose.tokens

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
    androidx.lifecycle.compose.LifecycleEventEffect(androidx.lifecycle.Lifecycle.Event.ON_RESUME) { asking = false }
    val context = LocalContext.current
    val prefs = androidx.preference.PreferenceManager.getDefaultSharedPreferences(context)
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
        steps = specialSteps(rows, org.desklink.mobile.helpers.OemBackground.settled(context, prefs.getBoolean(KEY_OEM_VISITED, false)))
        val request = allowAllRequest(rows)
        // Waits for the answer only when a request is really up: otherwise the walk starts at once.
        if (request.isNotEmpty()) asking = asker.request(request.toTypedArray())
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
    if (missing.isEmpty()) return
    // The last one opens its own screen; more are walked through in one go.
    val actLabel = stringResource(if (left > 1) R.string.setup_allow_all else missing.first().actionLabel())
    val act = if (left > 1) onAllowAll else missing.first().allow
    // The same glass card and 20 dp corner as the other Home banners ("Background keeps stopping"), so stacked they read as one family.
    val shape = androidx.compose.foundation.shape.RoundedCornerShape(28.dp)
    val reduced = org.desklink.mobile.ui.compose.components.rememberReducedMotion()
    val turn by androidx.compose.animation.core.animateFloatAsState(if (expanded) 180f else 0f, androidx.compose.animation.core.tween(org.desklink.mobile.ui.compose.DeskLinkMotion.ms(org.desklink.mobile.ui.compose.DeskLinkMotion.BASE, reduced)), label = "chevron")
    // At a large font or in a narrow window the title and its sentence need the whole width: the Open button goes under them.
    val crowded = androidx.compose.ui.platform.LocalDensity.current.fontScale >= 1.3f || androidx.compose.ui.platform.LocalConfiguration.current.screenWidthDp < 360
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
                if (!expanded && crowded) org.desklink.mobile.ui.compose.DeskTextButton(actLabel, act)
            }
            // Collapsed, one tap does the whole setup; open, the rows have their own buttons.
            if (!expanded && !crowded) org.desklink.mobile.ui.compose.DeskTextButton(actLabel, act)
            Icon(painterResource(R.drawable.sym_expand_more), contentDescription = null, tint = t.textDim, modifier = Modifier.size(22.dp).graphicsLayer { rotationZ = turn })
        }
        // How far along is the ring's to say, once.
        val spec = org.desklink.mobile.ui.compose.DeskLinkMotion
        androidx.compose.animation.AnimatedVisibility(
            expanded,
            enter = androidx.compose.animation.expandVertically(androidx.compose.animation.core.tween(spec.ms(spec.SLOW, reduced), easing = spec.emphasized)) + androidx.compose.animation.fadeIn(androidx.compose.animation.core.tween(spec.ms(spec.BASE, reduced))),
            exit = androidx.compose.animation.shrinkVertically(androidx.compose.animation.core.tween(spec.ms(spec.BASE, reduced), easing = spec.emphasized)) + androidx.compose.animation.fadeOut(androidx.compose.animation.core.tween(spec.ms(spec.EXIT, reduced))),
        ) { Column {
            // First, before the list: one tap for all of them (under six rows nobody saw it).
            if (left > 1) org.desklink.mobile.ui.compose.PrimaryButton(stringResource(R.string.setup_allow_all), onAllowAll, Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 4.dp))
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
        } }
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
