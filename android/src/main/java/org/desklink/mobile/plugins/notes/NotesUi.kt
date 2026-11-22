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

/** True when a paired computer has its WebRTC feature link up, so a saved note is on its way there. */
internal fun computerSyncReady(): Boolean =
    runCatching { org.desklink.mobile.DeskLinkApplication.getInstance().devices.values.any { it.isPaired && it.hasActiveWebRtcFeatureTransport } }.getOrDefault(false)

/** Saved-state saver for text: kept only up to [SAVED_STATE_CAP] chars; a longer one is not saved, so the caller's default (the store) applies. */
internal const val SAVED_STATE_CAP = 20_000
internal val CappedText: androidx.compose.runtime.saveable.Saver<String, Any> = androidx.compose.runtime.saveable.Saver(
    save = { if (it.length <= SAVED_STATE_CAP) it else null },
    restore = { it as? String },
)

/**
 * The notes and snippets screens as a reusable piece: [NotesActivity] hosts them full screen, and the Notes
 * tab hosts them under its own header. [editing] is the note being edited ([NEW], an id) or null.
 */
/** The notes list as the screen shows it, computed off the main thread. */
private class DerivedNotes(val total: Int, val found: Int, val blocks: List<NotesModel.Block>)

class NotesUi(
    private val host: ComponentActivity,
    val editing: androidx.compose.runtime.MutableState<String?>,
    /** Shows [message] with an Undo that runs `undo`; null where there is no snackbar (the full-screen Notes activity). */
    private val undoable: ((message: String, undo: () -> Unit) -> Unit)? = null,
    /** Whether notes can reach a computer right now: a paired one with its WebRTC feature link up (notes are feature traffic). */
    private val syncReady: () -> Boolean = ::computerSyncReady,
) {
    /**
     * The notes. [externalQuery] is the Notes tab's own search field (it searches notes and snippets together); without one the
     * list shows a field of its own (the Notes screen). [floatingNew]: the New note button floats over the list (the Notes screen);
     * the tab has it in its header.
     */
    @Composable
    fun NotesList(externalQuery: String? = null, floatingNew: Boolean = true) {
        val t = tokens
        val revision by NotesStore.revision.collectAsState()
        var ownQuery by rememberSaveable { mutableStateOf("") }
        val query = externalQuery ?: ownQuery
        // Sorted, filtered and grouped off the main thread (a shelf can hold 2000 notes), the search 150 ms after the last key.
        // The previous list stays on screen until the new one is ready, so a sync tick never flashes an empty state.
        val derived by androidx.compose.runtime.produceState<DerivedNotes?>(null, revision, query) {
            if (query.isNotBlank()) delay(150)
            value = kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.Default) {
                val all = NotesStore.notes(host)
                // One column of flat rows: a checklist keeps its tickable lines, the rest is a title and one line.
                val found = all.filter { NotesModel.matches(it, query) }
                DerivedNotes(all.size, found.size, NotesModel.blocks(found, 1))
            }
        }
        val blocks = derived?.blocks.orEmpty()
        val atCap = (derived?.total ?: 0) >= Shelf.MAX_NOTES
        Column(Modifier.fillMaxSize()) {
            if (externalQuery == null) {
                DeskSearchField(ownQuery, { ownQuery = it }, stringResource(R.string.notes_search), stringResource(R.string.palette_clear), Modifier.padding(horizontal = 16.dp))
            }
            // Counted off the main thread: a big shelf of copies is real work.
            var preview by remember { mutableStateOf(0 to 0) }
            LaunchedEffect(revision) { preview = kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.Default) { NotesStore.duplicateCopiesPreview(host) } }
            val (removable, kept) = preview
            var confirmTidy by remember { mutableStateOf(false) }
            if (atCap) {
                Text(
                    stringResource(R.string.notes_full),
                    style = DeskLinkType.meta, color = t.coralText,
                    modifier = Modifier.padding(horizontal = 16.dp, vertical = 6.dp).fillMaxWidth().background(t.coralContainer, RoundedCornerShape(12.dp)).padding(12.dp),
                )
            }
            if (removable + kept > 0) {
                SecondaryButton(
                    stringResource(R.string.notes_tidy),
                    {
                        if (removable == 0) {
                            DeskToast.show(host, host.getString(R.string.notes_tidy_none, kept), true)
                        } else {
                            confirmTidy = true
                        }
                    },
                    tonal = true,
                    height = 48.dp,
                    modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
                )
            }
            if (confirmTidy) {
                DeskDialog(
                    onDismissRequest = { confirmTidy = false },
                    title = stringResource(R.string.notes_tidy_title),
                    text = { Text(stringResource(R.string.notes_tidy_body, removable, kept)) },
                    confirm = DialogAction(stringResource(R.string.notes_tidy_confirm), destructive = true) {
                        confirmTidy = false
                        val removed = NotesStore.removeDuplicateCopies(host)
                        DeskToast.show(host, host.getString(R.string.notes_tidy_done, removed))
                    },
                    dismiss = DialogAction(stringResource(android.R.string.cancel)) { confirmTidy = false },
                )
            }
            Box(Modifier.weight(1f)) {
                if (derived == null) {
                    org.desklink.mobile.ui.compose.screen.transfers.FilesSkeleton()
                } else if (derived?.found == 0) {
                    EmptyState(
                        R.drawable.sym_edit_note,
                        stringResource(if (query.isBlank()) R.string.notes_empty_title else R.string.notes_no_match),
                        stringResource(if (query.isBlank()) R.string.notes_empty_body else R.string.notes_no_match_body),
                        // Its own area ends above the New note button, which floats over the bottom: the words scroll, never under it.
                        Modifier.padding(bottom = if (floatingNew) 88.dp else 0.dp).verticalScroll(rememberScrollState()),
                    )
                } else {
                    val listState = androidx.compose.foundation.lazy.rememberLazyListState()
                    org.desklink.mobile.ui.compose.TrackAtmosphere(listState)
                    fun pinnedOf(b: NotesModel.Block) = when (b) { is NotesModel.Block.Checklist -> b.note.pinned; is NotesModel.Block.Row -> b.notes.first().pinned }
                    val anyPinned = blocks.any(::pinnedOf)
                    // Rows of the first six enter with a stagger on the first composition only.
                    val firstVisit = remember { mutableStateOf(true) }
                    LaunchedEffect(Unit) { delay(700); firstVisit.value = false }
                    val animateIn = remember { firstVisit.value }
                    LazyColumn(state = listState, contentPadding = PaddingValues(top = 4.dp, bottom = (if (floatingNew) 96.dp else 100.dp) + org.desklink.mobile.ui.compose.shell.LocalFloatingBarInset.current)) {
                        blocks.forEachIndexed { index, block ->
                            if (anyPinned && (index == 0 || pinnedOf(blocks[index - 1]) != pinnedOf(block))) {
                                item(key = "head-" + pinnedOf(block)) {
                                    org.desklink.mobile.ui.compose.components.GroupLabel(stringResource(if (pinnedOf(block)) R.string.notes_group_pinned else R.string.notes_group_earlier), top = if (index == 0) 18.dp else 14.dp)
                                }
                            }
                            item(key = when (block) { is NotesModel.Block.Checklist -> block.note.id; is NotesModel.Block.Row -> "row-" + block.notes.first().id }) {
                                // Notes slide into place when one is added, deleted or pinned (still with "Remove animations": animateItem follows the scale).
                                Box(Modifier.animateItem().then(if (animateIn && index < 6) Modifier.enter(index) else Modifier)) {
                                    val last = index == blocks.lastIndex || pinnedOf(blocks[index + 1]) != pinnedOf(block)
                                    when (block) {
                                        is NotesModel.Block.Checklist -> ChecklistRow(block.note) { editing.value = block.note.id }
                                        is NotesModel.Block.Row -> block.notes.forEach { note -> NoteRow(note, { editing.value = note.id }, divider = !last) }
                                    }
                                }
                            }
                        }
                    }
                }
                if (floatingNew) {
                    DeskExtendedFab(
                        stringResource(R.string.notes_new), R.drawable.sym_add, { editing.value = NEW },
                        Modifier.align(Alignment.BottomEnd).navigationBarsPadding().padding(16.dp),
                    )
                }
            }
        }
    }

    /** Whether the computer is reachable for notes, read from the live link every 2 s (a link that drops must stop saying "both"). */
    @Composable
    fun rememberSynced(): androidx.compose.runtime.State<Boolean> = androidx.compose.runtime.produceState(syncReady()) { while (true) { value = syncReady(); delay(2_000) } }

    /** "12:09" today, "Yesterday", "Tue" within the week, "12 Nov" after: the words the list puts at the end of a row. */
    @Composable
    private fun noteWhen(modified: Long): String {
        val context = LocalContext.current
        val yesterday = stringResource(R.string.notes_yesterday)
        return remember(modified, yesterday) {
            val now = System.currentTimeMillis()
            when (NotesModel.day(modified, now)) {
                NotesModel.Day.TODAY -> DateUtils.formatDateTime(context, modified, DateUtils.FORMAT_SHOW_TIME)
                NotesModel.Day.YESTERDAY -> yesterday
                NotesModel.Day.THIS_WEEK -> DateUtils.formatDateTime(context, modified, DateUtils.FORMAT_SHOW_WEEKDAY or DateUtils.FORMAT_ABBREV_WEEKDAY)
                NotesModel.Day.OLDER -> DateUtils.formatDateTime(context, modified, DateUtils.FORMAT_SHOW_DATE or DateUtils.FORMAT_ABBREV_MONTH)
            }
        }
    }

    /** The design's note row: a 50 x 64 sheet, the title, one line of the note, its time at the end (11/500 dim). The open note sits on glass. */
    @Composable
    private fun NoteRow(note: Note, onOpen: () -> Unit, divider: Boolean) {
        val t = tokens
        val pinned = stringResource(R.string.notes_pinned)
        val line = NotesModel.preview(note)
        // At a large font the time would squeeze the words: it goes in front of the line instead of at the end.
        val big = LocalDensity.current.fontScale > 1.3f
        val whenText = org.desklink.mobile.ui.compose.ltrRun(noteWhen(note.modified))
        Column(Modifier.fillMaxWidth()) {
            ListRow(
                note.label, if (big) "$whenText\u00a0\u00b7 $line" else line, onClick = onOpen, selected = editing.value == note.id, chevron = false,
                leadingSize = androidx.compose.ui.unit.DpSize(50.dp, 64.dp),
                leading = { NoteThumb() },
                trailing = {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        if (note.pinned) Icon(painterResource(R.drawable.sym_keep_filled), contentDescription = pinned, tint = t.accentText, modifier = Modifier.size(16.dp))
                        if (!big) Text(whenText, style = DeskLinkType.itemMeta.copy(fontSize = 11.sp), color = t.textDim, maxLines = 1)
                    }
                },
            )
            if (divider) Hairline()
        }
    }

    /** `.ni2`: glass with a hairline, 10 x 8 inside, four 3 dp lines 5 apart: the first amber and 60 % wide, the third 70 %. */
    @Composable
    private fun NoteThumb() {
        val t = tokens
        Column(
            Modifier.fillMaxSize().glass(RoundedCornerShape(12.dp)).padding(horizontal = 8.dp, vertical = 10.dp),
            verticalArrangement = Arrangement.spacedBy(5.dp),
        ) {
            val line = RoundedCornerShape(2.dp)
            Box(Modifier.fillMaxWidth(0.6f).height(3.dp).background(t.amber, line))
            Box(Modifier.fillMaxWidth().height(3.dp).background(t.textFaint.copy(alpha = 0.6f), line))
            Box(Modifier.fillMaxWidth(0.7f).height(3.dp).background(t.textFaint.copy(alpha = 0.6f), line))
            Box(Modifier.fillMaxWidth().height(3.dp).background(t.textFaint.copy(alpha = 0.6f), line))
        }
    }

    /** A note of tick boxes: its title row, the first four lines to tick ("2 of 4"); a tick is saved as an edit of the note (the desk sees it). */
    @Composable
    private fun ChecklistRow(note: Note, onOpen: () -> Unit) {
        val t = tokens
        val items = remember(note.body) { NotesModel.checklist(note.body) }
        val ticked = items.count { it.done }
        val pinned = stringResource(R.string.notes_pinned)
        Column(Modifier.fillMaxWidth().padding(bottom = 8.dp)) {
            Row(
                Modifier.fillMaxWidth().heightIn(min = 56.dp).clickable(role = Role.Button, onClickLabel = stringResource(R.string.notes_edit), onClick = onOpen)
                    .semantics(mergeDescendants = true) {}.padding(horizontal = 16.dp, vertical = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                TextAndTrailing(
                    Modifier.weight(1f),
                    text = {
                        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                            if (note.pinned) Icon(painterResource(R.drawable.sym_keep_filled), contentDescription = pinned, tint = t.accentText, modifier = Modifier.size(16.dp))
                            Text(note.label, style = DeskLinkType.rowTitle, color = t.text, maxLines = 2, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false))
                        }
                    },
                    trailing = { Text(org.desklink.mobile.ui.compose.ltrRun(stringResource(R.string.notes_checklist_progress, ticked, items.size)), style = DeskLinkType.metaSmall.merge(DeskLinkType.rowSummary.tabular()), color = t.textFaint, maxLines = 1) },
                )
            }
            Column(Modifier.padding(horizontal = 12.dp)) {
                items.take(4).forEach { item ->
                    CheckItem(item.label, item.done, { done ->
                        NotesStore.editNote(host, note.id, loaded = note.modified) { it.copy(body = NotesModel.setChecked(it.body, item.line, done)) }
                    }, color = t.text)
                }
                if (items.size > 4) Text(stringResource(R.string.notes_checklist_more, items.size - 4), style = DeskLinkType.metaSmall, color = t.textFaint, modifier = Modifier.padding(start = 8.dp, top = 2.dp))
            }
            Hairline(Modifier.padding(start = 16.dp, end = 16.dp, top = 8.dp))
        }
    }

    @Composable
    fun SnippetsList(externalQuery: String = "") {
        val t = tokens
        val revision by NotesStore.revision.collectAsState()
        val all = remember(revision) { NotesStore.snippets(host) }
        val snippets = remember(all, externalQuery) { all.filter { NotesModel.matches(it, externalQuery) } }
        val haptics = org.desklink.mobile.ui.compose.components.rememberDeskHaptics()
        Column(Modifier.fillMaxSize()) {
            // Pinning the clipboard is the list's first row, like New terminal on the Terminals tab.
            Row(
                Modifier.fillMaxWidth().heightIn(min = 56.dp).clickable(role = Role.Button) { pinClipboard(host) }.padding(horizontal = 16.dp),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(16.dp),
            ) {
                Icon(painterResource(R.drawable.sym_keep), contentDescription = null, tint = t.accentText, modifier = Modifier.size(24.dp))
                Text(stringResource(R.string.snippets_pin_clipboard), style = DeskLinkType.rowTitle, color = t.accentText)
            }
            Hairline(Modifier.padding(horizontal = 16.dp))
            if (snippets.isEmpty()) {
                EmptyState(R.drawable.sym_content_paste, stringResource(if (externalQuery.isBlank()) R.string.snippets_empty_title else R.string.notes_no_match), stringResource(R.string.snippets_empty_body), Modifier.verticalScroll(rememberScrollState()))
            } else {
                LazyColumn(contentPadding = PaddingValues(bottom = 24.dp)) {
                    items(snippets, key = { it.id }) { snippet ->
                        val copyLabel = stringResource(R.string.snippets_copy_named, snippet.label)
                        Column(Modifier.fillMaxWidth().animateItem()) {
                            Row(Modifier.fillMaxWidth().padding(start = 16.dp), verticalAlignment = Alignment.CenterVertically) {
                                // Copy is the snippet's one tap, anywhere on the row; the label names the snippet for TalkBack.
                                Row(
                                    Modifier.weight(1f).heightIn(min = 64.dp)
                                        .clickable(role = Role.Button, onClickLabel = copyLabel) { copy(host, snippet.text); haptics.perform(org.desklink.mobile.ui.compose.components.Haptic.SUCCESS) }
                                        .semantics(mergeDescendants = true) {}
                                        .padding(vertical = 10.dp),
                                    verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp),
                                ) {
                                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                                        Text(snippet.label, style = DeskLinkType.rowTitle, color = t.text, maxLines = 2, overflow = TextOverflow.Ellipsis)
                                        if (snippet.text.trim() != snippet.label) {
                                            Text(snippet.text.trim().lineSequence().first(), fontFamily = MonoFamily, style = DeskLinkType.meta, color = t.textDim, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                        }
                                    }
                                    Icon(painterResource(R.drawable.sym_content_copy), contentDescription = null, tint = t.textFaint, modifier = Modifier.size(20.dp))
                                }
                                IconButton(
                                    onClick = {
                                        val text = snippet.text
                                        NotesStore.deleteSnippet(host, snippet.id)
                                        // Undo pins the same text again (a snippet is its text: nothing else is lost).
                                        undoable?.invoke(host.getString(R.string.snippets_deleted_named, NotesModel.undoName(snippet.label, text))) { NotesStore.pin(host, text) }
                                    },
                                    modifier = Modifier.size(48.dp),
                                ) {
                                    Icon(painterResource(R.drawable.sym_delete), contentDescription = stringResource(R.string.snippets_delete, snippet.label), tint = t.textDim)
                                }
                                Spacer(Modifier.width(4.dp))
                            }
                            Hairline(Modifier.padding(horizontal = 16.dp))
                        }
                    }
                    item { Text(stringResource(R.string.snippets_copy_hint), style = DeskLinkType.metaSmall, color = t.textFaint, modifier = Modifier.padding(horizontal = 16.dp, vertical = 12.dp)) }
                }
            }
        }
    }

    // ---- editor ---------------------------------------------------------------------------------------------

    @Composable
    fun Editor(start: String, embedded: Boolean = false, inPane: Boolean = false, onDone: () -> Unit) {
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

}
