/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.components

import androidx.annotation.DrawableRes
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.DeskLinkShape
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.tokens

/** A 1 dp hairline between flat rows, [start] in from the page edge (the width of a row's glyph and gap) and 16 dp short of the end. */
@Composable
fun FlatDivider(modifier: Modifier = Modifier, start: Dp = 16.dp) {
    Box(modifier.fillMaxWidth().padding(start = start, end = 16.dp).height(1.dp).background(tokens.hairline))
}

/** "1  Open DeskLink on your computer": a 28 dp tonal number and the words, flat on the page (the welcome and the glance). */
@Composable
fun StepRow(number: Int, text: String, modifier: Modifier = Modifier) {
    val t = tokens
    val spoken = stringResource(R.string.ob_glance_step_number, number)
    Row(modifier.fillMaxWidth().semantics(mergeDescendants = true) {}, verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(16.dp)) {
        Box(Modifier.size(28.dp).background(t.accentContainer, CircleShape).clearAndSetSemantics { contentDescription = spoken }, contentAlignment = Alignment.Center) {
            // The number does not grow with the system font (the circle would turn into an egg); TalkBack hears it from the row.
            Text("$number", fontSize = with(androidx.compose.ui.platform.LocalDensity.current) { 13.dp.toSp() }, fontWeight = FontWeight.SemiBold, color = t.onAccentContainer)
        }
        Text(text, style = DeskLinkType.rowSummary.copy(fontSize = 15.sp, lineHeight = 21.sp), color = t.text, modifier = Modifier.weight(1f))
    }
}

/**
 * The head of a sheet or a dialog: a 52 dp tonal tile with its glyph ([warning] makes it amber), the [title] (22 sp) and one
 * dim [subtitle] line. The words sit beside the tile and keep the whole width at a large font, where the tile drops out.
 */
@Composable
fun SheetHeader(@DrawableRes icon: Int, title: String, subtitle: String? = null, modifier: Modifier = Modifier, warning: Boolean = false) {
    val t = tokens
    val big = androidx.compose.ui.platform.LocalDensity.current.fontScale > org.desklink.mobile.ui.compose.TextScale.LARGE
    Row(modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(16.dp)) {
        if (!big) Box(
            Modifier.size(52.dp).background(if (warning) t.coralContainer else t.accentContainer, DeskLinkShape.card).clearAndSetSemantics { },
            contentAlignment = Alignment.Center,
        ) { Icon(painterResource(icon), contentDescription = null, tint = if (warning) t.coralText else t.onAccentContainer, modifier = Modifier.size(26.dp)) }
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(title, fontSize = 22.sp, lineHeight = 28.sp, fontWeight = FontWeight.SemiBold, color = t.text, modifier = Modifier.semantics { heading() })
            if (subtitle != null) Text(subtitle, style = DeskLinkType.rowSummary, color = t.textDim)
        }
    }
}
