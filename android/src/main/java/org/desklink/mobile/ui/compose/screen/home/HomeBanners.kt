/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.screen.home

import androidx.compose.foundation.background
import androidx.compose.foundation.border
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
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.DeskLinkShape
import org.desklink.mobile.ui.compose.DeskTextButton
import org.desklink.mobile.ui.compose.tokens

/**
 * "Background keeps stopping": Android stopped DeskLink's service more than once this week, so the link drops with the screen off.
 * A quiet card (hairline, amber glyph only): Fix opens the maker's background setting, Not now stays away until the next stop.
 */
@Composable
internal fun ServiceStoppingBanner(onFix: () -> Unit, onDismiss: () -> Unit) {
    val t = tokens
    Column(
        Modifier.fillMaxWidth().background(t.surface, DeskLinkShape.banner).border(1.dp, t.hairline, DeskLinkShape.banner)
            .semantics { liveRegion = LiveRegionMode.Polite }.padding(start = 16.dp, top = 12.dp, end = 8.dp, bottom = 4.dp),
    ) {
        Row(horizontalArrangement = Arrangement.spacedBy(14.dp), verticalAlignment = Alignment.Top) {
            Icon(painterResource(R.drawable.sym_restart_alt), contentDescription = null, tint = t.amber, modifier = Modifier.padding(top = 2.dp).size(22.dp))
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(stringResource(R.string.home_stops_title), fontSize = 15.sp, lineHeight = 20.sp, fontWeight = FontWeight.SemiBold, color = t.text)
                Text(stringResource(R.string.home_stops_body), fontSize = 13.sp, lineHeight = 18.sp, color = t.textDim)
            }
        }
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
            DeskTextButton(stringResource(R.string.home_stops_dismiss), onDismiss)
            DeskTextButton(stringResource(R.string.home_stops_fix), onFix)
        }
    }
}
