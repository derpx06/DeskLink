/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */
package org.desklink.mobile.plugins.notes

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsBottomHeight
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.isCtrlPressed
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import org.desklink.mobile.R
import org.desklink.mobile.plugins.notes.NotesActivity.Companion.NEW
import org.desklink.mobile.plugins.notes.editor.BlockEditor
import org.desklink.mobile.plugins.notes.editor.EditorController
import org.desklink.mobile.plugins.notes.editor.EditorHeader
import org.desklink.mobile.plugins.notes.editor.EditorState
import org.desklink.mobile.plugins.notes.editor.EditorToolbar
import org.desklink.mobile.plugins.notes.editor.MetaLine
import org.desklink.mobile.plugins.notes.editor.TagsRow
import org.desklink.mobile.plugins.notes.editor.rememberCounts
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.components.DeskToast
import org.desklink.mobile.ui.compose.components.glass
import org.desklink.mobile.ui.compose.screenTopPadding
import org.desklink.mobile.ui.compose.tokens

/**
 * The note editor: a title and a column of blocks ([BlockEditor]) over the note's markdown body. Everything here is the save
 * and race logic of the old editor, unchanged: [shown] is the `modified` this editor opened or last saved, every save goes through
 * [NotesStore.editNote] with it as `loaded` (a newer version that landed meanwhile becomes a sibling, not an overwrite), a
 * newer stored version replaces the screen only while nothing here is unsaved, a note deleted on the computer closes the editor.
 */
@Composable
internal fun NotesUi.EditorScreen(start: String, embedded: Boolean, inPane: Boolean, onTagClick: (String) -> Unit, onDone: () -> Unit) {
    val t = tokens
    val context = LocalContext.current
    val focusManager = androidx.compose.ui.platform.LocalFocusManager.current
    var id by rememberSaveable { mutableStateOf(start.takeIf { it != NEW }) }
    val first = remember { id?.let { NotesStore.note(context, it) } }
    // A draft the store does not have (a body over the cap, kept across a rotation) wins over the stored note.
    val hadDraft = remember { NoteDrafts.get(NoteDrafts.key(id)) != null }
    val draft = remember { NoteDrafts.valid(NoteDrafts.key(id), first?.modified ?: 0L) }
    if (hadDraft && draft == null) {
        LaunchedEffect(Unit) { DeskToast.show(context, R.string.notes_draft_discarded, true) }
    }
    var title by rememberSaveable { mutableStateOf(draft?.title ?: first?.title.orEmpty()) }
    // A big note in the saved-state Bundle crashes the activity stop (TransactionTooLarge): only a small body goes in it, and a
    // large one is restored from the notes store (flushed at onStop).
    var body by rememberSaveable(stateSaver = CappedText) { mutableStateOf(draft?.body ?: first?.body.orEmpty()) }
    var pinned by rememberSaveable { mutableStateOf(draft?.pinned ?: first?.pinned ?: false) }
    var source by rememberSaveable { mutableStateOf(false) }
    /** The version shown: a newer one from the desk replaces it while nothing here is unsaved. */
    var shown by rememberSaveable { mutableStateOf(first?.modified ?: 0L) }
    var dirty by remember { mutableStateOf(false) }
    var trashed by remember { mutableStateOf(first?.isTrashed == true) }
    var archived by remember { mutableStateOf(first?.isArchived == true) }
    var refused by remember { mutableStateOf(false) }
    var state by remember { mutableStateOf(EditorState.fromBody(body, Shelf::syncable)) }

    fun save() {
        // Over the cap: kept in the editor and in memory, not saved (the banner says why).
        if (dirty && !Shelf.syncable(body)) NoteDrafts.put(NoteDrafts.key(id), NoteDrafts.Draft(title, body, pinned, shown))
        if (!dirty || !Shelf.syncable(body)) return
        dirty = false
        NoteDrafts.clear(NoteDrafts.key(id))
        val current = id
        if (current == null) {
            if (title.isBlank() && body.isBlank()) return
            id = NotesStore.newNote(context, title, body) ?: return DeskToast.show(context, R.string.notes_full)
        } else {
            // The version this save left, read in the same step as the save: a read afterwards could be the desk's edit that
            // landed in between, which the next save would then type over without a word.
            NotesStore.editNote(context, current, loaded = shown) { it.copy(title = title, body = body, pinned = pinned) }?.let { shown = it }
            return
        }
        shown = id?.let { NotesStore.note(context, it)?.modified } ?: shown
    }

    val st = state
    val c = remember(st, trashed) {
        EditorController(st, readOnly = trashed, onEdited = { body = st.toBody(); dirty = true; refused = false }, onRefused = { refused = true })
    }

    // Autosave half a second after the last keystroke, and on leaving.
    LaunchedEffect(title, body, pinned) {
        if (dirty && !Shelf.syncable(body)) NoteDrafts.put(NoteDrafts.key(id), NoteDrafts.Draft(title, body, pinned, shown))
        if (dirty) {
            delay(500)
            save()
        }
    }
    val latestSave by rememberUpdatedState(::save)
    DisposableEffect(Unit) { onDispose { latestSave() } }

    val revision by NotesStore.revision.collectAsState()
    LaunchedEffect(revision, dirty) {
        val current = id ?: return@LaunchedEffect
        val stored = NotesStore.note(context, current)
        if (stored == null) return@LaunchedEffect onDone() // deleted on the desk
        trashed = stored.isTrashed
        archived = stored.isArchived
        if (stored.modified != shown && !dirty) {
            title = stored.title
            if (stored.body != body) { body = stored.body; state = EditorState.fromBody(body, Shelf::syncable) }
            pinned = stored.pinned
            shown = stored.modified
        }
    }

    // Attachments (notes-att-v1): the note's manifest follows the store; a new note is saved first so the blob has a note to belong to.
    val attScope = androidx.compose.runtime.rememberCoroutineScope()
    val att = remember(c) {
        org.desklink.mobile.plugins.notes.att.AttEnv(context, attScope, { id }, {
            id ?: NotesStore.newNote(context, title, body)?.also { made -> id = made; dirty = false; shown = NotesStore.note(context, made)?.modified ?: shown }
        }, c)
    }
    att.meta = remember(revision, id) { id?.let { NotesStore.note(context, it)?.meta } ?: NoteMeta.EMPTY }
    c.att = att
    org.desklink.mobile.plugins.notes.att.rememberAttPickers(att)

    val tooLong = !Shelf.syncable(body)
    fun leave() { if (tooLong) DeskToast.show(context, R.string.notes_too_long) else { save(); onDone() } }
    val readOnly = trashed

    fun trash() {
        save()
        val current = id ?: return
        if (!NotesStore.moveToTrash(context, current)) return
        NoteDrafts.clear(NoteDrafts.key(current))
        val undo = undoable
        if (undo != null) undo(host.getString(R.string.ne_trashed)) { NotesStore.restore(host, current) } else DeskToast.show(context, R.string.ne_trashed)
        onDone()
    }

    fun archive() {
        save()
        val current = id ?: return
        val now = !archived
        if (!NotesStore.setArchived(context, current, now)) return
        archived = now
        if (now) {
            val undo = undoable
            if (undo != null) undo(host.getString(R.string.ne_archived)) { NotesStore.setArchived(host, current, false) } else DeskToast.show(context, R.string.ne_archived)
            onDone()
        }
    }

    fun duplicate() {
        save()
        val current = id ?: return
        val copy = NotesStore.duplicate(context, current, context.getString(R.string.notes_copy_suffix))
        if (copy == null) DeskToast.show(context, R.string.notes_full) else { DeskToast.show(context, R.string.ne_duplicated); editing.value = copy }
    }

    /** The old Delete: gone for good, with an Undo that makes the note again. Kept for the trash's "Delete forever" and the menu. */
    fun deleteNote() {
        val (oldTitle, oldBody, oldPinned) = Triple(title, body, pinned)
        val gone = id?.let { NotesStore.deleteNote(context, it, loaded = shown) } ?: true
        NoteDrafts.clear(NoteDrafts.key(id))
        dirty = false
        // A newer version from the desk beats the delete: say so instead of "Note deleted".
        val undo = undoable
        // A body over the sync cap (an unsaved draft kept in the editor) would be cut by a new note: no Undo for it.
        if (gone && undo != null && id != null && (oldTitle.isNotBlank() || oldBody.isNotBlank()) && Shelf.syncable(oldBody)) {
            // Undo makes the note again (a new one, same words and pin); the desk gets it as a new note. The message
            // names the note, so with two deletions in a row it is clear which one the Undo brings back.
            undo(host.getString(R.string.notes_deleted_named, NotesModel.undoName(oldTitle, oldBody))) {
                NotesStore.newNote(host, oldTitle, oldBody)?.let { back -> if (oldPinned) NotesStore.editNote(host, back) { it.copy(pinned = true) } }
            }
        } else {
            DeskToast.show(context, if (gone) R.string.notes_deleted else R.string.notes_delete_kept)
        }
        onDone()
    }

    fun showSource(on: Boolean) {
        if (!on) state = EditorState.fromBody(body, Shelf::syncable, state.history, keepHistory = true)
        source = on
    }

    // The keyboard's inset as the parent left it (the tab shell takes the bar off it), and a reading column of 720 dp, centred.
    Box(Modifier.fillMaxSize().then(if (embedded) Modifier else Modifier.background(t.bg)), contentAlignment = Alignment.TopCenter) {
        if (!embedded) org.desklink.mobile.ui.compose.Atmosphere()
        val pane = if (inPane) Modifier.glass(RoundedCornerShape(28.dp)).padding(24.dp) else Modifier
        val toolbar: @Composable () -> Unit = {
            if (!readOnly && !source) Box {
                EditorToolbar(c.tools(), Modifier.padding(horizontal = if (inPane) 0.dp else 8.dp, vertical = 6.dp))
                org.desklink.mobile.plugins.notes.att.AttachMenu(att)
            }
        }
        Column(
            Modifier.fillMaxSize().widthIn(max = 720.dp).then(if (inPane) Modifier else Modifier.screenTopPadding()).imePadding().then(pane).onPreviewKeyEvent { e ->
                // Hardware keyboard: Ctrl+S saves now, Ctrl+P pins, Esc closes (as the back arrow does; a slash menu takes it first).
                if (e.type != KeyEventType.KeyDown) return@onPreviewKeyEvent false
                when {
                    e.isCtrlPressed && e.key == Key.S -> { save(); true }
                    e.isCtrlPressed && e.key == Key.P && !readOnly -> { pinned = !pinned; dirty = true; true }
                    e.key == Key.Escape && !c.slashOpen() -> { leave(); true }
                    else -> false
                }
            },
        ) {
            BackHandler(tooLong) { DeskToast.show(context, R.string.notes_too_long) }
            EditorHeader(
                onBack = ::leave,
                pinned = pinned,
                onPin = { pinned = !pinned; dirty = true },
                canUndo = !source && c.canUndo,
                canRedo = !source && c.canRedo,
                onUndo = { c.run("undo") },
                onRedo = { c.run("redo") },
                readOnly = readOnly,
            ) { close ->
                if (readOnly) {
                    DropdownMenuItem(text = { Text(stringResource(R.string.ne_restore)) }, onClick = { close(); id?.let { if (NotesStore.restore(context, it)) { trashed = false; DeskToast.show(context, R.string.ne_restored) } } })
                    DropdownMenuItem(text = { Text(stringResource(R.string.ne_delete_forever)) }, onClick = { close(); deleteNote() })
                    if (att.meta.att.isNotEmpty()) DropdownMenuItem(text = { Text(stringResource(R.string.att_gallery_title, org.desklink.mobile.plugins.notes.att.AttManifest.live(att.meta).size)) }, onClick = { close(); att.gallery = true })
                } else {
                    DropdownMenuItem(text = { Text(stringResource(R.string.att_gallery_title, org.desklink.mobile.plugins.notes.att.AttManifest.live(att.meta).size)) }, onClick = { close(); att.gallery = true })
                    DropdownMenuItem(text = { Text(stringResource(if (archived) R.string.ne_unarchive else R.string.ne_archive)) }, onClick = { close(); archive() })
                    DropdownMenuItem(text = { Text(stringResource(R.string.ne_trash)) }, onClick = { close(); trash() })
                    DropdownMenuItem(text = { Text(stringResource(R.string.ne_duplicate)) }, onClick = { close(); duplicate() })
                    DropdownMenuItem(text = { Text(stringResource(if (source) R.string.ne_source_off else R.string.ne_source_on)) }, onClick = { close(); showSource(!source) })
                    DropdownMenuItem(text = { Text(stringResource(R.string.notes_delete)) }, onClick = { close(); deleteNote() })
                }
            }
            if (inPane) toolbar()
            // Where the note is: "Saving…" while typing, then on the phone, and on both when a computer is connected.
            // Read from the live link every 2 s while the editor is open: a link that drops must stop saying "both".
            val bothSides by rememberSynced()
            val status = when {
                tooLong -> null
                dirty -> R.string.notes_saving
                id == null -> null
                bothSides -> R.string.notes_saved_both
                else -> R.string.notes_saved_phone
            }
            if (status != null) {
                Row(Modifier.padding(horizontal = 16.dp).heightIn(min = 24.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    if (status != R.string.notes_saving) Icon(painterResource(R.drawable.sym_check_circle), contentDescription = null, tint = t.mintText, modifier = Modifier.size(16.dp))
                    Text(stringResource(status), style = DeskLinkType.metaSmall, color = t.textFaint)
                }
            }
            if (readOnly) {
                Row(Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 6.dp).background(t.accentContainer, RoundedCornerShape(12.dp)), verticalAlignment = Alignment.CenterVertically) {
                    Text(stringResource(R.string.ne_trash_banner), style = DeskLinkType.meta, color = t.onAccentContainer, modifier = Modifier.weight(1f).padding(start = 12.dp, top = 8.dp, bottom = 8.dp))
                    Box(
                        Modifier.heightIn(min = 48.dp).clickable(role = Role.Button) { id?.let { if (NotesStore.restore(context, it)) { trashed = false; DeskToast.show(context, R.string.ne_restored) } } }.padding(horizontal = 16.dp),
                        contentAlignment = Alignment.Center,
                    ) { Text(stringResource(R.string.ne_restore), style = DeskLinkType.chip, color = t.accentText) }
                }
            }
            if (tooLong || refused) {
                Text(
                    stringResource(R.string.notes_too_long),
                    style = DeskLinkType.meta,
                    color = t.coralText,
                    modifier = Modifier.padding(horizontal = 12.dp, vertical = 6.dp).background(t.coralContainer, RoundedCornerShape(12.dp)).padding(10.dp),
                )
            }
            val titleHint = stringResource(R.string.notes_title_hint)
            val counts by rememberCounts(c)
            val tags = remember(c.version, st) { st.tags() }
            val side = PaddingValues(horizontal = if (inPane) 0.dp else 12.dp)
            val titleField: @Composable () -> Unit = {
                Box(Modifier.padding(horizontal = 4.dp).heightIn(min = 48.dp), contentAlignment = Alignment.CenterStart) {
                    if (title.isEmpty()) Text(titleHint, style = DeskLinkType.editorTitle, color = t.textDim)
                    BasicTextField(
                        value = title,
                        onValueChange = { title = it.replace("\n", "").take(Shelf.MAX_NOTE_TITLE_CHARS); dirty = true },
                        readOnly = readOnly,
                        textStyle = DeskLinkType.editorTitle.copy(color = t.text),
                        cursorBrush = SolidColor(t.accent),
                        // Next goes on to the body instead of inserting a line break the title does not allow.
                        singleLine = true,
                        keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences, imeAction = ImeAction.Next),
                        keyboardActions = KeyboardActions(onNext = { st.blocks.firstOrNull()?.let { c.focusTarget = it.key } ?: focusManager.moveFocus(androidx.compose.ui.focus.FocusDirection.Down) }),
                        // The field itself is a 48 dp target, its text centred in it.
                        decorationBox = { inner -> Box(Modifier.heightIn(min = 48.dp), contentAlignment = Alignment.CenterStart) { inner() } },
                        modifier = Modifier.fillMaxWidth().semantics { contentDescription = titleHint },
                    )
                }
            }
            if (source) {
                val srcHint = stringResource(R.string.ne_source_hint)
                Column(Modifier.weight(1f).fillMaxWidth().verticalScroll(rememberScrollState()).padding(side)) {
                    titleField()
                    MetaLine(shown.takeIf { id != null }, counts.first, counts.second, Modifier.padding(horizontal = 4.dp, vertical = 4.dp))
                    BasicTextField(
                        value = body,
                        onValueChange = { body = it; dirty = true; refused = false },
                        textStyle = DeskLinkType.editorCode.copy(color = t.text),
                        cursorBrush = SolidColor(t.accent),
                        modifier = Modifier.fillMaxWidth().heightIn(min = 240.dp).padding(vertical = 12.dp).semantics { contentDescription = srcHint },
                    )
                    Spacer(Modifier.windowInsetsBottomHeight(WindowInsets.navigationBars).padding(bottom = 24.dp))
                }
            } else {
                BlockEditor(c, Modifier.weight(1f).fillMaxWidth(), contentPadding = side) {
                    item(key = "title") { titleField() }
                    item(key = "meta") {
                        Column {
                            MetaLine(shown.takeIf { id != null }, counts.first, counts.second, Modifier.padding(horizontal = 4.dp))
                            TagsRow(tags, onTagClick, Modifier.padding(horizontal = 4.dp))
                            org.desklink.mobile.plugins.notes.att.AttSyncLine(att, Modifier.padding(horizontal = 4.dp))
                        }
                    }
                }
            }
            if (!inPane) toolbar()
            Spacer(Modifier.windowInsetsBottomHeight(WindowInsets.navigationBars))
        }
        att.viewing?.let { org.desklink.mobile.plugins.notes.att.AttViewer(att, it, readOnly) }
        if (att.gallery) org.desklink.mobile.plugins.notes.att.AttGallery(att, readOnly)
        org.desklink.mobile.plugins.notes.att.AttRenameDialog(att)
    }
}
