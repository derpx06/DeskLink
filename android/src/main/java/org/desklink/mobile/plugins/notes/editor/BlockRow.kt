/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes.editor

import android.content.ClipData
import android.content.ClipboardManager
import android.os.PersistableBundle
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.focusable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.hoverable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsHoveredAsState
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.editableText
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.runtime.withFrameNanos
import org.desklink.mobile.R
import org.desklink.mobile.plugins.notes.editor.Block.Callout
import org.desklink.mobile.plugins.notes.editor.Block.Code
import org.desklink.mobile.plugins.notes.editor.Block.Divider
import org.desklink.mobile.plugins.notes.editor.Block.Heading
import org.desklink.mobile.plugins.notes.editor.Block.Bullet
import org.desklink.mobile.plugins.notes.editor.Block.Numbered
import org.desklink.mobile.plugins.notes.editor.Block.Paragraph
import org.desklink.mobile.plugins.notes.editor.Block.Quote
import org.desklink.mobile.plugins.notes.editor.Block.Todo
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.MonoFamily
import org.desklink.mobile.ui.compose.tokens

@Composable
private fun rememberInlineColours(): InlineColours {
    val t = tokens
    return remember(t) {
        InlineColours(
            faint = t.textFaint, accent = t.accentText, codeBg = t.surface2, highlight = t.amber.copy(alpha = 0.35f), mono = MonoFamily,
            palette = mapOf("red" to t.red, "orange" to t.amber, "yellow" to t.hue.sand, "green" to t.mintText, "blue" to t.hue.sky, "purple" to t.hue.violet),
        )
    }
}

private fun calloutIcon(kind: String) = when (kind) {
    "tip" -> R.drawable.sym_check_circle
    "warning" -> R.drawable.sym_warning
    "important" -> R.drawable.sym_notifications_active
    else -> R.drawable.sym_info
}

/** One editor row: gutter marker (bullet, number, checkbox, quote bar, callout icon), the field, and the block handle. */
@Composable
internal fun BlockRow(c: EditorController, s: BlockState, index: Int, number: Int?, dragHandle: Modifier, modifier: Modifier = Modifier) {
    val t = tokens
    val b = s.current
    val state = c.state
    val req = remember { FocusRequester() }
    var hasFocus by remember { mutableStateOf(false) }
    var layout by remember { mutableStateOf<TextLayoutResult?>(null) }
    val hover = remember { MutableInteractionSource() }
    val hovered by hover.collectIsHoveredAsState()
    LaunchedEffect(c.focusTarget) {
        if (c.focusTarget == s.key) {
            c.focusTarget = null
            repeat(3) { n -> if (runCatching { req.requestFocus() }.getOrDefault(false)) return@LaunchedEffect else if (n < 2) withFrameNanos { } }
        }
    }
    val colours = rememberInlineColours()
    val raw = b.isMultiLine || b is Divider
    val inner = if (raw) VisualTransformation.None else remember(colours) { InlineTransformation(true, colours) }
    val vt = remember(inner) { SentinelTransformation(inner) }
    // Bumped when the engine refused or ignored a field change, so the field is shown the engine's value again.
    var tick by remember { mutableIntStateOf(0) }
    val shown = remember(s.value, tick) { Sentinel.show(s.value) }
    val clipboard = LocalClipboardManager.current
    val cleanClipboard = remember(clipboard) { CleanClipboard(clipboard) }
    val up = stringResource(R.string.ne_move_up)
    val down = stringResource(R.string.ne_move_down)
    val count = state.blocks.size
    val actions = listOf(
        CustomAccessibilityAction(up) { c.apply(state.moveUp(s.key)) !is EditResult.NoOp },
        CustomAccessibilityAction(down) { c.apply(state.moveDown(s.key)) !is EditResult.NoOp },
    )
    val showHandle = !c.readOnly && (hasFocus || hovered || c.reorder)
    val focusMod = Modifier.focusRequester(req).onFocusChanged { hasFocus = it.isFocused || it.hasFocus; if (hasFocus) c.focused = s.key }

    // An attachment line (notes-att-v1) is drawn as a card; its text stays an ordinary paragraph line, so nothing is lost on a peer that does not know it.
    val attRef = if (b is Paragraph) org.desklink.mobile.plugins.notes.att.AttRef.parse(b.text) else null
    val attEnv = c.att
    if (attRef != null && attEnv != null) {
        Row(modifier.fillMaxWidth().hoverable(hover), verticalAlignment = Alignment.CenterVertically) {
            org.desklink.mobile.plugins.notes.att.AttachmentRow(attEnv, attRef, c.readOnly, Modifier.weight(1f), actions)
            Handle(c, s, index, count, showHandle, dragHandle, emptyParagraph = false)
        }
        return
    }

    if (b is Divider) {
        val label = stringResource(R.string.ne_slash_divider)
        Row(
            modifier.fillMaxWidth().hoverable(hover).heightIn(min = 48.dp).then(focusMod).focusable()
                .onPreviewKeyEvent { c.onKey(s.key, it, null) }
                .pointerInput(Unit) { detectTapGestures { runCatching { req.requestFocus() } } }
                .semantics { contentDescription = label; customActions = actions },
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Box(Modifier.weight(1f).heightIn(min = if (hasFocus) 3.dp else 1.dp).background(if (hasFocus) t.accent else t.hairlineStrong))
            Handle(c, s, index, count, showHandle, dragHandle, emptyParagraph = false)
        }
        return
    }

    val level = b.listLevel
    val checked = (b as? Todo)?.checked == true
    val base: TextStyle = when {
        b is Heading -> when (b.level) { 1 -> DeskLinkType.editorH1; 2 -> DeskLinkType.editorH2; else -> DeskLinkType.editorH3 }
        raw -> DeskLinkType.editorCode
        else -> DeskLinkType.editorText
    }
    val ink = when {
        b is Code -> t.terminalFg
        checked -> t.textDim
        b is Quote -> t.textDim
        else -> t.text
    }
    val style = base.copy(color = ink, textDecoration = if (checked) TextDecoration.LineThrough else null)
    val barColour = t.accent
    val shape = RoundedCornerShape(12.dp)
    val container: Modifier = when {
        b is Code -> Modifier.background(t.terminalBg, shape).padding(start = 12.dp)
        b is Callout -> Modifier.background(t.accentContainer.copy(alpha = if (t.isDark) 0.35f else 0.55f), shape)
        raw -> Modifier.background(t.surface2, shape).padding(start = 12.dp)
        b is Quote -> Modifier.drawBehind {
            val w = 3.dp.toPx()
            val x = if (layoutDirection == LayoutDirection.Rtl) size.width - w else 0f
            drawRect(barColour, Offset(x, 6.dp.toPx()), Size(w, size.height - 12.dp.toPx()))
        }
        else -> Modifier
    }
    val first = index == 0 && state.blocks.size == 1
    val hint = when {
        b !is Paragraph -> null
        hasFocus -> stringResource(R.string.ne_hint_slash)
        first -> stringResource(R.string.notes_body_hint)
        else -> null
    }
    val emptyLabel = stringResource(R.string.notes_body_hint)
    val slash = if (hasFocus) c.slash(s.key) else null

    // An unfocused empty paragraph takes a compact row; its field still measures 48 dp (touch target, semantics) and the
    // row clips the layout height around it, centred.
    val compact = b is Paragraph && s.value.text.isEmpty() && !hasFocus && !first
    val compactPx = with(androidx.compose.ui.platform.LocalDensity.current) { 32.dp.roundToPx() }
    val squeeze = if (compact) Modifier.layout { m, cs ->
        val p = m.measure(cs)
        val h = minOf(p.height, compactPx)
        layout(p.width, h) { p.place(0, (h - p.height) / 2) }
    } else Modifier
    Row(
        modifier.then(squeeze).fillMaxWidth().hoverable(hover).padding(start = (level * 20).dp).then(container),
        verticalAlignment = Alignment.Top,
    ) {
        when (b) {
            is Bullet -> Marker { Text(if (level % 2 == 0) "•" else "◦", style = DeskLinkType.editorText, color = t.textDim) }
            is Numbered -> Marker(36.dp) { Text("${number ?: b.number}.", style = DeskLinkType.editorText, color = t.textDim) }
            is Todo -> {
                val on = stringResource(R.string.ne_check_on)
                val off = stringResource(R.string.ne_check_off)
                Box(
                    Modifier.size(48.dp).toggleable(checked, enabled = !c.readOnly, role = Role.Checkbox) { c.apply(state.toggleTodo(s.key)) }
                        .semantics { contentDescription = if (checked) on else off },
                    contentAlignment = Alignment.Center,
                ) {
                    Box(
                        Modifier.size(22.dp).background(if (checked) t.accent else t.accent.copy(alpha = 0f), CircleShape).border(2.dp, if (checked) t.accent else t.textDim, CircleShape),
                        contentAlignment = Alignment.Center,
                    ) { if (checked) Icon(painterResource(R.drawable.sym_check_circle), null, tint = t.onAccent, modifier = Modifier.size(22.dp)) }
                }
            }
            is Quote -> Box(Modifier.width(14.dp))
            is Callout -> Box(Modifier.width(44.dp).heightIn(min = 48.dp), contentAlignment = Alignment.Center) {
                Icon(painterResource(calloutIcon(b.kind)), null, tint = t.accentText, modifier = Modifier.size(22.dp))
            }
            else -> Unit
        }
        Box(Modifier.weight(1f)) {
            CompositionLocalProvider(LocalClipboardManager provides cleanClipboard) {
            BasicTextField(
                value = shown,
                onValueChange = { n ->
                    val clean = Sentinel.strip(n)
                    // Backspace at the start from a soft keyboard: the sentinel went and the text is otherwise as it was.
                    if (Sentinel.CHAR !in n.text && clean.text == s.value.text && !c.readOnly) c.onSentinelDeleted(s.key) else c.onValue(s.key, clean)
                    if (state.blocks.firstOrNull { it.key == s.key }?.value == s.value) tick++
                },
                readOnly = c.readOnly,
                textStyle = style,
                cursorBrush = SolidColor(if (b is Code) t.terminalFg else t.accent),
                visualTransformation = vt,
                keyboardOptions = KeyboardOptions(capitalization = if (raw) KeyboardCapitalization.None else KeyboardCapitalization.Sentences),
                onTextLayout = { layout = it },
                decorationBox = { inner ->
                    Box(Modifier.padding(vertical = if (b is Heading) 8.dp else 12.dp).padding(end = 4.dp), contentAlignment = Alignment.CenterStart) {
                        if (hint != null && s.value.text.isEmpty()) Text(hint, style = style.copy(color = t.textDim, textDecoration = null))
                        inner()
                    }
                },
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).then(focusMod)
                    .onPreviewKeyEvent { c.onKey(s.key, it, layout) }
                    .semantics {
                        customActions = actions
                        contentDescription = hint ?: emptyLabel
                        editableText = AnnotatedString(s.value.text)
                    },
            )
            }
            if (slash != null) SlashPopup(c, s.key, slash, layout)
        }
        if (b is Code) CopyButton(s.value.text)
        Handle(c, s, index, count, showHandle, dragHandle, emptyParagraph = b is Paragraph && s.value.text.isEmpty() && hasFocus)
    }
}

@Composable
private fun Marker(width: androidx.compose.ui.unit.Dp = 28.dp, content: @Composable () -> Unit) {
    Box(Modifier.width(width).padding(top = 12.dp).heightIn(min = 24.dp), contentAlignment = Alignment.TopCenter) { content() }
}

/** Copies a code block with the sensitive-content flag, so the clipboard preview does not show it on Android 13+. */
@Composable
private fun CopyButton(text: String) {
    val context = LocalContext.current
    val t = tokens
    val label = stringResource(R.string.ne_copy_code)
    IconButton(
        onClick = {
            val clip = ClipData.newPlainText(label, text)
            clip.description.extras = PersistableBundle().apply { putBoolean("android.content.extra.IS_SENSITIVE", true) }
            context.getSystemService(ClipboardManager::class.java)?.setPrimaryClip(clip)
        },
        modifier = Modifier.size(48.dp),
    ) { Icon(painterResource(R.drawable.sym_content_copy), contentDescription = label, tint = t.terminalFg, modifier = Modifier.size(20.dp)) }
}

/** The 48 dp trailing slot: '+' on an empty focused paragraph, otherwise the drag handle with its menu (move, reorder mode, delete). */
@Composable
private fun Handle(c: EditorController, s: BlockState, index: Int, count: Int, visible: Boolean, dragHandle: Modifier, emptyParagraph: Boolean) {
    val t = tokens
    Box(Modifier.size(48.dp), contentAlignment = Alignment.Center) {
        if (!visible) return@Box
        if (emptyParagraph) {
            val add = stringResource(R.string.ne_tool_add)
            IconButton(onClick = { c.plus() }, modifier = Modifier.size(48.dp)) { Icon(painterResource(R.drawable.sym_add), contentDescription = add, tint = t.textDim) }
            return@Box
        }
        var open by remember { mutableStateOf(false) }
        val name = stringResource(R.string.ne_block_options)
        IconButton(onClick = { open = true }, modifier = Modifier.size(48.dp).then(dragHandle).semantics { contentDescription = name }) {
            Icon(painterResource(R.drawable.sym_swap_vert), null, tint = t.textDim)
        }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            DropdownMenuItem(text = { Text(stringResource(R.string.ne_move_up)) }, enabled = index > 0, onClick = { open = false; c.apply(c.state.moveUp(s.key)) })
            DropdownMenuItem(text = { Text(stringResource(R.string.ne_move_down)) }, enabled = index < count - 1, onClick = { open = false; c.apply(c.state.moveDown(s.key)) })
            DropdownMenuItem(
                text = { Text(stringResource(if (c.reorder) R.string.ne_reorder_off else R.string.ne_reorder_on)) },
                onClick = { open = false; c.reorder = !c.reorder },
            )
            DropdownMenuItem(text = { Text(stringResource(R.string.ne_block_delete)) }, onClick = { open = false; c.apply(c.state.deleteBlock(s.key)) })
        }
    }
}
