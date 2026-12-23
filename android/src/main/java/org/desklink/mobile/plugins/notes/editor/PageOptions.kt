/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes.editor

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.components.DeskBottomSheet
import org.desklink.mobile.ui.compose.components.DeskFilterChip
import org.desklink.mobile.ui.compose.components.deskSwitchColors
import org.desklink.mobile.ui.compose.tokens
import org.desklink.mobile.ui.compose.washBrush

@androidx.annotation.StringRes
private fun coverName(n: String) = when (n) {
    "accent" -> R.string.nr_cover_accent; "sky" -> R.string.nr_cover_sky; "teal" -> R.string.nr_cover_teal; "leaf" -> R.string.nr_cover_leaf
    "sand" -> R.string.nr_cover_sand; "rose" -> R.string.nr_cover_rose; "violet" -> R.string.nr_cover_violet; else -> R.string.nr_cover_none
}

@androidx.annotation.StringRes
private fun fontName(n: String) = when (n) { "serif" -> R.string.nr_font_serif; "mono" -> R.string.nr_font_mono; else -> R.string.nr_font_sans }

/** The coloured band at the top of a page (a flat tint of the theme token with a soft wash over it). */
@Composable
fun CoverBanner(cover: String, modifier: Modifier = Modifier) {
    val t = tokens
    val colour = PageLook.coverColour(cover, t) ?: return
    Box(
        modifier.fillMaxWidth().heightIn(min = 96.dp).background(colour.copy(alpha = if (t.isDark) 0.45f else 0.55f), RoundedCornerShape(20.dp))
            .drawBehind { drawRect(brush = washBrush(colour, size)) }.semantics { contentDescription = "" },
    )
}

/** The page options sheet: icon, cover, font, small text and full width. [onChange] gets the meta field name and its new value. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun PageOptionsSheet(look: PageLook, onChange: (String, Any) -> Unit, onDismiss: () -> Unit) {
    val t = tokens
    DeskBottomSheet(onDismiss = onDismiss) {
        Column(Modifier.verticalScroll(rememberScrollState()).padding(horizontal = 20.dp, vertical = 4.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(stringResource(R.string.nr_page_options), style = DeskLinkType.rowTitle, color = t.text, modifier = Modifier.semantics { heading() })

            Section(R.string.nr_page_icon)
            FlowRow {
                val none = stringResource(R.string.nr_icon_none)
                Box(
                    Modifier.size(48.dp).clip(CircleShape).clickable(role = Role.Button, onClickLabel = none) { onChange("icon", "") }.semantics { contentDescription = none; selected = look.icon.isEmpty() },
                    contentAlignment = Alignment.Center,
                ) { Icon(painterResource(R.drawable.sym_close), null, tint = t.textDim, modifier = Modifier.size(22.dp)) }
                for (e in PageLook.ICONS) {
                    val on = look.icon == e
                    Box(
                        Modifier.size(48.dp).clip(CircleShape).clickable(role = Role.Button) { onChange("icon", e) }.semantics { selected = on }
                            .then(if (on) Modifier.background(t.accentContainer, CircleShape) else Modifier),
                        contentAlignment = Alignment.Center,
                    ) { Text(e, style = DeskLinkType.editorH2) }
                }
            }

            Section(R.string.nr_page_cover)
            FlowRow {
                for (c in PageLook.COVERS) {
                    val label = stringResource(coverName(c))
                    val on = look.cover == c
                    val colour = PageLook.coverColour(c, t)
                    Box(
                        Modifier.size(48.dp).clip(CircleShape).clickable(role = Role.Button, onClickLabel = label) { onChange("cover", c) }.semantics { contentDescription = label; selected = on },
                        contentAlignment = Alignment.Center,
                    ) {
                        Box(
                            Modifier.size(30.dp).background(colour ?: t.surface2, CircleShape).border(if (on) 3.dp else 1.dp, if (on) t.text else t.hairlineStrong, CircleShape),
                            contentAlignment = Alignment.Center,
                        ) { if (colour == null) Icon(painterResource(R.drawable.sym_close), null, tint = t.textDim, modifier = Modifier.size(14.dp)) }
                    }
                }
            }

            Section(R.string.nr_page_font)
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                for (f in PageLook.FONTS) DeskFilterChip(stringResource(fontName(f)), look.font == f, { onChange("font", f) })
            }

            SwitchRow(R.string.nr_page_small, look.small) { onChange("small", it) }
            SwitchRow(R.string.nr_page_full, look.full) { onChange("width", if (it) PageLook.FULL else "normal") }
        }
    }
}

@Composable
private fun Section(title: Int) {
    Text(stringResource(title), style = DeskLinkType.metaSmall, color = tokens.textFaint, modifier = Modifier.padding(top = 8.dp).semantics { heading() })
}

@Composable
private fun SwitchRow(label: Int, on: Boolean, onToggle: (Boolean) -> Unit) {
    Row(
        Modifier.fillMaxWidth().heightIn(min = 48.dp).toggleable(on, role = Role.Switch, onValueChange = onToggle),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(stringResource(label), style = DeskLinkType.rowTitle, color = tokens.text, modifier = Modifier.weight(1f))
        Switch(checked = on, onCheckedChange = null, colors = deskSwitchColors())
    }
}
