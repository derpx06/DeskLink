package org.desklink.mobile.plugins.notes.editor

import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.snapshots.SnapshotStateList
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.TextFieldValue
import org.desklink.mobile.plugins.notes.editor.Block.*

/** One editor row: a stable [key] for the list, its [block] (structure) and the live field [value]. */
data class BlockState(val key: Long, val block: Block, val value: TextFieldValue) {
    /** The block with the field's text applied. */
    val current: Block get() = if (block.text == value.text) block else block.withText(value.text)
    val type: BlockType get() = current.type
}

/** What an operation did: moved focus (to a block key and a selection in it), changed nothing, or was refused as too long. */
sealed interface EditResult {
    data class Focus(val key: Long, val selection: TextRange = TextRange(0)) : EditResult
    data object NoOp : EditResult
    data object TooLong : EditResult
}

data class OutlineItem(val key: Long, val level: Int, val title: String)

/**
 * The editor's state: one [BlockState] per block. Operations mutate [blocks] (a Compose snapshot list, one change per
 * operation) and return an [EditResult]; each one that changes the note is pushed on [history]. [fits] is the size
 * guard (give it `Shelf::syncable`): an operation that GROWS the body past it is refused with [EditResult.TooLong].
 */
class EditorState(
    initial: List<Block>,
    private val fits: (String) -> Boolean = { true },
    val history: History = History(),
) {
    val blocks: SnapshotStateList<BlockState> = mutableStateListOf()
    private var nextKey = 1L

    init {
        blocks.addAll(initial.ifEmpty { listOf(Paragraph("")) }.map { mk(it) })
        history.reset(snapshot(blocks[0].key, TextRange(0)))
    }

    companion object {
        fun fromBody(body: String, fits: (String) -> Boolean = { true }, history: History = History()) =
            EditorState(BlockParser.parse(body), fits, history)

        private val SHORTCUTS = listOf(
            "### " to BlockType.H3, "## " to BlockType.H2, "# " to BlockType.H1,
            "- " to BlockType.BULLET, "* " to BlockType.BULLET, "1. " to BlockType.NUMBERED,
            "[] " to BlockType.TODO, "[ ] " to BlockType.TODO, "> " to BlockType.QUOTE,
            "```" to BlockType.CODE, "---" to BlockType.DIVIDER,
        )
    }

    private fun mk(b: Block, sel: TextRange = TextRange(0)) = BlockState(nextKey++, b, TextFieldValue(b.text, sel))
    private fun BlockState.withText(t: String, sel: TextRange) = copy(block = current.withText(t), value = TextFieldValue(t, sel))
    private fun body(l: List<BlockState>) = BlockParser.serialise(BlockParser.renumbered(l.map { it.current }))
    private fun index(key: Long) = blocks.indexOfFirst { it.key == key }
    private fun snapshot(key: Long, sel: TextRange) = Snapshot(body(blocks), key, index(key).coerceAtLeast(0), sel)

    // ---- reading ----------------------------------------------------------------------------------------------

    /** The note body (numbered runs renumbered). The caller clamps it with `NotesStore.fit` as it always does. */
    fun toBody(): String = body(blocks)

    fun wouldExceed(maxChars: Int, extra: Int = 0) = toBody().length + extra > maxChars

    /** The number to show for each block (null when it is not numbered). */
    fun displayNumbers(): List<Int?> = BlockParser.renumbered(blocks.map { it.current }).map { (it as? Numbered)?.number }

    /** Words (runs holding a letter or digit) in every block's text; markers and dividers are not counted. */
    val wordCount: Int get() = blocks.sumOf { s ->
        s.value.text.split(Regex("\\s+")).count { w -> w.any { it.isLetterOrDigit() } }
    }

    /** Characters of text (line breaks and markers not counted). */
    val charCount: Int get() = blocks.sumOf { s -> s.value.text.count { it != '\n' } }

    fun outline(): List<OutlineItem> = blocks.mapNotNull { s ->
        (s.current as? Heading)?.let { OutlineItem(s.key, it.level, s.value.text.trim()) }
    }

    fun tags(): List<String> = Tags.extract(toBody())

    fun slashQuery(key: Long): SlashQuery? {
        val s = blocks.getOrNull(index(key)) ?: return null
        val b = s.current
        if (b.isMultiLine || b is Divider) return null
        return SlashMenu.detect(s.value)
    }

    // ---- mutation plumbing --------------------------------------------------------------------------------------

    private fun commit(structural: Boolean, mutate: (MutableList<BlockState>) -> EditResult.Focus?): EditResult {
        val old = toBody()
        val copy = blocks.toMutableList()
        val f = mutate(copy) ?: return EditResult.NoOp
        if (copy.isEmpty()) copy += mk(Paragraph(""))
        val nb = body(copy)
        if (nb.length > old.length && !fits(nb)) return EditResult.TooLong
        blocks.clear()
        blocks.addAll(copy)
        history.push(snapshot(f.key, f.selection), structural)
        return f
    }

    // ---- typing -------------------------------------------------------------------------------------------------

    /**
     * A field edit. A markdown shortcut (`# `, `## `, `### `, `- `, `* `, `1. `, `[] `, `> `, three backticks, `---`)
     * at the start of a [Paragraph] converts the block and strips the trigger, only when the edit appended exactly
     * that one character at the caret and the IME is not composing (`value.composition != null` never converts).
     */
    fun update(key: Long, value: TextFieldValue): EditResult {
        val idx = index(key)
        if (idx < 0) return EditResult.NoOp
        val old = blocks[idx]
        if (value.composition == null && old.current is Paragraph) {
            val hit = SHORTCUTS.firstOrNull { (t, _) ->
                value.text.startsWith(t) && !old.value.text.startsWith(t) &&
                    value.text.length == old.value.text.length + 1 && value.selection.collapsed && value.selection.start == t.length
            }
            if (hit != null && !(hit.second == BlockType.DIVIDER && value.text.length > 3)) {
                val r = commit(true) { l -> retype(l, idx, hit.second, value.text.substring(hit.first.length)) }
                if (r !is EditResult.NoOp) return r
            }
        }
        val copy = blocks.toMutableList()
        copy[idx] = old.copy(value = value)
        if (value.text.length > old.value.text.length && !fits(body(copy))) return EditResult.TooLong
        blocks[idx] = old.copy(value = value)
        history.push(snapshot(key, value.selection), false)
        return EditResult.Focus(key, value.selection)
    }

    // ---- structure ----------------------------------------------------------------------------------------------

    /** Enter at [offset]. */
    fun splitAt(key: Long, offset: Int): EditResult = commit(true) { l ->
        val idx = l.indexOfFirst { it.key == key }
        if (idx < 0) return@commit null
        val st = l[idx]
        val b = st.current
        val text = st.value.text
        val off = offset.coerceIn(0, text.length)
        when {
            b is Divider -> insertAfter(l, idx, BlockType.PARAGRAPH)
            b.isMultiLine -> {
                if (b is Code && off == text.length && text.endsWith("\n")) {
                    l[idx] = st.withText(text.dropLast(1), TextRange(text.length - 1))
                    insertAfter(l, idx, BlockType.PARAGRAPH)
                } else {
                    l[idx] = st.withText(text.substring(0, off) + "\n" + text.substring(off), TextRange(off + 1))
                    EditResult.Focus(key, TextRange(off + 1))
                }
            }
            text.isEmpty() && (b.isListItem || b is Quote || b is Callout) -> {
                l[idx] = mk(Paragraph("")).copy(key = key)
                EditResult.Focus(key)
            }
            b is Heading && off == 0 && text.isNotEmpty() -> {
                val ns = mk(Paragraph(""))
                l.add(idx, ns)
                EditResult.Focus(key)
            }
            else -> {
                val tail = text.substring(off)
                val nb: Block = when (b) {
                    is Bullet -> b.copy(text = tail)
                    is Numbered -> b.copy(number = b.number + 1, text = tail)
                    is Todo -> b.copy(checked = false, text = tail)
                    is Quote -> Quote(tail)
                    else -> Paragraph(tail)
                }
                l[idx] = st.withText(text.substring(0, off), TextRange(off))
                val ns = mk(nb)
                l.add(idx + 1, ns)
                EditResult.Focus(ns.key)
            }
        }
    }

    /** Backspace at offset 0: a block that is not a paragraph turns into one first; a paragraph joins the one above. */
    fun mergeWithPrevious(key: Long): EditResult = commit(true) { l ->
        val idx = l.indexOfFirst { it.key == key }
        if (idx < 0) return@commit null
        val st = l[idx]
        val b = st.current
        val text = st.value.text
        when {
            b is Divider -> removeAt(l, idx)
            b !is Paragraph -> {
                if (b.isMultiLine && text.isNotEmpty()) return@commit null
                l[idx] = BlockState(key, Paragraph(text), TextFieldValue(text, TextRange(0)))
                EditResult.Focus(key)
            }
            idx == 0 -> null
            else -> {
                val prev = l[idx - 1]
                val pb = prev.current
                when {
                    pb is Divider -> { l.removeAt(idx - 1); EditResult.Focus(key) }
                    pb.isMultiLine -> if (text.isEmpty()) { l.removeAt(idx); EditResult.Focus(prev.key, TextRange(prev.value.text.length)) } else null
                    else -> {
                        val at = prev.value.text.length
                        l[idx - 1] = prev.withText(prev.value.text + text, TextRange(at))
                        l.removeAt(idx)
                        EditResult.Focus(prev.key, TextRange(at))
                    }
                }
            }
        }
    }

    /** Turns the block into [type] keeping its text (a divider/table/toggle on a block with text is added after it). */
    fun setType(key: Long, type: BlockType): EditResult = commit(true) { l ->
        val idx = l.indexOfFirst { it.key == key }
        if (idx < 0) null else retype(l, idx, type, l[idx].value.text)
    }

    /** [setType], or back to a paragraph when the block already is [type] (toolbar buttons). */
    fun toggleType(key: Long, type: BlockType): EditResult {
        val s = blocks.getOrNull(index(key)) ?: return EditResult.NoOp
        return setType(key, if (s.type == type) BlockType.PARAGRAPH else type)
    }

    fun indent(key: Long): EditResult = commit(true) { l ->
        val idx = l.indexOfFirst { it.key == key }
        if (idx <= 0) return@commit null
        val b = l[idx].current
        val prev = l[idx - 1].current
        if (!b.isListItem || !prev.isListItem) return@commit null
        val lv = minOf(b.listLevel + 1, prev.listLevel + 1, Block.MAX_LEVEL)
        if (lv == b.listLevel) null else relevel(l, idx, lv)
    }

    fun outdent(key: Long): EditResult = commit(true) { l ->
        val idx = l.indexOfFirst { it.key == key }
        if (idx < 0) return@commit null
        val b = l[idx].current
        if (!b.isListItem || b.listLevel == 0) null else relevel(l, idx, b.listLevel - 1)
    }

    fun moveUp(key: Long): EditResult = moveTo(key, index(key) - 1)
    fun moveDown(key: Long): EditResult = moveTo(key, index(key) + 1)

    /** Moves the block so it ends at [target] in the list. */
    fun moveTo(key: Long, target: Int): EditResult = commit(true) { l ->
        val idx = l.indexOfFirst { it.key == key }
        if (idx < 0 || target !in l.indices || target == idx) return@commit null
        val s = l.removeAt(idx)
        l.add(target, s)
        EditResult.Focus(key, s.value.selection)
    }

    fun toggleTodo(key: Long): EditResult = commit(true) { l ->
        val idx = l.indexOfFirst { it.key == key }
        if (idx < 0) return@commit null
        val st = l[idx]
        val b = st.current as? Todo ?: return@commit null
        l[idx] = st.copy(block = b.copy(checked = !b.checked))
        EditResult.Focus(key, st.value.selection)
    }

    fun insertBlockAfter(key: Long, type: BlockType): EditResult = commit(true) { l ->
        val idx = l.indexOfFirst { it.key == key }
        if (idx < 0) null else insertAfter(l, idx, type)
    }

    fun deleteBlock(key: Long): EditResult = commit(true) { l ->
        val idx = l.indexOfFirst { it.key == key }
        if (idx < 0) null else removeAt(l, idx)
    }

    /** Applies a slash-menu choice: removes `/filter` and converts the block. Disabled items do nothing. */
    fun applySlash(key: Long, q: SlashQuery, item: SlashItem): EditResult {
        val type = item.type
        if (!item.enabled || type == null) return EditResult.NoOp
        return commit(true) { l ->
            val idx = l.indexOfFirst { it.key == key }
            if (idx < 0) return@commit null
            val t = l[idx].value.text
            val s = q.start.coerceIn(0, t.length)
            val e = q.end.coerceIn(s, t.length)
            val rest = t.removeRange(s, e)
            l[idx] = l[idx].withText(rest, TextRange(s))
            retype(l, idx, type, rest)
        }
    }

    // ---- history ------------------------------------------------------------------------------------------------

    fun undo(): EditResult = history.undo()?.let { restore(it) } ?: EditResult.NoOp
    fun redo(): EditResult = history.redo()?.let { restore(it) } ?: EditResult.NoOp

    private fun restore(s: Snapshot): EditResult {
        val parsed = BlockParser.parse(s.body)
        blocks.clear()
        blocks.addAll(parsed.map { mk(it) })
        val at = s.focusIndex.coerceIn(0, blocks.size - 1)
        val len = blocks[at].value.text.length
        val sel = TextRange(s.selection.start.coerceIn(0, len), s.selection.end.coerceIn(0, len))
        blocks[at] = blocks[at].copy(value = blocks[at].value.copy(selection = sel))
        return EditResult.Focus(blocks[at].key, sel)
    }

    // ---- helpers (operate on a working copy) --------------------------------------------------------------------

    private fun relevel(l: MutableList<BlockState>, idx: Int, lv: Int): EditResult.Focus {
        val st = l[idx]
        val nb = when (val b = st.current) {
            is Bullet -> b.copy(level = lv)
            is Numbered -> b.copy(level = lv, number = 1)
            is Todo -> b.copy(level = lv)
            else -> b
        }
        l[idx] = st.copy(block = nb)
        return EditResult.Focus(st.key, st.value.selection)
    }

    private fun removeAt(l: MutableList<BlockState>, idx: Int): EditResult.Focus {
        l.removeAt(idx)
        return when {
            l.isEmpty() -> { val n = mk(Paragraph("")); l.add(n); EditResult.Focus(n.key) }
            idx > 0 -> EditResult.Focus(l[idx - 1].key, TextRange(l[idx - 1].value.text.length))
            else -> EditResult.Focus(l[0].key)
        }
    }

    private fun insertAfter(l: MutableList<BlockState>, idx: Int, type: BlockType): EditResult.Focus {
        val lv = l[idx].current.let { if (it.isListItem) it.listLevel else 0 }
        val nb = make(type, "", lv)
        val ns = mk(nb)
        l.add(idx + 1, ns)
        return if (nb is Divider) trailingParagraph(l, idx + 1) else EditResult.Focus(ns.key)
    }

    /** Focus on the block after a divider, adding a paragraph when the divider is last. */
    private fun trailingParagraph(l: MutableList<BlockState>, divIdx: Int): EditResult.Focus {
        if (divIdx + 1 >= l.size) l.add(mk(Paragraph("")))
        return EditResult.Focus(l[divIdx + 1].key)
    }

    private fun make(type: BlockType, text: String, level: Int): Block = when (type) {
        BlockType.H1 -> Heading(1, text); BlockType.H2 -> Heading(2, text); BlockType.H3 -> Heading(3, text)
        BlockType.PARAGRAPH -> Paragraph(text)
        BlockType.BULLET -> Bullet(level, text)
        BlockType.NUMBERED -> Numbered(level, 1, text)
        BlockType.TODO -> Todo(false, level, text)
        BlockType.QUOTE -> Quote(text)
        BlockType.CODE -> Code("", if (text.isEmpty()) emptyList() else text.split("\n"))
        BlockType.DIVIDER -> Divider()
        BlockType.CALLOUT -> Callout("note", text)
        BlockType.TABLE -> Table(listOf(listOf("", ""), listOf("---", "---"), listOf("", "")))
        BlockType.TOGGLE -> Toggle(text, listOf(Paragraph("")))
        BlockType.RAW -> Raw(text.split("\n"))
    }

    /** Turns row [idx] into [type] with [text]; see [setType]. */
    private fun retype(l: MutableList<BlockState>, idx: Int, type: BlockType, text: String): EditResult.Focus? {
        val st = l[idx]
        val old = st.current
        if (old.isMultiLine) {
            if (type != BlockType.PARAGRAPH) return null
            val parts = text.split("\n").map { mk(Paragraph(it)) }
            l.removeAt(idx)
            l.addAll(idx, parts)
            return EditResult.Focus(parts.first().key)
        }
        val lv = if (old.isListItem) old.listLevel else 0
        val adds = type == BlockType.DIVIDER || type == BlockType.TABLE || type == BlockType.TOGGLE
        if (adds && text.isNotEmpty() && type != BlockType.TOGGLE) {
            val ns = mk(make(type, "", lv))
            l.add(idx + 1, ns)
            return if (type == BlockType.DIVIDER) trailingParagraph(l, idx + 1) else EditResult.Focus(ns.key)
        }
        val nb = make(type, text, lv)
        l[idx] = BlockState(st.key, nb, TextFieldValue(nb.text, TextRange(if (nb is Toggle) nb.text.length else 0)))
        return if (nb is Divider) trailingParagraph(l, idx) else EditResult.Focus(st.key, l[idx].value.selection)
    }
}
