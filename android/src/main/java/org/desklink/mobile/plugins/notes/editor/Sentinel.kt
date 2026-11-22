/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes.editor

import androidx.compose.ui.platform.ClipboardManager
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.OffsetMapping
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.input.TransformedText
import androidx.compose.ui.text.input.VisualTransformation

/**
 * A soft keyboard sends no key event for Backspace at offset 0, so each block's FIELD text starts with an invisible
 * zero-width sentinel: Backspace at the start deletes it, which [BlockRow] sees as "the sentinel went" and routes to
 * `mergeWithPrevious`. The sentinel exists only at the field boundary: [show] adds it, [strip] removes it (and every
 * other one) with the selection and composition mapped, so [EditorState] values, the body, counts, undo snapshots
 * and the clipboard (see [CleanClipboard]) never hold it.
 */
object Sentinel {
    const val CHAR = '​'

    /** The field value for an engine value: the sentinel in front, caret and composition shifted past it. */
    fun show(v: TextFieldValue): TextFieldValue = TextFieldValue(
        CHAR + v.text, TextRange(v.selection.start + 1, v.selection.end + 1), v.composition?.let { TextRange(it.start + 1, it.end + 1) },
    )

    /** The engine value for a field value: no sentinel anywhere, offsets moved back (a caret before it lands at 0). */
    fun strip(v: TextFieldValue): TextFieldValue {
        if (CHAR !in v.text) return v
        fun at(o: Int) = o - v.text.substring(0, o.coerceIn(0, v.text.length)).count { it == CHAR }
        return TextFieldValue(
            v.text.replace(CHAR.toString(), ""), TextRange(at(v.selection.start), at(v.selection.end)), v.composition?.let { TextRange(at(it.start), at(it.end)) },
        )
    }

    fun strip(s: AnnotatedString): AnnotatedString = if (CHAR in s.text) AnnotatedString(s.text.replace(CHAR.toString(), "")) else s
}

/** Runs [inner] on the text after the sentinel and puts the sentinel back in front, with the offsets mapped through both. */
class SentinelTransformation(private val inner: VisualTransformation) : VisualTransformation {
    override fun filter(text: AnnotatedString): TransformedText {
        if (!text.text.startsWith(Sentinel.CHAR)) return inner.filter(text)
        val t = inner.filter(AnnotatedString(text.text.substring(1)))
        val out = AnnotatedString.Builder().apply { append(Sentinel.CHAR.toString()); append(t.text) }.toAnnotatedString()
        val m = t.offsetMapping
        return TransformedText(out, object : OffsetMapping {
            override fun originalToTransformed(offset: Int) = if (offset <= 0) 0 else m.originalToTransformed(offset - 1) + 1
            override fun transformedToOriginal(offset: Int) = if (offset <= 0) 0 else m.transformedToOriginal(offset - 1) + 1
        })
    }
}

/** A clipboard that never takes the sentinel in or out (copy, cut and select-all copy go through [setText]). */
class CleanClipboard(private val d: ClipboardManager) : ClipboardManager by d {
    override fun setText(annotatedString: AnnotatedString) = d.setText(Sentinel.strip(annotatedString))
    override fun getText(): AnnotatedString? = d.getText()?.let { Sentinel.strip(it) }
}
