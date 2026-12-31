/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.ui.compose.screen.onboarding

import org.desklink.mobile.ui.compose.cardEdge
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.PrimaryButton
import org.desklink.mobile.ui.compose.DeskTextButton
import org.desklink.mobile.ui.compose.components.DeskBottomSheet
import org.desklink.mobile.ui.compose.screen.settings.PermissionRow
import org.desklink.mobile.ui.compose.screen.settings.actionLabel
import org.desklink.mobile.ui.compose.tokens

/** "N steps left" over Home: a ring and serif count, the missing permissions as rows with a pill action each, "Allow all" and "Not now". */
@Composable
internal fun SetupStepsSheet(rows: List<PermissionRow>, onAllowAll: () -> Unit, onDismiss: () -> Unit) {
    DeskBottomSheet(onDismiss) { SetupStepsContent(rows, onAllowAll, onDismiss) }
}

@Composable
internal fun SetupStepsContent(rows: List<PermissionRow>, onAllowAll: () -> Unit, onNotNow: () -> Unit) {
    val t = tokens
    // Every step listed counts, so the ring never says "1/7" beside "7 steps left".
    val listed = checklistRows(rows)
    val missing = finishSetupRows(rows)
    Column(Modifier.fillMaxWidth().verticalScroll(androidx.compose.foundation.rememberScrollState()).navigationBarsPadding().padding(start = 20.dp, end = 20.dp, bottom = 20.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
            if (listed.isNotEmpty()) ProgressRing(listed.size - missing.size, listed.size, Modifier.size(52.dp))
            Column {
                SerifHeadline(pluralStringResource(R.plurals.setup_steps_left, missing.size, missing.size), "", size = 30.sp)
                Text(stringResource(R.string.setup_sheet_sub), style = DeskLinkType.rowSummary, color = t.textDim)
            }
        }
        PrimaryButton(stringResource(R.string.setup_allow_all), onAllowAll, Modifier.fillMaxWidth())
        val shape = RoundedCornerShape(24.dp)
        Column(Modifier.fillMaxWidth().background(t.bg, shape).cardEdge(shape)) {
            missing.forEachIndexed { i, row ->
                Row(Modifier.heightIn(min = 64.dp).padding(horizontal = 16.dp, vertical = 12.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                    Box(Modifier.size(40.dp).background(t.surface, RoundedCornerShape(13.dp)).cardEdge(RoundedCornerShape(13.dp)).clearAndSetSemantics { }, contentAlignment = Alignment.Center) {
                        Icon(painterResource(row.icon), null, tint = t.text, modifier = Modifier.size(20.dp))
                    }
                    Column(Modifier.weight(1f)) {
                        Text(row.title, style = DeskLinkType.rowTitle, color = t.text)
                        Text(row.summary, style = DeskLinkType.meta, color = t.textDim)
                    }
                    org.desklink.mobile.ui.compose.StadiumButton(stringResource(row.actionLabel()), row.allow, Modifier, org.desklink.mobile.ui.compose.DeskButtonStyle.Primary, 48.dp, null, true)
                }
                if (i < missing.lastIndex) Box(Modifier.padding(start = 70.dp).fillMaxWidth().heightIn(max = 1.dp).background(t.hairline))
            }
        }
        DeskTextButton(stringResource(R.string.setup_not_now), onNotNow, Modifier.align(Alignment.CenterHorizontally))
    }
}

/** For the screenshot tests: the sheet's content without the modal around it. */
@Composable
internal fun SetupStepsContentForShot(rows: List<PermissionRow>) = SetupStepsContent(rows, {}, {})
