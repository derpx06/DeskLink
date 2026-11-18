/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.screen.home

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.components.SectionHeader
import org.desklink.mobile.ui.compose.components.SectionLabel
import org.desklink.mobile.ui.compose.tokens

/**
 * The end of Home: every feature for this computer, grouped, each with where it stands. Flat rows (no card, a hairline
 * between), a pill only where a step is pending. A row is one target: [onRow] gets the feature and its status
 * ([Everything.action] says what to do with it).
 */
@Composable
internal fun EverythingSection(state: HomeState, onRow: (Feature, FeatureStatus) -> Unit) {
    Column {
        SectionHeader(stringResource(R.string.everything_title))
        Text(
            stringResource(R.string.everything_subtitle, state.name),
            fontSize = 13.sp, lineHeight = 18.sp, color = tokens.textDim, modifier = Modifier.padding(start = 16.dp, end = 16.dp, bottom = 4.dp),
        )
        Everything.grouped.forEach { (group, features) ->
            SectionLabel(stringResource(group.title), Modifier.padding(top = 12.dp))
            features.forEachIndexed { i, f -> FeatureActionRow(f, state, divider = i < features.lastIndex, onRow) }
        }
    }
}
