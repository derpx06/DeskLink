/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */
package org.desklink.mobile.plugins.notes

import org.desklink.mobile.ui.compose.screenTopPadding
import org.desklink.mobile.ui.compose.components.DeskToast
import org.desklink.mobile.ui.compose.components.DialogAction
import org.desklink.mobile.ui.compose.components.DeskDialog
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.os.Bundle
import android.text.format.DateUtils
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.appcompat.app.AppCompatActivity
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import org.desklink.mobile.ui.compose.DeskLinkShape
import org.desklink.mobile.ui.compose.DeskExtendedFab
import org.desklink.mobile.ui.compose.SecondaryButton
import org.desklink.mobile.ui.compose.components.CheckItem
import org.desklink.mobile.ui.compose.components.DeskSearchField
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.exclude
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.isCtrlPressed
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.windowInsetsBottomHeight
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.OutlinedTextField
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
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.delay
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.components.glass
import androidx.compose.foundation.shape.CircleShape
import org.desklink.mobile.ui.compose.components.SectionHeader
import org.desklink.mobile.ui.compose.components.ListRow
import org.desklink.mobile.ui.compose.enter
import org.desklink.mobile.ui.compose.hueTint
import org.desklink.mobile.ui.compose.IconHues
import org.desklink.mobile.ui.compose.DeskLinkTheme
import org.desklink.mobile.ui.compose.MonoFamily
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.tabular
import org.desklink.mobile.ui.compose.components.Hairline
import org.desklink.mobile.ui.compose.components.TextAndTrailing
import androidx.compose.foundation.layout.width
import org.desklink.mobile.ui.compose.components.EmptyState
import org.desklink.mobile.ui.compose.components.LargeTitle
import org.desklink.mobile.ui.compose.components.ScreenHeader
import org.desklink.mobile.ui.compose.tokens
import androidx.activity.ComponentActivity
import org.desklink.mobile.plugins.notes.NotesActivity.Companion.NEW
import org.desklink.mobile.plugins.notes.NotesActivity.Companion.copy
import org.desklink.mobile.plugins.notes.NotesActivity.Companion.pinClipboard

@Composable
internal fun NotesUi.EditorScreen(start: String, embedded: Boolean, inPane: Boolean, onDone: () -> Unit) {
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
    var reading by rememberSaveable { mutableStateOf(first != null && first.body.isNotBlank()) }
    /** The version shown: a newer one from the desk replaces it while nothing here is unsaved. */
    var shown by rememberSaveable { mutableStateOf(first?.modified ?: 0L) }
    var dirty by remember { mutableStateOf(false) }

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
        when {
            stored == null -> onDone() // deleted on the desk
            stored.modified != shown && !dirty -> {
                title = stored.title
                body = stored.body
                pinned = stored.pinned
                shown = stored.modified
            }
        }
    }

    // The keyboard's inset as the parent left it (the tab shell takes the bar off it), and a reading column of 720 dp, centred.
    Box(Modifier.fillMaxSize().then(if (embedded) Modifier else Modifier.background(t.bg)), contentAlignment = Alignment.TopCenter) {
    if (!embedded) org.desklink.mobile.ui.compose.Atmosphere()
    val tooLong = !Shelf.syncable(body)
    Column(
        Modifier.fillMaxSize().widthIn(max = 720.dp).then(if (inPane) Modifier else Modifier.screenTopPadding()).imePadding().onPreviewKeyEvent { e ->
            // Hardware keyboard: Ctrl+S saves now, Ctrl+P pins, Esc closes (as the back arrow does).
            if (e.type != KeyEventType.KeyDown) return@onPreviewKeyEvent false
            when {
                e.isCtrlPressed && e.key == Key.S -> { save(); true }
                e.isCtrlPressed && e.key == Key.P -> { pinned = !pinned; dirty = true; true }
                e.key == Key.Escape -> { if (tooLong) DeskToast.show(context, R.string.notes_too_long) else { save(); onDone() }; true }
                else -> false
            }
        },
    ) {
        BackHandler(tooLong) { DeskToast.show(context, R.string.notes_too_long) }
        ScreenHeader({ if (tooLong) DeskToast.show(context, R.string.notes_too_long) else { save(); onDone() } }) {
            IconButton(onClick = { pinned = !pinned; dirty = true }, modifier = Modifier.size(48.dp)) {
                Icon(
                    painterResource(if (pinned) R.drawable.sym_keep_filled else R.drawable.sym_keep),
                    contentDescription = stringResource(if (pinned) R.string.notes_unpin else R.string.notes_pin),
                    tint = if (pinned) t.accentText else t.text,
                )
            }
            IconButton(onClick = { reading = !reading }, modifier = Modifier.size(48.dp)) {
                Icon(
                    painterResource(if (reading) R.drawable.sym_edit else R.drawable.sym_visibility),
                    contentDescription = stringResource(if (reading) R.string.notes_edit else R.string.notes_preview),
                    tint = t.text,
                )
            }
            IconButton(
                onClick = {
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
                },
                modifier = Modifier.size(48.dp),
            ) {
                Icon(painterResource(R.drawable.sym_delete), contentDescription = stringResource(R.string.notes_delete), tint = t.text)
            }
        }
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
            Row(Modifier.padding(horizontal = 20.dp).heightIn(min = 24.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                if (status != R.string.notes_saving) Icon(painterResource(R.drawable.sym_check_circle), contentDescription = null, tint = t.mintText, modifier = Modifier.size(16.dp))
                Text(stringResource(status), style = DeskLinkType.metaSmall, color = t.textFaint)
            }
        }
        val titleHint = stringResource(R.string.notes_title_hint)
        Box(Modifier.padding(horizontal = 20.dp).heightIn(min = 48.dp), contentAlignment = Alignment.CenterStart) {
            if (title.isEmpty()) Text(titleHint, style = DeskLinkType.editorTitle, color = t.textDim)
            BasicTextField(
                value = title,
                onValueChange = { title = it.replace("\n", "").take(Shelf.MAX_NOTE_TITLE_CHARS); dirty = true },
                textStyle = DeskLinkType.editorTitle.copy(color = t.text),
                cursorBrush = SolidColor(t.accent),
                // Next goes on to the body instead of inserting a line break the title does not allow.
                singleLine = true,
                keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences, imeAction = androidx.compose.ui.text.input.ImeAction.Next),
                keyboardActions = androidx.compose.foundation.text.KeyboardActions(onNext = { focusManager.moveFocus(androidx.compose.ui.focus.FocusDirection.Down) }),
                // The field itself is a 48 dp target, its text centred in it.
                decorationBox = { inner -> Box(Modifier.heightIn(min = 48.dp), contentAlignment = Alignment.CenterStart) { inner() } },
                modifier = Modifier.fillMaxWidth().semantics { contentDescription = titleHint },
            )
        }
        if (tooLong) {
            Text(
                stringResource(R.string.notes_too_long),
                style = DeskLinkType.meta,
                color = t.coralText,
                modifier = Modifier.padding(horizontal = 20.dp, vertical = 6.dp).background(t.coralContainer, RoundedCornerShape(12.dp)).padding(10.dp),
            )
        }
        Spacer(Modifier.height(12.dp))
        val bodyHint = stringResource(R.string.notes_body_hint)
        Column(Modifier.weight(1f).fillMaxWidth().verticalScroll(rememberScrollState()).padding(horizontal = 20.dp)) {
            if (reading) {
                Text(
                    MarkdownLite.render(body),
                    style = DeskLinkType.rowTitle,
                    lineHeight = 24.sp,
                    color = t.text,
                    modifier = Modifier.fillMaxWidth().heightIn(min = 120.dp).clickable(onClickLabel = stringResource(R.string.notes_edit)) { reading = false },
                )
            } else {
                Box {
                    if (body.isEmpty()) Text(bodyHint, style = DeskLinkType.rowTitle, color = t.textDim)
                    BasicTextField(
                        value = body,
                        onValueChange = { body = it; dirty = true },
                        textStyle = DeskLinkType.editorBody.copy(color = t.textDim),
                        cursorBrush = SolidColor(t.accent),
                        keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences),
                        modifier = Modifier.fillMaxWidth().heightIn(min = 240.dp).semantics { contentDescription = bodyHint },
                    )
                }
            }
            Spacer(Modifier.windowInsetsBottomHeight(WindowInsets.navigationBars).padding(bottom = 24.dp))
        }
    }
    }
}
