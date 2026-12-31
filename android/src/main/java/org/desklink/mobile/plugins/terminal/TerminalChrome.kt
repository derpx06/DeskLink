/*
 * SPDX-License-Identifier: GPL-3.0-or-later
 */
package org.desklink.mobile.plugins.terminal

import org.desklink.mobile.ui.compose.DeskLinkType
import android.view.HapticFeedbackConstants
import android.view.KeyEvent
import androidx.annotation.DrawableRes
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.waitForUpOrCancellation
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Button
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import org.desklink.mobile.ui.compose.pressable
import org.desklink.mobile.ui.compose.pressScale
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.draw.drawWithContent
import org.desklink.mobile.ui.compose.DarkTokens
import org.desklink.mobile.ui.compose.tokens
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.launch
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.MonoFamily
import org.desklink.mobile.ui.compose.components.PresenceDot
import org.desklink.mobile.webrtc.terminal.TerminalClientState
import org.desklink.mobile.webrtc.terminal.TerminalSessionState

// The terminal screen's own pieces (session tabs, snippet chips, compose bar, key bar), shared with the screenshot harness.

// The terminal screen is dark in both themes (the design's terminal black): its colours are the dark tokens, never the light theme's.
// A dark theme's own tokens (the high-contrast dark palette) are used as they are, so its strong edges carry over.
private val terminalTokens: org.desklink.mobile.ui.compose.DeskLinkColors
    @Composable get() = tokens.takeIf { it.isDark } ?: DarkTokens
internal val TermBg @Composable get() = terminalTokens.terminalBg
internal val TermBar @Composable get() = terminalTokens.surface
internal val TermKey @Composable get() = terminalTokens.surface2
/** Key and chip edges: 4:1 or more against the terminal black (the hairline was 1.3:1). */
internal val TermEdge @Composable get() = terminalTokens.hairlineStrong
internal val TermField @Composable get() = terminalTokens.surface
internal val TermChip @Composable get() = terminalTokens.fill
internal val TermChipOn @Composable get() = terminalTokens.accentContainer
internal val TermChipOnText @Composable get() = terminalTokens.onAccentContainer
internal val TermText @Composable get() = terminalTokens.terminalFg
internal val TermIcon @Composable get() = terminalTokens.textFaint
/** 7:1 on the terminal black. */
internal val TermDim @Composable get() = terminalTokens.textFaint
internal val TermPrompt @Composable get() = terminalTokens.mint
internal val TermAccent @Composable get() = terminalTokens.accent
internal val TermOnAccent @Composable get() = terminalTokens.onAccent
internal val TermCoral @Composable get() = terminalTokens.coral
internal val TermCoralText @Composable get() = terminalTokens.coralText


/** How much of a fade an edge shows: none at the edge of the content, full when [fadePx] or more of it lies beyond that edge. */
internal fun scrollFade(distancePx: Int, fadePx: Float): Float = if (fadePx <= 0f) 0f else (distancePx / fadePx).coerceIn(0f, 1f)

/**
 * A row that scrolls sideways with a fade on each edge that has more beyond it: the cue that there are more keys (or tabs) than fit.
 * Follows the layout direction, and draws nothing where everything fits.
 */
@Composable
internal fun Modifier.scrollFaded(fade: androidx.compose.ui.unit.Dp = 28.dp): Modifier {
    val state = rememberScrollState()
    return this
        .graphicsLayer { compositingStrategy = androidx.compose.ui.graphics.CompositingStrategy.Offscreen }
        .drawWithContent {
            drawContent()
            val f = fade.toPx()
            val rtl = layoutDirection == androidx.compose.ui.unit.LayoutDirection.Rtl
            fun edge(left: Boolean, strength: Float) {
                if (strength <= 0f) return
                val x = if (left) 0f else size.width - f
                val ends = listOf(Color.Black.copy(alpha = 1f - strength), Color.Black)
                drawRect(
                    Brush.horizontalGradient(if (left) ends else ends.reversed(), startX = x, endX = x + f),
                    topLeft = androidx.compose.ui.geometry.Offset(x, 0f), size = androidx.compose.ui.geometry.Size(f, size.height), blendMode = androidx.compose.ui.graphics.BlendMode.DstIn,
                )
            }
            edge(left = !rtl, strength = scrollFade(state.value, f))
            edge(left = rtl, strength = scrollFade(state.maxValue - state.value, f))
        }
        .horizontalScroll(state)
}

/** A held arrow repeats like a hardware key: after this long, then this often. */
private const val ARROW_REPEAT_DELAY_MS = 400L
private const val ARROW_REPEAT_MS = 50L

/** Names that repeat read "Shell", "Shell 2", "Shell 3": two open terminals never look like the same tab. */
internal fun numberedNames(names: List<String>): List<String> {
    val seen = HashMap<String, Int>()
    val total = names.groupingBy { it }.eachCount()
    return names.map { name ->
        if ((total[name] ?: 0) < 2) name else (seen.merge(name, 1, Int::plus) ?: 1).let { n -> if (n == 1) name else "$name $n" }
    }
}

/**
 * The open terminals, the shown one lit. "+" adds another shell at once ([onNew]); a long press opens the chooser for a folder
 * ([onNewMore]). Replaces the old title switcher.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
internal fun SessionChips(
    state: TerminalClientState, current: String, label: @Composable (TerminalSessionState) -> String, onPick: (String) -> Unit, onNew: () -> Unit,
    onNewMore: () -> Unit = onNew,
) {
    // The keys and chips are fixed-height (like the keyboard's): their labels follow the font up to 1.3x, then stay whole.
    org.desklink.mobile.ui.compose.components.CappedFontScale(1.3f) {
        val newLabel = stringResource(R.string.terminal_new_terminal)
        Row(
            Modifier
                .fillMaxWidth()
                .scrollFaded()
                .padding(start = 12.dp, end = 12.dp)
                .selectableGroup(),
            horizontalArrangement = Arrangement.spacedBy(6.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            val open = state.sessions.filter { !it.gone }
            val names = numberedNames(open.map { label(it) })
            open.forEachIndexed { index, s ->
                val selected = s.id == current
                val name = names[index]
                Box(
                    Modifier
                        .heightIn(min = 48.dp)
                        // A one-character name ("~") is still a 48 dp target.
                        .widthIn(min = 48.dp)
                        .selectable(selected = selected, role = Role.Tab) { if (!selected) onPick(s.id) },
                    contentAlignment = Alignment.Center,
                ) {
                    Row(
                        Modifier
                            .height(32.dp)
                            .background(if (selected) TermChipOn else TermChip, RoundedCornerShape(8.dp))
                            .padding(horizontal = 12.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        if (s.attached && !selected) PresenceDot(color = TermCoral)
                        Text(name, fontFamily = MonoFamily, style = DeskLinkType.metaSmall, color = if (selected) TermChipOnText else TermText, maxLines = 1)
                    }
                }
            }
            Box(
                Modifier
                    .size(48.dp)
                    .combinedClickable(
                        role = Role.Button, onClickLabel = stringResource(R.string.terminal_new_terminal), onClick = onNew,
                        onLongClickLabel = stringResource(R.string.terminal_new_choose), onLongClick = onNewMore,
                    )
                    .semantics { contentDescription = newLabel },
                contentAlignment = Alignment.Center,
            ) {
                Box(Modifier.size(32.dp).background(TermChip, RoundedCornerShape(8.dp)), contentAlignment = Alignment.Center) {
                    Icon(painterResource(R.drawable.sym_add), contentDescription = null, tint = TermText, modifier = Modifier.size(18.dp))
                }
            }
        }
    }
}

/** Snippets (F6) above the compose bar: a tap adds one to the draft, which is then read before Send. */
@Composable
internal fun SnippetChips(snippets: List<org.desklink.mobile.plugins.notes.Snippet>, onInsert: (String) -> Unit) {
    // The keys and chips are fixed-height (like the keyboard's): their labels follow the font up to 1.3x, then stay whole.
    org.desklink.mobile.ui.compose.components.CappedFontScale(1.3f) {
        Row(
            Modifier
                .fillMaxWidth()
                .scrollFaded()
                .padding(horizontal = 12.dp),
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            snippets.forEach { snippet ->
                Box(
                    Modifier
                        .heightIn(min = 48.dp)
                        .focusProperties { canFocus = false }
                        .clickable(role = Role.Button, onClickLabel = stringResource(R.string.terminal_insert_snippet, snippet.label)) { onInsert(snippet.text) },
                    contentAlignment = Alignment.Center,
                ) {
                    Text(
                        snippet.label,
                        style = DeskLinkType.metaSmall,
                        color = TermText,
                        maxLines = 1,
                        modifier = Modifier
                            .background(TermField, RoundedCornerShape(16.dp))
                            .padding(horizontal = 12.dp, vertical = 8.dp),
                    )
                }
            }
        }
    }
}

/**
 * Type a whole command before sending it: a plain multi-line field (never a password type, which
 * blacks out screen capture on ColorOS). Send writes it, then Enter.
 */
@Composable
internal fun ComposeBar(text: String, onText: (String) -> Unit, enabled: Boolean, onSend: () -> Unit) {
    val hint = stringResource(R.string.terminal_compose_hint)
    val sendLabel = stringResource(R.string.terminal_compose_send)
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) { focus.requestFocus() }
    Row(
        Modifier
            .fillMaxWidth()
            .padding(start = 12.dp, end = 12.dp, bottom = 8.dp)
            .heightIn(min = 48.dp)
            .background(TermBg, RoundedCornerShape(24.dp))
            .border(1.dp, TermEdge, RoundedCornerShape(24.dp))
            .padding(start = 14.dp, end = 5.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Text("❯", fontFamily = MonoFamily, style = DeskLinkType.meta, color = TermPrompt)
        Box(Modifier.weight(1f).heightIn(min = 48.dp), contentAlignment = Alignment.CenterStart) {
            if (text.isEmpty()) Text(hint, fontFamily = MonoFamily, style = DeskLinkType.meta, color = TermDim)
            BasicTextField(
                value = text,
                onValueChange = { onText(it.take(TerminalActivity.MAX_PASTE_CHARS)) },
                textStyle = DeskLinkType.mono.copy(color = TermText),
                cursorBrush = SolidColor(TermAccent),
                maxLines = 5,
                keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.None, autoCorrectEnabled = false, keyboardType = KeyboardType.Text),
                decorationBox = { inner -> Box(Modifier.heightIn(min = 48.dp), contentAlignment = Alignment.CenterStart) { inner() } },
                modifier = Modifier.fillMaxWidth().focusRequester(focus).semantics { contentDescription = hint },
            )
        }
        Box(
            Modifier
                .size(48.dp)
                .clickable(enabled = enabled && text.isNotEmpty(), role = Role.Button, onClick = onSend)
                .semantics { contentDescription = sendLabel },
            contentAlignment = Alignment.Center,
        ) {
            Box(Modifier.size(38.dp).background(TermAccent, CircleShape), contentAlignment = Alignment.Center) {
                Icon(painterResource(R.drawable.sym_keyboard_return), contentDescription = null, tint = TermOnAccent, modifier = Modifier.size(20.dp))
            }
        }
    }
}


// ---- key bar ------------------------------------------------------------------------------------------

/**
 * Row one is fixed: Ctrl, Alt and the four arrows always in reach (Esc and Tab too where eight
 * 48dp keys fit). Row two scrolls through the rest, with compose, dictation and the keyboard
 * pinned at its end.
 */
@Composable
internal fun KeyBar(
    ctrl: Sticky,
    alt: Sticky,
    imeVisible: Boolean,
    composing: Boolean,
    onCompose: () -> Unit,
    onCtrl: () -> Unit,
    onCtrlLong: () -> Unit,
    onAlt: () -> Unit,
    onAltLong: () -> Unit,
    onKey: (Int) -> Unit,
    /** Starts a press of an arrow; the returned sender repeats it while held. */
    onArrow: (Int) -> (() -> Unit),
    onText: (String) -> Unit,
    /** Bytes as they are: no armed Ctrl or Alt is applied to, or used up by, them. */
    onRaw: (ByteArray) -> Unit,
    onMic: (() -> Unit)?,
    onPaste: () -> Unit,
    onKeyboard: () -> Unit,
) {
    // The keys and chips are fixed-height (like the keyboard's): their labels follow the font up to 1.3x, then stay whole.
    org.desklink.mobile.ui.compose.components.CappedFontScale(1.3f) {
        var functionRow by remember { mutableStateOf(false) }
        BoxWithConstraints(Modifier.fillMaxWidth().background(TermBar).padding(vertical = 2.dp)) {
            val roomy = maxWidth >= 48.dp * 8
            Column(Modifier.fillMaxWidth()) {
                if (functionRow) {
                    Row(Modifier.scrollFaded().padding(horizontal = 8.dp)) {
                        TerminalKeys.FUNCTION_KEYS.forEachIndexed { index, keyCode ->
                            Key("F${index + 1}", stringResource(R.string.terminal_key_function, index + 1)) { onKey(keyCode) }
                        }
                    }
                }
                Row(Modifier.fillMaxWidth().padding(horizontal = 4.dp)) {
                    val each = Modifier.weight(1f)
                    if (roomy) {
                        Key("esc", stringResource(R.string.terminal_key_escape), modifier = each) { onKey(KeyEvent.KEYCODE_ESCAPE) }
                        Key("tab", stringResource(R.string.terminal_key_tab), modifier = each) { onKey(KeyEvent.KEYCODE_TAB) }
                    }
                    Key("ctrl", stringResource(R.string.terminal_key_ctrl) + stickySuffix(ctrl), state = ctrl, onLongClick = onCtrlLong, modifier = each, onClick = onCtrl)
                    Key("alt", stringResource(R.string.terminal_key_alt) + stickySuffix(alt), state = alt, onLongClick = onAltLong, modifier = each, onClick = onAlt)
                    // Fixed bytes, so these arrows never mirror in right-to-left layouts.
                    ArrowKey(R.drawable.sym_arrow_back, stringResource(R.string.terminal_key_left), each) { onArrow(KeyEvent.KEYCODE_DPAD_LEFT) }
                    ArrowKey(R.drawable.sym_arrow_upward, stringResource(R.string.terminal_key_up), each) { onArrow(KeyEvent.KEYCODE_DPAD_UP) }
                    ArrowKey(R.drawable.sym_arrow_downward, stringResource(R.string.terminal_key_down), each) { onArrow(KeyEvent.KEYCODE_DPAD_DOWN) }
                    ArrowKey(R.drawable.sym_arrow_forward, stringResource(R.string.terminal_key_right), each) { onArrow(KeyEvent.KEYCODE_DPAD_RIGHT) }
                }
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Row(Modifier.weight(1f).scrollFaded().padding(start = 4.dp)) {
                        if (!roomy) {
                            Key("esc", stringResource(R.string.terminal_key_escape)) { onKey(KeyEvent.KEYCODE_ESCAPE) }
                            Key("tab", stringResource(R.string.terminal_key_tab)) { onKey(KeyEvent.KEYCODE_TAB) }
                        }
                        // Shift+Tab: Claude Code cycles its mode with it, shells and menus go backwards.
                        Key("⇧Tab", stringResource(R.string.terminal_key_shift_tab)) { onRaw("\u001b[Z".toByteArray()) }
                        for (symbol in listOf("|", "~", "/", "-", "_", "\\", "`")) Key(symbol, null) { onText(symbol) }
                        Key("Home", stringResource(R.string.terminal_key_home)) { onKey(KeyEvent.KEYCODE_MOVE_HOME) }
                        Key("End", stringResource(R.string.terminal_key_end)) { onKey(KeyEvent.KEYCODE_MOVE_END) }
                        Key("PgUp", stringResource(R.string.terminal_key_page_up)) { onKey(KeyEvent.KEYCODE_PAGE_UP) }
                        Key("PgDn", stringResource(R.string.terminal_key_page_down)) { onKey(KeyEvent.KEYCODE_PAGE_DOWN) }
                        Key("F1–F12", stringResource(R.string.terminal_key_function_row), state = if (functionRow) Sticky.LOCKED else Sticky.OFF) { functionRow = !functionRow }
                        IconKey(R.drawable.sym_content_paste, stringResource(R.string.terminal_paste), onClick = onPaste)
                    }
                    // Always in reach, never scrolled away: the compose bar, dictation and the keyboard.
                    IconKey(R.drawable.sym_edit_note, stringResource(if (composing) R.string.terminal_compose_hide else R.string.terminal_compose_show), latched = composing, onClick = onCompose)
                    if (onMic != null) IconKey(R.drawable.sym_mic, stringResource(R.string.terminal_dictate), onClick = onMic)
                    IconKey(
                        if (imeVisible) R.drawable.sym_keyboard_hide else R.drawable.sym_keyboard,
                        stringResource(if (imeVisible) R.string.terminal_hide_keyboard else R.string.terminal_show_keyboard),
                        onClick = onKeyboard,
                    )
                    Spacer(Modifier.width(4.dp))
                }
            }
        }
    }
}

/**
 * An arrow that repeats while held, like a hardware key: one press at once, then after 400 ms
 * every 50 ms until released. TalkBack's double tap sends one.
 */
@Composable
internal fun ArrowKey(@DrawableRes icon: Int, description: String, modifier: Modifier, onPress: () -> (() -> Unit)) {
    val view = LocalView.current
    val scope = rememberCoroutineScope()
    val press by rememberUpdatedState(onPress)
    Box(
        modifier
            .pressScale()
            .height(48.dp)
            .focusProperties { canFocus = false }
            .pointerInput(Unit) {
                awaitEachGesture {
                    awaitFirstDown()
                    view.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
                    val send = press()
                    send()
                    val repeat = scope.launch {
                        kotlinx.coroutines.delay(ARROW_REPEAT_DELAY_MS)
                        while (true) {
                            send()
                            kotlinx.coroutines.delay(ARROW_REPEAT_MS)
                        }
                    }
                    waitForUpOrCancellation()
                    repeat.cancel()
                }
            }
            .semantics {
                contentDescription = description
                role = Role.Button
                onClick { press()(); true }
            },
        contentAlignment = Alignment.Center,
    ) {
        Box(Modifier.padding(horizontal = 2.dp).fillMaxWidth().height(40.dp).background(TermKey, RoundedCornerShape(8.dp)).border(1.dp, TermEdge, RoundedCornerShape(8.dp)), contentAlignment = Alignment.Center) {
            Icon(painterResource(icon), contentDescription = null, tint = TermText, modifier = Modifier.size(18.dp))
        }
    }
}

@Composable
internal fun stickySuffix(state: Sticky) = when (state) {
    Sticky.OFF -> ""
    Sticky.ARMED -> ", " + stringResource(R.string.terminal_key_armed)
    Sticky.LOCKED -> ", " + stringResource(R.string.terminal_key_locked)
}

/**
 * A key cap (40dp tall in a 48dp touch target). A latched modifier is the only key that
 * changes colour: armed (next key only) or locked, which also underlines its label.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
internal fun Key(
    label: String,
    description: String?,
    state: Sticky = Sticky.OFF,
    onLongClick: (() -> Unit)? = null,
    modifier: Modifier = Modifier,
    onClick: () -> Unit,
) {
    val latched = state != Sticky.OFF
    val view = LocalView.current
    val source = remember { androidx.compose.foundation.interaction.MutableInteractionSource() }
    Box(
        modifier
            .widthIn(min = 48.dp)
            .height(48.dp)
            // Keys must never take focus: that would pull the keyboard away from the terminal.
            .focusProperties { canFocus = false }
            .combinedClickable(
                interactionSource = source, indication = null,
                onClick = { view.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP); onClick() },
                onLongClick = onLongClick,
            )
            .then(if (description != null) Modifier.semantics { contentDescription = description } else Modifier),
        contentAlignment = Alignment.Center,
    ) {
        Box(
            // A weighted key (the fixed first row) fills its share; the rest size to the label.
            (if (modifier == Modifier) Modifier.widthIn(min = 44.dp) else Modifier.padding(horizontal = 2.dp).fillMaxWidth())
                .pressable(source, RoundedCornerShape(8.dp))
                .height(40.dp)
                .background(if (latched) TermAccent else TermKey, RoundedCornerShape(8.dp))
                .border(1.dp, if (latched) TermAccent else TermEdge, RoundedCornerShape(8.dp))
                .padding(horizontal = if (modifier == Modifier) 10.dp else 0.dp),
            contentAlignment = Alignment.Center,
        ) {
            Text(
                label,
                fontFamily = MonoFamily,
                style = DeskLinkType.metaSmall,
                fontWeight = FontWeight.Medium,
                color = if (latched) TermOnAccent else TermText,
                textDecoration = if (state == Sticky.LOCKED) TextDecoration.Underline else null,
                maxLines = 1,
            )
        }
    }
}

@Composable
internal fun IconKey(@DrawableRes icon: Int, description: String, latched: Boolean = false, onClick: () -> Unit) {
    val view = LocalView.current
    val source = remember { androidx.compose.foundation.interaction.MutableInteractionSource() }
    Box(
        Modifier
            .size(48.dp)
            .focusProperties { canFocus = false }
            .clickable(interactionSource = source, indication = null, role = Role.Button) { view.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP); onClick() }
            .semantics { contentDescription = description; if (latched) selected = true },
        contentAlignment = Alignment.Center,
    ) {
        Box(Modifier.pressable(source, RoundedCornerShape(8.dp)).size(44.dp, 40.dp).background(if (latched) TermAccent else TermKey, RoundedCornerShape(8.dp))
                .border(1.dp, if (latched) TermAccent else TermEdge, RoundedCornerShape(8.dp)), contentAlignment = Alignment.Center) {
            Icon(painterResource(icon), contentDescription = null, tint = if (latched) TermOnAccent else TermText, modifier = Modifier.size(18.dp))
        }
    }
}

