/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes.editor

import org.desklink.mobile.ui.compose.itemMotion
import androidx.compose.foundation.gestures.detectDragGesturesAfterLongPress
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.runtime.Composable
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.withFrameNanos
import androidx.compose.runtime.Stable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEvent
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.isAltPressed
import androidx.compose.ui.input.key.isCtrlPressed
import androidx.compose.ui.input.key.isShiftPressed
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.type
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.dp
import androidx.compose.ui.zIndex
import org.desklink.mobile.plugins.notes.editor.Block.Divider
import org.desklink.mobile.ui.compose.LocalReducedMotion

/** How long a new block's field may take to get the cursor (nanoseconds); after that typing goes where it is typed. */
private const val ARRIVES_WITHIN = 1_000_000_000L

private val HEADING_KEYS = mapOf(Key.Zero to BlockType.PARAGRAPH, Key.One to BlockType.H1, Key.Two to BlockType.H2, Key.Three to BlockType.H3)
private val LIST_KEYS = mapOf(Key.Seven to BlockType.NUMBERED, Key.Eight to BlockType.BULLET, Key.Nine to BlockType.TODO)

/** The link prompt of block [key]; [url] is the address of the link the selection is in, null for a new one. */
data class LinkPrompt(val key: Long, val url: String?)

/** A modal choice opened from the slash menu; [q] is the `/filter` it replaces. */
sealed interface Picker {
    val key: Long
    val q: SlashQuery
    data class NoteLink(override val key: Long, override val q: SlashQuery) : Picker
    data class Day(override val key: Long, override val q: SlashQuery) : Picker
}

/**
 * Everything the block editor does with the engine ([state]): typing, Enter and Backspace, the slash menu, toolbar actions,
 * focus. UI-side state only (which block has focus, the slash selection, reorder mode); the note's content is [state].
 * [onEdited] runs after every change to the note, [onRefused] when the size guard turned a growth down.
 */
@Stable
class EditorController(
    val state: EditorState,
    val readOnly: Boolean = false,
    private val onEdited: () -> Unit = {},
    private val onRefused: () -> Unit = {},
) {
    /** The block that last had focus (kept when a toolbar tap takes it away, so a tool acts on it). */
    var focused by mutableLongStateOf(-1L)

    /** A block asked to take focus; the row with that key does and clears it. */
    private var asked by mutableStateOf<Long?>(null)
    var focusTarget: Long?
        get() = asked
        set(key) {
            asked = key
            if (key != null) { onItsWay = key; until = System.nanoTime() + ARRIVES_WITHIN }
        }

    /**
     * The block the cursor is on its way to. A new block's field takes focus only some frames after Enter, and what is typed
     * meanwhile (a fast typist, a computer's keyboard) still reaches the old field: it belongs to the new one.
     */
    private var onItsWay = -1L
    private var until = 0L

    /** The text a field reported last, until it is drawn again with the note's own. */
    private var shows: Pair<Long, String>? = null

    /** Where typing into [key] belongs now, when that is another block. */
    private fun elsewhere(key: Long): BlockState? =
        if (onItsWay == key || onItsWay < 0 || System.nanoTime() > until) null
        else state.blocks.firstOrNull { it.key == onItsWay && it.current !is Divider }

    /** The field of [key] has the cursor. */
    fun arrived(key: Long) { focused = key; onItsWay = -1L }

    /** The field of [key] is drawn with the note's own text again. */
    fun redrawn(key: Long) { if (shows?.first == key) shows = null }

    /** What changed in the old field, from [had] to [new], is done in [to] at its cursor. */
    private fun carry(had: String, new: TextFieldValue, to: BlockState) {
        val same = had.commonPrefixWith(new.text.take(new.selection.end)).length
        val rest = minOf(had.length - same, had.commonSuffixWith(new.text.substring(same)).length)
        val typed = new.text.substring(same, new.text.length - rest)
        val gone = had.length - rest - same
        val (text, at) = to.value.text to to.value.selection
        focused = to.key
        when {
            typed == "\n" -> enter(to.key, at.min)
            typed.isNotEmpty() -> onValue(to.key, TextFieldValue(text.replaceRange(at.min, at.max, typed), TextRange(at.min + typed.length)))
            gone > 0 && at.collapsed && at.min == 0 -> onSentinelDeleted(to.key)
            gone > 0 -> (at.min - if (at.collapsed) gone else 0).coerceAtLeast(0).let { onValue(to.key, TextFieldValue(text.removeRange(it, at.max), TextRange(it))) }
        }
    }
    var slashIndex by mutableIntStateOf(0)
    private var slashOff by mutableStateOf<Pair<Long, Int>?>(null)
    var reorder by mutableStateOf(false)

    /** The attachment UI of the open note (photos, files, the attach menu); null where there is none. */
    var att: org.desklink.mobile.plugins.notes.att.AttEnv? = null

    /** A modal choice a slash item or a shortcut opened (note link, date); null when none. */
    var picker by mutableStateOf<Picker?>(null)

    /** Titles for the "Link to note" picker (the notes screen fills it; empty for a bare editor). */
    var noteTitles: () -> List<String> = { emptyList() }

    /** Today's date as the text a date mention inserts (ISO, readable on any peer). */
    var today: () -> String = { java.time.LocalDate.now().toString() }

    /** Toggle blocks the person folded, by block key (kept for this editing session only, never in the note). */
    val folded = androidx.compose.runtime.mutableStateListOf<Long>()

    /** Marks copied by the format painter, waiting for a selection to be painted; null when it is not armed. */
    var painter by mutableStateOf<List<Mark>?>(null)

    /** The link prompt: the block it edits and the address already there (null for a new link). */
    var linkPrompt by mutableStateOf<LinkPrompt?>(null)

    /** The format sheet (the same panel as the floating one, for a toolbar without a selection to hover over). */
    var formatSheet by mutableStateOf(false)

    /** Find in note: the bar is open, what it searches for, and which match is current. */
    var findOpen by mutableStateOf(false)
    var findQuery by mutableStateOf("")
    var findIndex by mutableIntStateOf(0)

    /** Every match of the query in the blocks' text, in reading order (empty while the bar is closed or the query blank). */
    fun findMatches(): List<FindInNote.Match> {
        version
        return if (findOpen && findQuery.isNotBlank()) FindInNote.matches(state.blocks.map { it.value.text }, findQuery) else emptyList()
    }

    /** The match the person is on, or null. */
    fun findCurrent(): FindInNote.Match? = findMatches().let { it.getOrNull(findIndex.coerceIn(0, maxOf(0, it.lastIndex))) }

    /** Moves to the next ([dir] = 1) or previous (-1) match, wrapping round. */
    fun findStep(dir: Int) { findIndex = FindInNote.step(findIndex.coerceAtLeast(0), findMatches().size, dir) }

    /** Called for Ctrl+F; the note screen opens its find bar. */
    var onFind: () -> Unit = {}

    /** Counts every change, so a view that depends on undo state or counts can follow. */
    var version by mutableIntStateOf(0)
        private set

    val canUndo: Boolean get() { version; return state.history.canUndo }
    val canRedo: Boolean get() { version; return state.history.canRedo }

    private fun bump() { version++; onEdited() }
    private fun idx(key: Long) = state.blocks.indexOfFirst { it.key == key }

    /** Takes an engine result: focus moves where it says, a refusal is reported. */
    fun apply(r: EditResult): EditResult {
        when (r) {
            is EditResult.Focus -> { focusTarget = r.key; focused = r.key; slashOff = null; bump() }
            EditResult.TooLong -> onRefused()
            EditResult.NoOp -> Unit
        }
        return r
    }

    /** The block a tool acts on: the focused one, else the last. */
    fun target(): BlockState? = state.blocks.firstOrNull { it.key == focused } ?: state.blocks.lastOrNull()

    // ---- typing -----------------------------------------------------------------------------------------------

    /** A field change. A soft keyboard's Enter arrives as one `\n` typed at the caret, so it is told from typing here. */
    fun onValue(key: Long, new: TextFieldValue) {
        if (readOnly) return
        val old = state.blocks.getOrNull(idx(key))?.value ?: return
        val had = shows?.takeIf { it.first == key }?.second ?: old.text
        elsewhere(key)?.let { carry(had, new, it); shows = key to new.text; return }
        shows = key to new.text
        if (new.text.length == old.text.length + 1 && new.selection.collapsed && new.selection.start > 0) {
            val at = new.selection.start - 1
            if (new.text[at] == '\n' && new.text.removeRange(at, at + 1) == old.text) { enter(key, at); return }
        }
        // A web address pasted over selected text makes it a link.
        if (!state.blocks[idx(key)].current.isMultiLine) InlineMarks.pasteOverSelection(old, new)?.let { r ->
            apply(state.update(key, TextFieldValue(r.text, r.selection))); return
        }
        // Pasted lines (a block holds one line, so a '\n' in it can only be a paste): split into blocks, one undo step.
        val b = state.blocks[idx(key)].current
        if (!b.isMultiLine && new.text.contains('\n')) { apply(state.paste(key, new)); return }
        val v = new
        when (state.update(key, v)) {
            is EditResult.Focus -> { if (v.text != old.text) slashIndex = 0; if (state.slashQuery(key) == null) slashOff = null; bump() }
            EditResult.TooLong -> onRefused()
            EditResult.NoOp -> Unit
        }
    }

    /** Enter at [offset]: picks the highlighted slash item when the menu is open, else splits the block. */
    fun enter(key: Long, offset: Int) {
        val q = slash(key)
        if (q != null) { slashItems(key, q).let { it.getOrNull(slashIndex.coerceIn(0, it.lastIndex)) }?.let { pick(key, it) }; return }
        apply(state.splitAt(key, offset))
    }

    /** Backspace at the start of a block from a soft keyboard (the field's sentinel was deleted): as the hardware key does. */
    fun onSentinelDeleted(key: Long) {
        if (readOnly) return
        apply(state.mergeWithPrevious(key))
    }

    private fun back(key: Long): Boolean {
        val s = state.blocks.getOrNull(idx(key)) ?: return false
        if (s.current !is Divider && (!s.value.selection.collapsed || s.value.selection.start != 0 || s.value.composition != null)) return false
        return apply(state.mergeWithPrevious(key)) !is EditResult.NoOp
    }

    // ---- slash menu -------------------------------------------------------------------------------------------

    /** The open slash query of [key], or null (none, dismissed with Esc, or no item matches). */
    fun slash(key: Long): SlashQuery? {
        if (readOnly) return null
        val q = state.slashQuery(key) ?: return null
        if (slashOff == key to q.start) return null
        return q.takeIf { SlashMenu.filter(it.filter).isNotEmpty() }
    }

    fun slashItems(key: Long, q: SlashQuery = state.slashQuery(key) ?: SlashQuery(0, 0, "")): List<SlashItem> =
        SlashMenu.grouped(SlashMenu.filter(q.filter)).flatMap { it.second }

    fun pick(key: Long, item: SlashItem) {
        val q = state.slashQuery(key) ?: return
        if (!item.enabled) return
        slashIndex = 0
        if (item.id == "image" || item.id == "file" || item.id == "camera") {
            // Image, File, Camera: the `/word` goes and the picker opens (the result is inserted at the focused block).
            val a = att ?: return
            val s = state.blocks.getOrNull(idx(key)) ?: return
            apply(state.update(key, TextFieldValue(s.value.text.removeRange(q.start, q.end), TextRange(q.start))))
            a.launch(item.id)
            return
        }
        when (item.id) {
            "date" -> apply(state.insertAtSlash(key, q, today()))
            "linknote" -> { slashOff = key to q.start; picker = Picker.NoteLink(key, q) }
            "datepick" -> { slashOff = key to q.start; picker = Picker.Day(key, q) }
            else -> apply(state.applySlash(key, q, item)).let { r ->
                // A new toggle starts open: folding is the person's choice.
                if (item.type == BlockType.TOGGLE && r is EditResult.Focus) folded.remove(r.key)
            }
        }
    }

    /** Finishes a [Picker] with [text] (the note link or the date) in place of the `/filter` it came from. */
    fun finish(p: Picker, text: String?) {
        picker = null
        if (text != null) apply(state.insertAtSlash(p.key, p.q, text)) else focusTarget = p.key
    }

    /** True while a slash menu is open for the focused block (Esc closes it instead of the note). */
    fun slashOpen(): Boolean = slash(focused) != null

    /** The '+' button: opens the slash menu in an empty paragraph, or in a new one below the focused block. */
    fun plus() {
        if (readOnly) return
        val s = target() ?: return
        val empty = s.current is Block.Paragraph && s.value.text.isEmpty()
        val key = if (empty) s.key else (apply(state.insertBlockAfter(s.key, BlockType.PARAGRAPH)) as? EditResult.Focus)?.key ?: return
        slashOff = null
        apply(state.update(key, TextFieldValue("/", TextRange(1))))
        focusTarget = key
    }

    // ---- toolbar ----------------------------------------------------------------------------------------------

    /** A text block's field value when the formatting tools may act on it (not code, table or divider). A word still being composed is taken as it stands. */
    private fun formattable(): BlockState? =
        target()?.takeIf { !it.current.isMultiLine && it.current !is Divider }

    /** Colour [name] on the selection (recolours an existing one); null removes the colour. */
    fun colour(name: String?) {
        val s = formattable() ?: return
        val have = InlineMarks.activeMarks(s.value.text, s.value.selection).firstOrNull { it is Mark.Colour }
        if (name == null) { if (have != null) mark(have) } else mark(Mark.Colour(name))
    }

    /** Removes every mark and link on the selection (the whole block for a caret). */
    fun clearFormat() {
        val s = formattable() ?: return
        val r = InlineMarks.clearFormatting(s.value.text, s.value.selection)
        if (r.text != s.value.text) apply(state.update(s.key, TextFieldValue(r.text, r.selection)))
    }

    /** The format painter: the first press copies the marks at the selection, the next one with a selection paints them. */
    fun paint() {
        val s = formattable() ?: return
        val copied = painter
        if (copied == null) { painter = InlineMarks.formatOf(s.value.text, s.value.selection); return }
        painter = null
        val r = InlineMarks.paintFormat(s.value.text, s.value.selection, copied)
        if (r.text != s.value.text) apply(state.update(s.key, TextFieldValue(r.text, r.selection)))
    }

    /** Opens the link prompt on the focused block (the address already under the selection is offered for editing). */
    fun openLink() {
        val s = formattable() ?: return
        linkPrompt = LinkPrompt(s.key, InlineMarks.linkAt(s.value.text, s.value.selection)?.url)
    }

    /** The prompt again on the block that was at [at] and reads [text], with the selection it had (the phone was turned, or the computer edited the note). */
    fun reopenLink(at: Int, from: Int, to: Int, had: String?, text: String) {
        val s = state.blocks.getOrNull(at)?.takeIf { it.value.text == text } ?: state.blocks.singleOrNull { it.value.text == text } ?: return
        val end = s.value.text.length
        state.update(s.key, s.value.copy(selection = androidx.compose.ui.text.TextRange(from.coerceAtMost(end), to.coerceAtMost(end))))
        linkPrompt = LinkPrompt(s.key, had)
    }

    /** Applies the prompt: [url] blank removes an existing link. */
    fun finishLink(p: LinkPrompt, url: String?) {
        linkPrompt = null
        val s = state.blocks.firstOrNull { it.key == p.key }
        if (url == null || s == null) { focusTarget = p.key; return }
        val sel = s.value.selection
        val r = if (p.url != null) InlineMarks.editLink(s.value.text, sel, url)
        else if (url.isBlank()) null
        else InlineMarks.insertLink(s.value.text, sel, url)
        if (r != null) apply(state.update(p.key, TextFieldValue(r.text, r.selection)))
        focusTarget = p.key
    }

    /** The marks and colour the focused selection has (for the panel's pressed states). */
    fun activeMarks(): Set<Mark> {
        version
        val s = formattable() ?: return emptySet()
        return InlineMarks.activeMarks(s.value.text, s.value.selection)
    }

    fun mark(m: Mark) {
        val s = target() ?: return
        val b = s.current
        if (b.isMultiLine || b is Divider) return
        val r = InlineMarks.toggleMark(s.value.text, s.value.selection, m)
        if (r.text == s.value.text && r.selection == s.value.selection) return
        apply(state.update(s.key, TextFieldValue(r.text, r.selection)))
    }

    private fun type(t: BlockType) { target()?.let { apply(state.toggleType(it.key, t)) } }

    fun run(id: String) {
        if (readOnly) return
        when (id) {
            "h1" -> type(BlockType.H1); "h2" -> type(BlockType.H2); "h3" -> type(BlockType.H3)
            "todo" -> type(BlockType.TODO); "bullets" -> type(BlockType.BULLET); "numbers" -> type(BlockType.NUMBERED)
            "bold" -> mark(Mark.Bold); "italic" -> mark(Mark.Italic); "strike" -> mark(Mark.Strike)
            "underline" -> mark(Mark.Underline); "highlight" -> mark(Mark.Highlight); "code" -> mark(Mark.Code)
            "link" -> openLink(); "format" -> formatSheet = true; "clear" -> clearFormat(); "painter" -> paint()
            "undo" -> apply(state.undo()); "redo" -> apply(state.redo())
            "add" -> plus()
            "attach" -> att?.let { it.menu = true }
        }
    }

    /** The strip, filled from the engine's state (reads [version] and the focused block, so call it where it composes). */
    fun tools(): List<EditorTool> {
        version
        val s = target()
        val sel = mutableSetOf<String>()
        when (s?.type) {
            BlockType.H1 -> sel += "h1"; BlockType.H2 -> sel += "h2"; BlockType.H3 -> sel += "h3"
            BlockType.TODO -> sel += "todo"; BlockType.BULLET -> sel += "bullets"; BlockType.NUMBERED -> sel += "numbers"
            else -> Unit
        }
        if (s != null && !s.current.isMultiLine) for (m in InlineMarks.activeMarks(s.value.text, s.value.selection)) {
            when (m) {
                Mark.Bold -> sel += "bold"; Mark.Italic -> sel += "italic"; Mark.Strike -> sel += "strike"
                Mark.Underline -> sel += "underline"; Mark.Highlight -> sel += "highlight"; else -> Unit
            }
        }
        val off = buildSet {
            if (!state.history.canUndo) add("undo")
            if (!state.history.canRedo) add("redo")
            if (readOnly) addAll(EditorTools.ids + listOf("underline", "highlight", "add", "link", "format", "attach"))
            if (att == null) add("attach")
        }
        val base = EditorTools.of(sel, off) { run(it) }
        val extra = { id: String, icon: Int?, glyph: String, name: Int, tip: Int ->
            EditorTool(id, icon, glyph, name, tip, id in sel, id !in off) { run(id) }
        }
        val out = ArrayList<EditorTool>()
        out += extra("add", org.desklink.mobile.R.drawable.sym_add, "", org.desklink.mobile.R.string.ne_tool_add, org.desklink.mobile.R.string.ne_tip_add)
        out += extra("attach", org.desklink.mobile.R.drawable.sym_photo_library, "", org.desklink.mobile.R.string.att_tool_attach, org.desklink.mobile.R.string.att_tip_attach)
        for (t in base) {
            out += t
            if (t.id == "strike") {
                out += extra("underline", null, "U", org.desklink.mobile.R.string.ne_tool_underline, org.desklink.mobile.R.string.ne_tip_underline)
                out += extra("highlight", org.desklink.mobile.R.drawable.sym_palette, "", org.desklink.mobile.R.string.ne_tool_highlight, org.desklink.mobile.R.string.ne_tip_highlight)
                out += extra("link", org.desklink.mobile.R.drawable.sym_link, "", org.desklink.mobile.R.string.nr_tool_link, org.desklink.mobile.R.string.nr_tip_link)
                out += extra("format", null, "Aa", org.desklink.mobile.R.string.nr_tool_format, org.desklink.mobile.R.string.nr_tip_format)
            }
        }
        return out
    }

    // ---- hardware keyboard ------------------------------------------------------------------------------------

    /** Keys on a focused block (a hardware keyboard). True when the key was used. */
    fun onKey(key: Long, e: KeyEvent, layout: TextLayoutResult?): Boolean {
        if (e.type != KeyEventType.KeyDown || readOnly) return false
        elsewhere(key)?.let { return onKey(it.key, e, null) }
        val i = idx(key)
        if (i < 0) return false
        val s = state.blocks[i]
        focused = key
        val ctrl = e.isCtrlPressed
        val q = slash(key)
        if (q != null) {
            val n = slashItems(key, q).size
            when (e.key) {
                Key.DirectionDown -> { slashIndex = (slashIndex + 1) % n; return true }
                Key.DirectionUp -> { slashIndex = (slashIndex + n - 1) % n; return true }
                Key.Enter, Key.NumPadEnter, Key.Tab -> { enter(key, s.value.selection.start); return true }
                Key.Escape -> { slashOff = key to q.start; return true }
            }
        }
        return when {
            ctrl && e.key == Key.B -> { mark(Mark.Bold); true }
            ctrl && e.key == Key.I -> { mark(Mark.Italic); true }
            ctrl && e.key == Key.U -> { mark(Mark.Underline); true }
            ctrl && e.isShiftPressed && e.key == Key.X -> { mark(Mark.Strike); true }
            ctrl && e.isShiftPressed && e.key == Key.H -> { mark(Mark.Highlight); true }
            ctrl && e.isAltPressed && e.key in HEADING_KEYS -> { type(HEADING_KEYS.getValue(e.key)); true }
            ctrl && e.isShiftPressed && e.key in LIST_KEYS -> { type(LIST_KEYS.getValue(e.key)); true }
            ctrl && !e.isShiftPressed && !e.isAltPressed && e.key == Key.F -> { onFind(); true }
            ctrl && e.key == Key.K -> { openLink(); true }
            ctrl && e.isShiftPressed && e.key == Key.S -> { mark(Mark.Strike); true }
            ctrl && e.key == Key.Z -> { apply(if (e.isShiftPressed) state.redo() else state.undo()); true }
            ctrl && e.key == Key.Y -> { apply(state.redo()); true }
            ctrl && (e.key == Key.Enter || e.key == Key.NumPadEnter) -> { apply(state.insertBlockAfter(key, BlockType.PARAGRAPH)); true }
            e.isAltPressed && e.key == Key.DirectionUp -> apply(state.moveUp(key)) !is EditResult.NoOp
            e.isAltPressed && e.key == Key.DirectionDown -> apply(state.moveDown(key)) !is EditResult.NoOp
            e.key == Key.Tab && s.current.isListItem ->
                apply(if (e.isShiftPressed) state.outdent(key) else state.indent(key)) !is EditResult.NoOp || true
            e.key == Key.Enter || e.key == Key.NumPadEnter -> {
                if (s.current is Divider) { apply(state.splitAt(key, 0)); return true }
                // A selection is replaced by the line break, as typing would.
                val sel = s.value.selection
                if (!sel.collapsed) state.update(key, TextFieldValue(s.value.text.removeRange(sel.min, sel.max), TextRange(sel.min)))
                apply(state.splitAt(key, sel.min)); true
            }
            e.key == Key.Backspace -> back(key)
            (e.key == Key.DirectionUp || e.key == Key.DirectionDown) && !e.isShiftPressed && s.value.selection.collapsed && layout != null -> {
                val line = layout.getLineForOffset(s.value.selection.start.coerceAtMost(layout.layoutInput.text.length))
                val up = e.key == Key.DirectionUp
                if (up && line == 0) hop(i, -1) else if (!up && line == layout.lineCount - 1) hop(i, 1) else false
            }
            else -> false
        }
    }

    /** Focus the nearest block with a field above or below [from]. */
    private fun hop(from: Int, dir: Int): Boolean {
        var j = from + dir
        while (j in state.blocks.indices && state.blocks[j].current is Divider) j += dir
        val n = state.blocks.getOrNull(j) ?: return false
        state.blocks[j] = n.copy(value = n.value.copy(selection = TextRange(if (dir < 0) n.value.text.length else 0)))
        focusTarget = n.key
        focused = n.key
        return true
    }

    /** A tap below the last block: focus its end, or open a new paragraph when it is not an empty one. */
    fun tapBelow() {
        if (readOnly) return
        val last = state.blocks.lastOrNull() ?: return
        if (last.current is Block.Paragraph && last.value.text.isEmpty()) { focusTarget = last.key; focused = last.key; return }
        apply(state.insertBlockAfter(last.key, BlockType.PARAGRAPH))
    }

    /** The block changed outside the field (drag swaps): count it. */
    internal fun moved(r: EditResult) { if (r is EditResult.Focus) bump() }
}

/**
 * The block list: a [LazyColumn] with [header] items (title, meta line, tags) first and one row per block, long-press
 * dragging by each row's handle (other rows slide aside unless reduced motion is on), and a tap target below the last block.
 */
@Composable
fun BlockEditor(
    c: EditorController,
    modifier: Modifier = Modifier,
    listState: LazyListState = rememberLazyListState(),
    contentPadding: PaddingValues = PaddingValues(0.dp),
    header: LazyListScope.() -> Unit = {},
) {
    val state = c.state
    val numbers by remember(state) { derivedStateOf { state.displayNumbers() } }
    var dragKey by remember { mutableLongStateOf(-1L) }
    var dragOffset by remember { mutableFloatStateOf(0f) }
    val reduced = LocalReducedMotion.current

    fun swapIfCrossed(key: Long) {
        val infos = listState.layoutInfo.visibleItemsInfo
        val me = infos.firstOrNull { it.key == key } ?: return
        val centre = me.offset + me.size / 2f + dragOffset
        val other = infos.firstOrNull { it.key != key && it.key is Long && centre > it.offset && centre < it.offset + it.size } ?: return
        val to = state.blocks.indexOfFirst { it.key == other.key }
        val from = state.blocks.indexOfFirst { it.key == key }
        if (to < 0 || from < 0) return
        val newOffset = if (to < from) other.offset else other.offset + other.size - me.size
        val r = state.moveTo(key, to, record = false)
        if (r is EditResult.Focus) { dragOffset += me.offset - newOffset; c.moved(r) }
    }

    // Auto-scroll while a block is held near the top or bottom edge; the block stays under the finger.
    val edge = with(androidx.compose.ui.platform.LocalDensity.current) { 72.dp.toPx() }
    LaunchedEffect(dragKey) {
        if (dragKey < 0) return@LaunchedEffect
        while (true) {
            withFrameNanos { }
            val info = listState.layoutInfo
            val me = info.visibleItemsInfo.firstOrNull { it.key == dragKey } ?: continue
            val centre = me.offset + me.size / 2f + dragOffset
            val top = info.viewportStartOffset + edge
            val bottom = info.viewportEndOffset - edge
            val speed = when {
                centre < top -> -(top - centre).coerceAtMost(edge) / edge * 24f
                centre > bottom -> (centre - bottom).coerceAtMost(edge) / edge * 24f
                else -> 0f
            }
            if (speed != 0f) {
                val used = listState.scrollBy(speed)
                dragOffset += used
                swapIfCrossed(dragKey)
            }
        }
    }

    LazyColumn(modifier, state = listState, contentPadding = contentPadding) {
        header()
        itemsIndexed(state.blocks, key = { _, s -> s.key }) { i, s ->
            val dragging = dragKey == s.key
            val handle = Modifier.pointerInput(c, s.key) {
                detectDragGesturesAfterLongPress(
                    onDragStart = { dragKey = s.key; dragOffset = 0f },
                    onDrag = { change, amount -> change.consume(); dragOffset += amount.y; swapIfCrossed(s.key) },
                    onDragEnd = { state.endGesture(s.key); c.moved(EditResult.Focus(s.key)); dragKey = -1L; dragOffset = 0f },
                    onDragCancel = { state.endGesture(s.key); c.moved(EditResult.Focus(s.key)); dragKey = -1L; dragOffset = 0f },
                )
            }
            val m = when {
                dragging -> Modifier.zIndex(1f).graphicsLayer { translationY = dragOffset }
                reduced -> Modifier
                else -> itemMotion()
            }
            BlockRow(c, s, i, numbers.getOrNull(i), handle, m)
        }
        item(key = "tail") {
            // Keyed by the controller: the desk's edit of this note brings a new one, and a tap on the old one wrote its old text back.
            Box(Modifier.fillMaxWidth().height(160.dp).pointerInput(c) { detectTapGestures { c.tapBelow() } })
        }
    }
}
