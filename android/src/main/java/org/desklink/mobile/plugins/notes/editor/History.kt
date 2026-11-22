package org.desklink.mobile.plugins.notes.editor

import androidx.compose.ui.text.TextRange

/** One undo step: the serialised body, where the caret was (block key and index; keys do not survive a restore) and the selection. */
data class Snapshot(val body: String, val focusKey: Long, val focusIndex: Int, val selection: TextRange)

/**
 * Snapshot undo/redo, memory only. Typing within [coalesceMs] of the previous typing is one step; a structural
 * push (split, merge, move, type change, todo toggle) always starts a new step and ends any run of typing.
 */
class History(
    private val now: () -> Long = System::currentTimeMillis,
    private val cap: Int = 100,
    private val coalesceMs: Long = 700,
) {
    private val undoStack = ArrayDeque<Snapshot>()
    private val redoStack = ArrayDeque<Snapshot>()
    private var current: Snapshot? = null
    private var typing = false
    private var lastAt = 0L

    val canUndo get() = undoStack.isNotEmpty()
    val canRedo get() = redoStack.isNotEmpty()

    /** The body of the state now shown, or null before the first [reset]. */
    val currentBody: String? get() = current?.body

    /** Starts over at [s] (a note was opened). */
    fun reset(s: Snapshot) { undoStack.clear(); redoStack.clear(); current = s; typing = false }

    /** Records [s] as the new state. A push that changes nothing in the body is not a step. */
    fun push(s: Snapshot, structural: Boolean) {
        val cur = current
        if (cur == null) { current = s; return }
        if (!structural && s.body == cur.body) { current = s; return }
        val t = now()
        if (!structural && typing && t - lastAt <= coalesceMs && undoStack.isNotEmpty()) {
            current = s
        } else {
            undoStack.addLast(cur)
            if (undoStack.size > cap) undoStack.removeFirst()
            redoStack.clear()
            current = s
        }
        typing = !structural
        lastAt = t
    }

    /** The state before the last step, or null. */
    fun undo(): Snapshot? {
        val prev = undoStack.removeLastOrNull() ?: return null
        current?.let { redoStack.addLast(it) }
        current = prev
        typing = false
        return prev
    }

    fun redo(): Snapshot? {
        val next = redoStack.removeLastOrNull() ?: return null
        current?.let { undoStack.addLast(it) }
        current = next
        typing = false
        return next
    }
}
