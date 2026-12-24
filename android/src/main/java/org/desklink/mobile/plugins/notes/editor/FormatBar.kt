/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes.editor

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntRect
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Popup
import androidx.compose.ui.window.PopupPositionProvider
import androidx.compose.ui.window.PopupProperties
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.components.DeskBottomSheet
import org.desklink.mobile.ui.compose.components.DeskDialog
import org.desklink.mobile.ui.compose.components.DeskTextField
import org.desklink.mobile.ui.compose.components.DialogAction
import org.desklink.mobile.ui.compose.components.CappedFontScale
import org.desklink.mobile.ui.compose.components.glass
import org.desklink.mobile.ui.compose.tokens

/** Colour names in the order of the swatches; each name is a theme token in [rememberInlineColours], never a hex value. */
private val SWATCHES = InlineMarks.COLOURS

@androidx.annotation.StringRes
private fun colourName(n: String) = when (n) {
    "red" -> R.string.nr_colour_red; "orange" -> R.string.nr_colour_orange; "yellow" -> R.string.nr_colour_yellow
    "green" -> R.string.nr_colour_green; "blue" -> R.string.nr_colour_blue; else -> R.string.nr_colour_purple
}

/**
 * The formatting tools in one panel: marks, text colour, then link, clear formatting and the format painter. The floating bar over a
 * selection and the format sheet both show it, so a phone and a keyboard-less tablet get the same set.
 */
@Composable
fun FormatPanel(c: EditorController, modifier: Modifier = Modifier) {
    val on = c.activeMarks()
    val t = tokens
    val colours = rememberInlineColours()
    val activeColour = on.firstOrNull { it is Mark.Colour } as? Mark.Colour
    Column(modifier) {
        Row(Modifier.horizontalScroll(rememberScrollState())) {
            MarkButton(R.string.ne_tool_bold, R.string.ne_tip_bold, Mark.Bold in on, "B", FontWeight.ExtraBold) { c.mark(Mark.Bold) }
            MarkButton(R.string.ne_tool_italic, R.string.ne_tip_italic, Mark.Italic in on, "I", fontStyle = FontStyle.Italic) { c.mark(Mark.Italic) }
            MarkButton(R.string.ne_tool_underline, R.string.ne_tip_underline, Mark.Underline in on, "U", decoration = TextDecoration.Underline) { c.mark(Mark.Underline) }
            MarkButton(R.string.ne_tool_strike, R.string.ne_tip_strike, Mark.Strike in on, "S", decoration = TextDecoration.LineThrough) { c.mark(Mark.Strike) }
            MarkButton(R.string.ne_tool_highlight, R.string.ne_tip_highlight, Mark.Highlight in on, "H") { c.mark(Mark.Highlight) }
            MarkButton(R.string.nr_tool_code, R.string.nr_tip_code, Mark.Code in on, "</>") { c.mark(Mark.Code) }
        }
        Row(Modifier.horizontalScroll(rememberScrollState()).padding(top = 2.dp), verticalAlignment = Alignment.CenterVertically) {
            val none = stringResource(R.string.nr_colour_none)
            Box(
                Modifier.size(48.dp).clip(CircleShape).clickable(role = Role.Button, onClickLabel = none) { c.colour(null) }.semantics { contentDescription = none; selected = activeColour == null },
                contentAlignment = Alignment.Center,
            ) { Box(Modifier.size(26.dp).border(2.dp, t.textDim, CircleShape), contentAlignment = Alignment.Center) { Icon(painterResource(R.drawable.sym_close), null, tint = t.textDim, modifier = Modifier.size(14.dp)) } }
            for (n in SWATCHES) {
                val label = stringResource(colourName(n))
                val picked = activeColour?.name == n
                Box(
                    Modifier.size(48.dp).clip(CircleShape).clickable(role = Role.Button, onClickLabel = label) { c.colour(n) }.semantics { contentDescription = label; selected = picked },
                    contentAlignment = Alignment.Center,
                ) {
                    Box(Modifier.size(26.dp).background(colours.palette[n] ?: t.accent, CircleShape).border(if (picked) 3.dp else 1.dp, if (picked) t.text else t.hairlineStrong, CircleShape))
                }
            }
        }
        Row(Modifier.horizontalScroll(rememberScrollState())) {
            IconTool(R.string.nr_tool_link, R.string.nr_tip_link, R.drawable.sym_link, false) { c.openLink() }
            IconTool(R.string.nr_tool_clear, R.string.nr_tip_clear, R.drawable.sym_link_off, false) { c.clearFormat() }
            IconTool(R.string.nr_tool_painter, R.string.nr_tip_painter, R.drawable.sym_edit, c.painter != null) { c.paint() }
        }
    }
}

@Composable
private fun MarkButton(name: Int, tip: Int, on: Boolean, glyph: String, weight: FontWeight = FontWeight.Bold, fontStyle: FontStyle? = null, decoration: TextDecoration? = null, onClick: () -> Unit) {
    ToolButton(stringResource(name), stringResource(tip), on, onClick = onClick) { ink ->
        Text(glyph, style = DeskLinkType.rowTitle.copy(fontWeight = weight, fontStyle = fontStyle, textDecoration = decoration), color = ink, maxLines = 1)
    }
}

@Composable
private fun IconTool(name: Int, tip: Int, icon: Int, on: Boolean, onClick: () -> Unit) {
    ToolButton(stringResource(name), stringResource(tip), on, onClick = onClick) { ink -> Icon(painterResource(icon), null, tint = ink, modifier = Modifier.size(22.dp)) }
}

/**
 * The bar that floats next to a selection (below it, or above when there is no room), holding [FormatPanel]. It never takes focus, so
 * the selection stays. [layout] is the field's text layout for the selection's rectangle.
 */
@Composable
internal fun SelectionBar(c: EditorController, selection: androidx.compose.ui.text.TextRange, layout: TextLayoutResult?) {
    val density = LocalDensity.current
    val len = layout?.layoutInput?.text?.length ?: return
    val rect = remember(layout, selection) {
        layout?.let { l -> l.getBoundingBox((selection.max - 1).coerceIn(0, len - 1)) to l.getCursorRect(selection.min.coerceIn(0, len)) }
    } ?: return
    val gap = with(density) { 28.dp.toPx() }
    val margin = with(density) { 8.dp.roundToPx() }
    val pad = with(density) { 12.dp.toPx() }
    val provider = remember(rect) {
        object : PopupPositionProvider {
            override fun calculatePosition(anchorBounds: IntRect, windowSize: IntSize, layoutDirection: LayoutDirection, popupContentSize: IntSize): IntOffset {
                val x = (anchorBounds.left + rect.second.left).toInt().coerceIn(margin, maxOf(margin, windowSize.width - popupContentSize.width - margin))
                val below = (anchorBounds.top + rect.first.bottom + pad + gap).toInt()
                val above = (anchorBounds.top + rect.second.top + pad - gap).toInt() - popupContentSize.height
                val y = if (below + popupContentSize.height <= windowSize.height * 0.62f) below else above
                return IntOffset(x, y.coerceIn(margin, maxOf(margin, windowSize.height - popupContentSize.height - margin)))
            }
        }
    }
    val shape = RoundedCornerShape(16.dp)
    val t = tokens
    Popup(popupPositionProvider = provider, properties = PopupProperties(focusable = false, clippingEnabled = true)) {
        CappedFontScale(1f) {
            Box(Modifier.widthIn(max = 336.dp).background(t.raised, shape).glass(shape, strong = true).padding(4.dp)) { FormatPanel(c) }
        }
    }
}

/** The same panel as a bottom sheet, opened from the toolbar's Aa tool. */
@Composable
fun FormatSheetHost(c: EditorController) {
    if (!c.formatSheet) return
    DeskBottomSheet(onDismiss = { c.formatSheet = false }) {
        Text(stringResource(R.string.nr_tool_format), style = DeskLinkType.rowTitle, color = tokens.text, modifier = Modifier.padding(horizontal = 24.dp, vertical = 8.dp))
        FormatPanel(c, Modifier.padding(horizontal = 12.dp, vertical = 8.dp))
    }
}

/** The link prompt: an address to set, edit or (for an existing link) remove. */
@Composable
fun LinkPromptHost(c: EditorController, kept: androidx.compose.runtime.MutableState<ArrayList<Any?>?> = remember { mutableStateOf(null) }) {
    // Turned with the prompt open: the blocks have new keys, so the block's place and text, the selection and what was typed bring it back.
    remember(c) { kept.value?.let { c.reopenLink(it[0] as Int, it[1] as Int, it[2] as Int, it[3] as String?, it[5] as String) }; true }
    val p = c.linkPrompt ?: run { androidx.compose.runtime.SideEffect { kept.value = null }; return }
    var url by remember(p) { mutableStateOf(kept.value?.get(4) as String? ?: p.url.orEmpty()) }
    val at = c.state.blocks.indexOfFirst { it.key == p.key }
    val value = c.state.blocks.getOrNull(at)?.value
    androidx.compose.runtime.SideEffect { if (value != null) kept.value = arrayListOf(at, value.selection.start, value.selection.end, p.url, url, value.text) }
    DeskDialog(
        onDismissRequest = { c.finishLink(p, null) },
        title = stringResource(if (p.url == null) R.string.nr_link_add_title else R.string.nr_link_edit_title),
        confirm = DialogAction(stringResource(R.string.nr_link_apply), enabled = url.isNotBlank()) { c.finishLink(p, url.trim()) },
        dismiss = DialogAction(stringResource(R.string.cancel)) { c.finishLink(p, null) },
        extra = if (p.url != null) DialogAction(stringResource(R.string.nr_link_remove)) { c.finishLink(p, "") } else null,
        text = {
            DeskTextField(
                value = url, onValueChange = { url = it }, singleLine = true,
                placeholder = stringResource(R.string.nr_link_hint),
                keyboardOptions = androidx.compose.foundation.text.KeyboardOptions(keyboardType = androidx.compose.ui.text.input.KeyboardType.Uri),
            )
        },
    )
}
