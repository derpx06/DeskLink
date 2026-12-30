/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.screen.home

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.heightIn
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.ui.unit.dp
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.components.glass
import org.desklink.mobile.ui.compose.DeskTextButton
import org.desklink.mobile.ui.compose.tokens

/**
 * "Background keeps stopping": Android stopped DeskLink's service more than once this week, so the link drops with the screen off.
 * A quiet card (hairline, accent glyph only): Fix opens the maker's background setting, Not now stays away until the next stop.
 */
@Composable
internal fun ServiceStoppingBanner(onFix: () -> Unit, onDismiss: () -> Unit) {
    val t = tokens
    Column(
        Modifier.fillMaxWidth().glass(RoundedCornerShape(20.dp))
            .semantics { liveRegion = LiveRegionMode.Polite }.padding(start = 16.dp, top = 12.dp, end = 8.dp, bottom = 4.dp),
    ) {
        Row(horizontalArrangement = Arrangement.spacedBy(14.dp), verticalAlignment = Alignment.Top) {
            Icon(painterResource(R.drawable.sym_restart_alt), contentDescription = null, tint = t.accentText, modifier = Modifier.padding(top = 2.dp).size(22.dp))
            Column(Modifier.weight(1f).padding(end = 8.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(stringResource(R.string.home_stops_title), style = DeskLinkType.cardTitle, color = t.text)
                Text(stringResource(R.string.home_stops_body), style = DeskLinkType.meta, color = t.textDim)
            }
        }
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
            DeskTextButton(stringResource(R.string.home_stops_dismiss), onDismiss)
            DeskTextButton(stringResource(R.string.home_stops_fix), onFix)
        }
    }
}
