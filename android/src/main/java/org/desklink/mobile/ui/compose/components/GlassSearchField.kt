/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.components

import org.desklink.mobile.ui.compose.DeskLinkFixed
import androidx.annotation.DrawableRes
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.BottomSheetDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.desklink.mobile.ui.compose.DeskLinkShape
import org.desklink.mobile.ui.compose.tokens

/**
 * The one search field of the app (Home's search and All actions, Notes, Terminals, Settings, the note editor's find):
 * flat and calm, an opaque pill with a hairline (a list card is a rounded box: the field must not read as one more), at
 * least 52 dp tall; a 20 dp magnifier (not with [magnifier] off: a tight bar needs the room for the words), the text at
 * 16 sp, the accent caret, a dim [placeholder], and a small round clear button (a 48 dp target) once something is typed.
 * Focused, the edge turns accent and thickens to 1.5 dp, and the magnifier takes the accent: no glass, no glow, no sheen.
 * TalkBack calls the field [label] (the placeholder by default: a placeholder is not a label once something is typed).
 * The IME's Search key puts the keyboard away and calls [onSearch].
 */
@Composable
fun GlassSearchField(
    value: String,
    onValueChange: (String) -> Unit,
    placeholder: String,
    clearLabel: String,
    modifier: Modifier = Modifier,
    focusRequester: FocusRequester? = null,
    onSearch: () -> Unit = {},
    label: String = placeholder,
    magnifier: Boolean = true,
) {
    val shape = SearchFieldShape
    val fontSize = 16.sp
    val t = tokens
    val keyboard = androidx.compose.ui.platform.LocalSoftwareKeyboardController.current
    var focused by androidx.compose.runtime.remember { androidx.compose.runtime.mutableStateOf(false) }
    val edge by androidx.compose.animation.animateColorAsState(
        if (focused) t.accent.copy(alpha = 0.75f) else t.hairline,
        androidx.compose.animation.core.tween(org.desklink.mobile.ui.compose.DeskLinkMotion.FAST), label = "search-edge",
    )
    Row(
        modifier.fillMaxWidth().heightIn(min = 52.dp)
            .background(t.surface, shape)
            .border(if (focused) 1.5.dp else 1.dp, edge, shape)
            .padding(start = 18.dp, end = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        if (magnifier) Icon(painterResource(org.desklink.mobile.R.drawable.sym_search), contentDescription = null, tint = if (focused) t.accentText else t.textDim, modifier = Modifier.size(20.dp))
        Box(Modifier.weight(1f), contentAlignment = Alignment.CenterStart) {
            // Two lines at large text: the hint is the field's purpose, not something to cut to "Search notes and sni...".
            if (value.isEmpty()) Text(placeholder, fontSize = fontSize, color = t.textDim, maxLines = if (androidx.compose.ui.platform.LocalDensity.current.fontScale > org.desklink.mobile.ui.compose.TextScale.LARGE) 2 else 1, overflow = TextOverflow.Ellipsis)
            BasicTextField(
                value = value,
                onValueChange = onValueChange,
                singleLine = true,
                textStyle = TextStyle(fontSize = fontSize, lineHeight = 22.sp, color = t.text),
                cursorBrush = SolidColor(t.accent),
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                // Search hides the keyboard: the results are what the person wants to see.
                keyboardActions = KeyboardActions(onSearch = { keyboard?.hide(); onSearch() }),
                // 48 dp tall with the text centred: the node a screen reader or a finger finds is the whole field, not one line.
                decorationBox = { inner -> Box(Modifier.fillMaxWidth().heightIn(min = 48.dp), contentAlignment = Alignment.CenterStart) { inner() } },
                modifier = Modifier.fillMaxWidth()
                    .onFocusChanged { focused = it.isFocused }
                    .semantics { contentDescription = label }
                    .then(if (focusRequester != null) Modifier.focusRequester(focusRequester) else Modifier),
            )
        }
        // A small filled disc in a 48 dp target: findable at a glance, quieter than a bare cross.
        if (value.isNotEmpty()) {
            Box(Modifier.size(48.dp).clip(CircleShape).clickable(role = Role.Button, onClickLabel = clearLabel) { onValueChange("") }, contentAlignment = Alignment.Center) {
                Box(Modifier.size(24.dp).background(t.fill, CircleShape), contentAlignment = Alignment.Center) {
                    Icon(painterResource(org.desklink.mobile.R.drawable.sym_close), contentDescription = clearLabel, tint = t.textDim, modifier = Modifier.size(14.dp))
                }
            }
        }
    }
}

// Not a percentage: at large text the field grows to two lines and keeps the same corners.
private val SearchFieldShape = RoundedCornerShape(26.dp)
