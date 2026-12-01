/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.screen.tabs

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.material3.minimumInteractiveComponentSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.MonoFamily
import org.desklink.mobile.ui.compose.tokens

// Small pieces shared by the Files, Notes and Terminals tabs only (kept here so the shared design system is not touched).
// ponytail: Fraunces is not bundled; the system serif stands in until the font ships.

/** The tab's title: a 40 sp serif, 500, tight tracking. */
@Composable
fun SerifTitle(text: String, modifier: Modifier = Modifier, size: Int = 40) {
    Text(
        text, style = TextStyle(fontFamily = FontFamily.Serif, fontWeight = FontWeight.Medium, fontSize = size.sp, lineHeight = (size + 4).sp, letterSpacing = (-0.03 * size).sp),
        color = tokens.text, maxLines = 2, overflow = TextOverflow.Ellipsis, modifier = modifier.semantics { heading() },
    )
}

/** "THIS WEEK": a mono 11 sp label, 1.2 sp apart, faint. */
@Composable
fun MicroLabel(text: String, modifier: Modifier = Modifier) {
    Text(text.uppercase(), style = DeskLinkType.monoSmall.copy(letterSpacing = 1.2.sp), color = tokens.textDim, modifier = modifier.semantics { heading() })
}

/** Rows on one surface: radius [radius], a 1 dp hairline round it; the rows bring their own dividers. */
@Composable
fun SurfaceGroup(modifier: Modifier = Modifier, radius: Int = 24, content: @Composable () -> Unit) {
    val shape = RoundedCornerShape(radius.dp)
    Column(modifier.fillMaxWidth().clip(shape).background(tokens.surface).border(1.dp, tokens.hairline, shape)) { content() }
}

/** The 46 dp pill search field: a surface-2 pill, a search glyph, the text at 15 sp and a clear button once something is typed. */
@Composable
fun PillSearchField(
    value: String, onValueChange: (String) -> Unit, placeholder: String, clearLabel: String,
    modifier: Modifier = Modifier, focusRequester: FocusRequester? = null,
) {
    val t = tokens
    val keyboard = androidx.compose.ui.platform.LocalSoftwareKeyboardController.current
    Row(
        modifier.fillMaxWidth().heightIn(min = 48.dp).clip(CircleShape).background(t.surface2).padding(start = 16.dp, end = 4.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Icon(painterResource(R.drawable.sym_search), contentDescription = null, tint = t.textDim, modifier = Modifier.size(20.dp))
        Box(Modifier.weight(1f), contentAlignment = Alignment.CenterStart) {
            if (value.isEmpty()) Text(placeholder, fontSize = 15.sp, color = t.textDim, maxLines = 1, overflow = TextOverflow.Ellipsis)
            BasicTextField(
                value, onValueChange, singleLine = true,
                textStyle = TextStyle(fontSize = 15.sp, lineHeight = 22.sp, color = t.text), cursorBrush = SolidColor(t.accent),
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search), keyboardActions = KeyboardActions(onSearch = { keyboard?.hide() }),
                decorationBox = { inner -> Box(Modifier.fillMaxWidth().heightIn(min = 48.dp), contentAlignment = Alignment.CenterStart) { inner() } },
                modifier = Modifier.fillMaxWidth().semantics { contentDescription = placeholder }
                    .then(if (focusRequester != null) Modifier.focusRequester(focusRequester) else Modifier),
            )
        }
        if (value.isNotEmpty()) {
            Box(Modifier.size(48.dp).clip(CircleShape).clickable(role = Role.Button, onClickLabel = clearLabel) { onValueChange("") }, contentAlignment = Alignment.Center) {
                Icon(painterResource(R.drawable.sym_close), contentDescription = clearLabel, tint = t.textDim, modifier = Modifier.size(20.dp))
            }
        }
    }
}

/** The mono date at the end of a row ("NOV 20"): 11 sp, dim. */
@Composable
fun MonoWhen(text: String, modifier: Modifier = Modifier, color: Color = tokens.textDim) {
    Text(text.uppercase(), style = TextStyle(fontFamily = MonoFamily, fontSize = 11.sp, lineHeight = 16.sp), color = color, maxLines = 1, modifier = modifier)
}

/** Tonal filter chips: 34 dp pills (48 dp targets), the chosen one in the accent container, the rest on surface-2; one row that scrolls sideways. */
@Composable
fun TonalChips(options: List<String>, selected: Int, onSelect: (Int) -> Unit, modifier: Modifier = Modifier) {
    val t = tokens
    Row(modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(0.dp)) {
        options.forEachIndexed { i, label ->
            val on = i == selected
            Box(
                Modifier.selectable(selected = on, role = Role.RadioButton, onClick = { onSelect(i) }).minimumInteractiveComponentSize().padding(horizontal = 4.dp),
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    label, style = DeskLinkType.chip.copy(fontSize = 14.sp, fontWeight = FontWeight.Medium), maxLines = 1,
                    color = if (on) t.onAccentContainer else t.textDim,
                    modifier = Modifier.heightIn(min = 34.dp).background(if (on) t.accentContainer else t.surface2, CircleShape).padding(horizontal = 16.dp, vertical = 6.dp),
                )
            }
        }
    }
}

/** The round accent "+" (44 dp visible, 48 dp target): a tap acts, a long press may choose. */
@OptIn(androidx.compose.foundation.ExperimentalFoundationApi::class)
@Composable
fun AccentPlus(description: String, onClick: () -> Unit, modifier: Modifier = Modifier, onLongClick: (() -> Unit)? = null, onLongClickLabel: String? = null) {
    val t = tokens
    Box(
        modifier.size(48.dp).combinedClickable(role = Role.Button, onLongClick = onLongClick, onLongClickLabel = onLongClickLabel, onClick = onClick)
            .semantics { contentDescription = description },
        contentAlignment = Alignment.Center,
    ) {
        Box(Modifier.size(44.dp).background(t.accent, CircleShape), contentAlignment = Alignment.Center) {
            Icon(painterResource(R.drawable.sym_add), contentDescription = null, tint = t.onAccent, modifier = Modifier.size(22.dp))
        }
    }
}

/**
 * A terminal session: a surface card (24 dp, hairline), a live dot, the name, the mono size at the end ([trailing] is the menu), and a
 * dark mono well (16 dp) with the last lines and a cursor. Colours of the well are the terminal tokens. [footer] sits under the well.
 */
@Composable
fun SessionCard(
    name: String, meta: String, live: Boolean, lines: List<String>, emptyHint: String, selected: Boolean,
    onClick: () -> Unit, trailing: @Composable () -> Unit, footer: @Composable () -> Unit, modifier: Modifier = Modifier,
) {
    val t = tokens
    val shape = RoundedCornerShape(24.dp)
    Column(
        modifier.fillMaxWidth().clip(shape).background(t.surface).border(if (selected) 2.dp else 1.dp, if (selected) t.accent else t.hairline, shape)
            .selectable(selected = selected, role = Role.Button, onClick = onClick),
    ) {
        Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).padding(start = 16.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            Box(Modifier.size(8.dp).background(if (live) t.mintText else t.textFaint, CircleShape))
            Text(name, style = DeskLinkType.rowTitle.copy(fontWeight = FontWeight.SemiBold), color = t.text, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
            Text(meta, style = TextStyle(fontFamily = MonoFamily, fontSize = 11.sp, lineHeight = 16.sp), color = t.textDim, maxLines = 1)
            trailing()
        }
        val well = RoundedCornerShape(16.dp)
        Column(Modifier.padding(start = 10.dp, end = 10.dp, bottom = 10.dp).fillMaxWidth().background(org.desklink.mobile.ui.compose.DeskLinkFixed.termBg, well).padding(horizontal = 14.dp, vertical = 12.dp)) {
            if (lines.isEmpty()) Text(emptyHint, style = DeskLinkType.monoPreview, color = org.desklink.mobile.ui.compose.DeskLinkFixed.termFg.copy(alpha = 0.6f), maxLines = 1, overflow = TextOverflow.Ellipsis)
            lines.takeLast(2).forEach { line ->
                Text(
                    org.desklink.mobile.ui.compose.components.termLine(org.desklink.mobile.ui.compose.ltrRun(line)),
                    style = DeskLinkType.monoPreview.copy(fontSize = 12.sp, lineHeight = 19.sp), color = org.desklink.mobile.ui.compose.DeskLinkFixed.termFg,
                    maxLines = 1, softWrap = false, overflow = TextOverflow.Ellipsis,
                )
            }
        }
        Box(Modifier.padding(start = 12.dp, end = 12.dp, bottom = 10.dp)) { Column { footer() } }
    }
}
