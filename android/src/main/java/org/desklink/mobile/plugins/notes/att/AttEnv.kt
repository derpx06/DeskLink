/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes.att

import android.content.Context
import android.net.Uri
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.TextFieldValue
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.desklink.mobile.R
import org.desklink.mobile.plugins.notes.NoteMeta
import org.desklink.mobile.plugins.notes.editor.Block
import org.desklink.mobile.plugins.notes.editor.EditResult
import org.desklink.mobile.plugins.notes.editor.EditorController
import org.desklink.mobile.ui.compose.components.DeskToast

/** Storing what was picked goes on when the editor closes or the phone is turned: the copy was cut off and never named in the note. */
private val imports = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)

/**
 * What the editor gives the attachment UI: the note it edits and its live manifest, and where lines go. One per open note;
 * [launch] starts a picker (set by the pickers composable), [menu] is the attach menu's open state.
 */
class AttEnv(
    val context: Context,
    val scope: CoroutineScope,
    /** The note's id once it is saved, or null; [ensureNote] saves a new note and returns its id. */
    val noteId: () -> String?,
    val ensureNote: () -> String?,
    val c: EditorController,
    /** What is open over the note, kept when the phone is turned. */
    kept: AttOpen = AttOpen(),
) {
    var meta: NoteMeta by mutableStateOf(NoteMeta.EMPTY)
    /** The editor was left (or shows a newer version): what is still being stored goes into the note itself, not the screen. */
    var gone = false
    var menu by mutableStateOf(false)
    var viewing by kept.viewing
    var gallery by kept.gallery

    /** The attachment being renamed: (hash, the name as typed so far), or null. */
    var renameTarget by kept.rename

    /** Opens the picker named [what]: `image` (photo or video), `file`, `camera`, `paste`. Set by [rememberAttPickers]. */
    var launch: (String) -> Unit = {}

    /** The picker that replaces [hash]'s attachment. */
    var replace: (String) -> Unit = {}

    /** "Save to…" for [hash]. */
    var save: (String) -> Unit = {}

    fun toast(text: String) = DeskToast.show(context, text)

    /** Stores [uris] in this note and puts their lines into the body; refusals are said, never silent. */
    fun attach(uris: List<Uri>, replacing: String? = null) {
        val id = noteId() ?: ensureNote() ?: return toast(context.getString(R.string.att_err_no_note))
        imports.launch {
            val lines = mutableListOf<String>()
            var warn = false
            for (uri in uris.take(AttLimitsUi.PICK_AT_ONCE)) {
                val r = withContext(Dispatchers.IO) { Attachments.add(context, id, Attachments.describe(context, uri)) }
                when (r) {
                    is AttImport.Result.Added -> { lines += AttRef.forEntry(r.hash, r.entry).line(); warn = warn || r.warn }
                    is AttImport.Result.Refused -> toast(AttMessages.refusal(context, r))
                }
            }
            if (lines.isEmpty()) return@launch
            if (gone) {
                if (!withContext(Dispatchers.IO) { Attachments.nameIn(context, id, lines, replacing) }) toast(context.getString(R.string.att_err_no_note))
            } else if (replacing != null) {
                lines.firstOrNull()?.let { l -> setLine(replacing, l) }
                // The same file picked again is the same attachment: it stays.
                if (lines.none { AttRef.parse(it)?.hash == replacing }) withContext(Dispatchers.IO) { Attachments.remove(context, id, replacing) }
                lines.drop(1).takeIf { it.isNotEmpty() }?.let(::insert)
            } else insert(lines)
            if (warn) toast(context.getString(R.string.att_warn_store))
        }
    }

    /** A photo the camera wrote to [file]: stored, then the file is deleted whatever happened. */
    fun attachCameraFile(file: java.io.File) {
        val id = noteId() ?: ensureNote() ?: run { file.delete(); return toast(context.getString(R.string.att_err_no_note)) }
        imports.launch {
            try {
                val r = withContext(Dispatchers.IO) {
                    if (file.length() <= 0) AttImport.Result.Refused("unreadable")
                    else Attachments.add(context, id, Picked(file.name, "image/jpeg", file.length()) { file.inputStream() })
                }
                when (r) {
                    is AttImport.Result.Added -> {
                        val line = listOf(AttRef.forEntry(r.hash, r.entry).line())
                        if (!gone) insert(line)
                        else if (!withContext(Dispatchers.IO) { Attachments.nameIn(context, id, line) }) toast(context.getString(R.string.att_err_no_note))
                    }
                    is AttImport.Result.Refused -> toast(AttMessages.refusal(context, r))
                }
            } finally {
                file.delete()
            }
        }
    }

    // ---- the body --------------------------------------------------------------------------------------------

    fun insert(lines: List<String>) {
        val key = c.target()?.key ?: return
        c.apply(c.state.insertLines(key, lines))
    }

    /** The editor blocks that reference [hash]. */
    fun blocks(hash: String): List<Long> = c.state.blocks.filter { (it.current as? Block.Paragraph)?.text?.let(AttRef::parse)?.hash == hash }.map { it.key }

    private fun setLine(hash: String, line: String) {
        blocks(hash).forEach { k -> c.apply(c.state.update(k, TextFieldValue(line, TextRange(line.length)))) }
    }

    fun rename(hash: String, name: String) {
        val ref = blocks(hash).firstNotNullOfOrNull { k -> c.state.blocks.firstOrNull { it.key == k }?.let { AttRef.parse(it.value.text) } } ?: return
        setLine(hash, ref.copy(name = name.trim().replace('\n', ' ').take(80)).line())
    }

    /** Removes the attachment from the note: its lines go, the manifest entry is tombstoned, the blob waits out its 7 days. */
    fun remove(hash: String) {
        val id = noteId() ?: return
        blocks(hash).forEach { c.apply(c.state.deleteBlock(it)) }
        scope.launch {
            withContext(Dispatchers.IO) { Attachments.remove(context, id, hash) }
            toast(context.getString(R.string.att_removed))
        }
    }
}

/** The picture, the list and the rename dialog open over a note; [Saver] brings them back after the phone is turned. */
class AttOpen(viewing: String? = null, gallery: Boolean = false, rename: Pair<String, String>? = null) {
    val viewing = mutableStateOf(viewing)
    val gallery = mutableStateOf(gallery)
    val rename = mutableStateOf(rename)

    companion object {
        val Saver = androidx.compose.runtime.saveable.listSaver<AttOpen, Any?>(
            save = { listOf(it.viewing.value, it.gallery.value, it.rename.value?.first, it.rename.value?.second) },
            restore = { AttOpen(it[0] as String?, it[1] as Boolean, (it[2] as String?)?.let { hash -> hash to (it[3] as String) }) },
        )
    }
}

/** How many a single pick may bring in (the note's own limit still applies and is reported). */
object AttLimitsUi {
    const val PICK_AT_ONCE = 20
}

/** The note-level entry for a transfer failure or a refusal: nothing here names a file. */
@Composable
internal fun attNameOr(ref: AttRef, entry: Map<String, Any?>?): String = ref.name.ifBlank { entry?.get("n") as? String ?: "" }
