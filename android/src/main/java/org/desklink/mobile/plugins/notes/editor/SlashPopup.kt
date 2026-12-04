/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes.editor

import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.disabled
import androidx.compose.ui.semantics.heading
import androidx.compose.runtime.remember
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntRect
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Popup
import androidx.compose.ui.window.PopupPositionProvider
import androidx.compose.ui.window.PopupProperties
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.navigationBars
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.LocalReducedMotion
import org.desklink.mobile.ui.compose.components.glass
import org.desklink.mobile.ui.compose.tokens

/** The strings of a slash item (its id names them; the engine's [SlashItem] carries no text). */
@StringRes
internal fun slashName(id: String): Int = when (id) {
    "heading1" -> R.string.ne_slash_heading1; "heading2" -> R.string.ne_slash_heading2; "heading3" -> R.string.ne_slash_heading3
    "bullet" -> R.string.ne_slash_bullet; "numbered" -> R.string.ne_slash_numbered; "todo" -> R.string.ne_slash_todo
    "quote" -> R.string.ne_slash_quote; "code" -> R.string.ne_slash_code; "divider" -> R.string.ne_slash_divider
    "callout" -> R.string.ne_slash_callout; "table" -> R.string.ne_slash_table; "toggle" -> R.string.ne_slash_toggle
    "callout_tip" -> R.string.nr_slash_callout_tip; "callout_warning" -> R.string.nr_slash_callout_warning; "callout_danger" -> R.string.nr_slash_callout_danger
    "linknote" -> R.string.nr_slash_linknote; "date" -> R.string.nr_slash_date; "datepick" -> R.string.nr_slash_datepick
    "image" -> R.string.ne_slash_image; "camera" -> R.string.att_slash_camera; else -> R.string.ne_slash_file
}

@StringRes
internal fun slashHint(id: String): Int = when (id) {
    "heading1" -> R.string.ne_slash_heading1_hint; "heading2" -> R.string.ne_slash_heading2_hint; "heading3" -> R.string.ne_slash_heading3_hint
    "bullet" -> R.string.ne_slash_bullet_hint; "numbered" -> R.string.ne_slash_numbered_hint; "todo" -> R.string.ne_slash_todo_hint
    "quote" -> R.string.ne_slash_quote_hint; "code" -> R.string.ne_slash_code_hint; "divider" -> R.string.ne_slash_divider_hint
    "callout" -> R.string.ne_slash_callout_hint; "table" -> R.string.ne_slash_table_hint; "toggle" -> R.string.ne_slash_toggle_hint
    "callout_tip" -> R.string.nr_slash_callout_tip_hint; "callout_warning" -> R.string.nr_slash_callout_warning_hint; "callout_danger" -> R.string.nr_slash_callout_danger_hint
    "linknote" -> R.string.nr_slash_linknote_hint; "date" -> R.string.nr_slash_date_hint; "datepick" -> R.string.nr_slash_datepick_hint
    "image" -> R.string.ne_slash_image_hint; "camera" -> R.string.att_slash_camera_hint; else -> R.string.ne_slash_file_hint
}

/** A drawable for the item or, without one, the letters that stand for it. */
private fun slashFace(id: String): Pair<Int?, String> = when (id) {
    "heading1" -> null to "H1"; "heading2" -> null to "H2"; "heading3" -> null to "H3"
    "bullet" -> null to "•"; "numbered" -> null to "1."; "quote" -> null to "“"; "divider" -> null to "—"
    "todo" -> R.drawable.sym_check_circle to ""; "code" -> R.drawable.sym_terminal to ""; "callout" -> R.drawable.sym_info to ""
    "table" -> R.drawable.sym_description to ""; "toggle" -> R.drawable.sym_expand_more to ""
    "callout_tip" -> R.drawable.sym_check_circle to ""; "callout_warning" -> R.drawable.sym_warning to ""; "callout_danger" -> R.drawable.sym_stop_circle to ""
    "linknote" -> null to "[[ ]]"; "date" -> null to "📅"; "datepick" -> null to "📅"
    "image" -> R.drawable.sym_image to ""; "camera" -> R.drawable.ic_stroke_camera to ""; else -> R.drawable.sym_upload_file to ""
}

private val RowHeight = 48.dp
private val MaxHeight = 264.dp

/**
 * The slash menu: a glass popup next to the caret (below it, or above when the keyboard or the window edge is in the way),
 * kept inside the window. It never takes focus: typing carries on in the field, which also handles Up/Down/Enter/Esc for it.
 */
@Composable
internal fun SlashPopup(c: EditorController, key: Long, q: SlashQuery, layout: TextLayoutResult?) {
    val items = c.slashItems(key, q)
    if (items.isEmpty()) return
    val density = LocalDensity.current
    val imeBottom = WindowInsets.ime.getBottom(density)
    val navBottom = WindowInsets.navigationBars.getBottom(density)
    // The toolbar sits above the keyboard on a phone: keep clear of it too.
    val reserve = maxOf(imeBottom, navBottom) + with(density) { 64.dp.roundToPx() }
    val caret = remember(layout, q.end) {
        layout?.let { l -> l.getCursorRect(q.end.coerceIn(0, l.layoutInput.text.length)) }
    }
    val pad = with(density) { 12.dp.toPx() }
    val gap = with(density) { 6.dp.toPx() }
    val margin = with(density) { 8.dp.roundToPx() }
    val provider = remember(caret, reserve) {
        object : PopupPositionProvider {
            override fun calculatePosition(anchorBounds: IntRect, windowSize: IntSize, layoutDirection: LayoutDirection, popupContentSize: IntSize): IntOffset {
                val left = (caret?.left ?: 0f).toInt()
                val top = (caret?.top ?: 0f) + pad
                val bottom = (caret?.bottom ?: 0f) + pad
                val x = (anchorBounds.left + left).coerceIn(margin, maxOf(margin, windowSize.width - popupContentSize.width - margin))
                val below = anchorBounds.top + bottom + gap
                val limit = windowSize.height - reserve
                val y = if (below + popupContentSize.height <= limit) below.toInt() else (anchorBounds.top + top - gap - popupContentSize.height).toInt()
                return IntOffset(x, y.coerceIn(margin, maxOf(margin, limit - popupContentSize.height)))
            }
        }
    }
    val t = tokens
    val shape = RoundedCornerShape(16.dp)
    val selected = c.slashIndex.coerceIn(0, items.lastIndex)
    val list = rememberLazyListState()
    val reduced = LocalReducedMotion.current
    // The list holds a header per section too: the selected row's position is its index plus the headers above it.
    val listIndex = remember(items, selected) {
        val g = SlashMenu.groupOf(items[selected])
        val sections = SlashMenu.grouped(items)
        val gi = sections.indexOfFirst { it.first == g }
        // The first row of a section scrolls its header into view with it.
        (selected + gi + 1).let { i -> if (sections[gi].second.first() == items[selected]) i - 1 else i }
    }
    LaunchedEffect(listIndex) { if (reduced) list.scrollToItem(listIndex) else list.animateScrollToItem(listIndex) }
    Popup(popupPositionProvider = provider, properties = PopupProperties(focusable = false, clippingEnabled = true)) {
        Column(Modifier.width(280.dp).background(t.raised, shape).glass(shape, strong = true).padding(vertical = 4.dp)) {
            val sections = remember(items) { SlashMenu.grouped(items) }
            val labels = sections.map { stringResource(groupName(it.first)) }
            // Rows in the order of [items] (they are already grouped); a header stands before the first row of its section.
            LazyColumn(Modifier.heightIn(max = MaxHeight), state = list) {
                var flat = 0
                sections.forEachIndexed { gi, (group, rows) ->
                    val label = labels[gi]
                    item(key = "g-$group") { SlashHeader(label) }
                    rows.forEach { item ->
                        val i = flat++
                        item(key = item.id) { SlashRow(item, i == selected) { c.pick(key, item) } }
                    }
                }
            }
        }
    }
}

@StringRes
private fun groupName(g: String) = when (g) { "basic" -> R.string.nr_group_basic; "advanced" -> R.string.nr_group_advanced; else -> R.string.nr_group_media }

@Composable
private fun SlashHeader(label: String) {
    Text(
        label, style = DeskLinkType.metaSmall, color = tokens.textFaint,
        modifier = Modifier.fillMaxWidth().padding(start = 16.dp, top = 8.dp, bottom = 2.dp).semantics { heading() },
    )
}

@Composable
private fun SlashRow(item: SlashItem, selected: Boolean, onPick: () -> Unit) {
    val t = tokens
    val name = stringResource(slashName(item.id))
    val soon = stringResource(R.string.ne_slash_soon)
    val hint = if (item.enabled) stringResource(slashHint(item.id)) else soon
    val ink = if (item.enabled) t.text else t.textFaint
    val (icon, letters) = slashFace(item.id)
    val base = Modifier.fillMaxWidth().heightIn(min = RowHeight).background(if (selected && item.enabled) t.accentContainer else t.accentContainer.copy(alpha = 0f))
    Row(
        if (item.enabled) base.clickable(onClick = onPick) else base.semantics { disabled(); contentDescription = "$name, $soon" },
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.size(48.dp), contentAlignment = Alignment.Center) {
            if (icon != null) Icon(painterResource(icon), null, tint = ink, modifier = Modifier.size(22.dp))
            else Text(letters, style = DeskLinkType.chip, color = ink, maxLines = 1)
        }
        Column(Modifier.weight(1f).padding(end = 12.dp, top = 4.dp, bottom = 4.dp)) {
            Text(name, style = DeskLinkType.rowTitle, color = ink)
            Text(hint, style = DeskLinkType.metaSmall, color = t.textDim)
        }
    }
}
