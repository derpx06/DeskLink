/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */
package org.desklink.mobile.plugins.notes

import org.desklink.mobile.ui.compose.itemMotion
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
import androidx.compose.foundation.lazy.itemsIndexed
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
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.border
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.selected
import androidx.compose.runtime.produceState
import org.desklink.mobile.plugins.notes.NotesActivity.Companion.copy
import org.desklink.mobile.plugins.notes.NotesActivity.Companion.pinClipboard

private class Listed(val rows: List<Pair<NoteSummary, NoteHit?>>)

@Composable
internal fun NotesUi.NotesListScreen(
    externalQuery: String?,
    floatingNew: Boolean,
    state: NotesListState,
    chips: Boolean = true,
    top: androidx.compose.ui.unit.Dp? = null,
    onClearQuery: (() -> Unit)? = null,
) {
    val t = tokens
    val revision by NotesStore.revision.collectAsState()
    var ownQuery by rememberSaveable { mutableStateOf("") }
    val query = externalQuery ?: ownQuery
    // The index is built off the main thread (a shelf can hold 2000 notes); until it first exists the list shows a skeleton.
    LaunchedEffect(revision) {
        state.snapshot = kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.Default) { synchronized(state.index) { state.index.update(NotesStore.notes(host)) } }
    }
    val snap = state.snapshot
    // Searched 150 ms after the last key; a new key cancels the running search. The previous list stays up until the new one is ready.
    val listed by androidx.compose.runtime.produceState<Listed?>(null, snap, query, state.view, state.sort) {
        val s = snap ?: return@produceState
        if (query.isNotBlank()) delay(150)
        value = Listed(s.search(query, state.view, state.sort))
    }
    val rows = listed?.rows
    androidx.compose.runtime.SideEffect { state.visibleIds = rows.orEmpty().map { it.first.id } }
    androidx.activity.compose.BackHandler(state.selecting && org.desklink.mobile.ui.compose.shell.LocalPageSettled.current) { state.endSelection() }
    Column(Modifier.fillMaxSize()) {
        if (externalQuery == null) {
            DeskSearchField(ownQuery, { ownQuery = it }, stringResource(R.string.notes_search), stringResource(R.string.palette_clear), Modifier.padding(horizontal = 16.dp))
        }
        if (top == null) NotesListHead(state, chips)
        val covered = top ?: 0.dp
        var confirmForever by rememberSaveable { mutableStateOf<List<String>?>(null) }
        var menuFor by rememberSaveable { mutableStateOf<String?>(null) }
        Box(Modifier.weight(1f)) {
            if (snap == null || rows == null) {
                Box(Modifier.padding(top = covered)) { org.desklink.mobile.ui.compose.screen.transfers.FilesSkeleton() }
            } else if (rows.isEmpty()) {
                NotesEmpty(state, query, onClearQuery, Modifier.padding(top = covered, bottom = (if (floatingNew) 88.dp else 0.dp) + org.desklink.mobile.ui.compose.shell.LocalFloatingBarInset.current).verticalScroll(rememberScrollState()))
            } else {
                val listState = state.scroll
                org.desklink.mobile.ui.compose.TrackAtmosphere(listState)
                val grouped = state.view != NoteView.Trash && state.view != NoteView.Archive
                val anyPinned = grouped && rows.any { it.first.pinned }
                // Rows of the first six enter with a stagger on the first composition only.
                val firstVisit = remember { mutableStateOf(true) }
                LaunchedEffect(Unit) { delay(700); firstVisit.value = false }
                val animateIn = remember { firstVisit.value }
                val now = remember(rows) { System.currentTimeMillis() }
                LazyColumn(state = listState, contentPadding = PaddingValues(top = covered + 4.dp, bottom = (if (floatingNew) 112.dp else 100.dp) + org.desklink.mobile.ui.compose.shell.LocalFloatingBarInset.current)) {
                    rows.forEachIndexed { index, (s, hit) ->
                        if (anyPinned && (index == 0 || rows[index - 1].first.pinned != s.pinned)) {
                            item(key = "head-" + s.pinned) {
                                org.desklink.mobile.ui.compose.screen.tabs.MicroLabel(stringResource(if (s.pinned) R.string.notes_group_pinned else R.string.notes_group_earlier), Modifier.padding(top = if (index == 0) 16.dp else 20.dp, bottom = 8.dp, start = 4.dp))
                            }
                        }
                        item(key = s.id) {
                            val note = snap.notes[s.id] ?: return@item
                            // Notes slide into place when one is added, deleted or pinned (still with "Remove animations": animateItem follows the scale).
                            val last = index == rows.lastIndex || (anyPinned && rows[index + 1].first.pinned != s.pinned)
                            val first = index == 0 || (anyPinned && rows[index - 1].first.pinned != s.pinned)
                            // One grouped surface per run of notes: the first row rounds the top, the last the bottom (24 dp).
                            val corner = 24.dp
                            val groupShape = RoundedCornerShape(topStart = if (first) corner else 0.dp, topEnd = if (first) corner else 0.dp, bottomStart = if (last) corner else 0.dp, bottomEnd = if (last) corner else 0.dp)
                            Box(itemMotion().then(if (animateIn && index < 6) Modifier.enter(index) else Modifier).clip(groupShape).background(t.surface)) {
                                val open = editing.value == s.id || state.cursor == s.id
                                val checked = s.id in state.selected
                                val onOpen = { if (state.selecting) state.toggle(s.id) else editing.value = s.id }
                                val onMenu = { menuFor = s.id }
                                val taskCard = hit == null && state.view != NoteView.Trash && state.view != NoteView.Archive && (NotesModel.isChecklist(note) || state.view == NoteView.Tasks)
                                if (taskCard) {
                                    ChecklistRow(note, openOnly = state.view == NoteView.Tasks, selecting = state.selecting, checked = checked, divider = !last, onOpen = onOpen, onMenu = onMenu)
                                } else {
                                    NoteRow(
                                        note, s, hit, open, state.selecting, checked, divider = !last, onOpen = onOpen, onMenu = onMenu,
                                        when (state.view) {
                                            NoteView.Trash -> trashAge(s.trashedAt, now)
                                            else -> null
                                        },
                                    ) {
                                        if (state.view == NoteView.Trash && !state.selecting) TrashActions(note, onForever = { confirmForever = listOf(s.id) })
                                        else if (state.view == NoteView.Archive && !state.selecting) ArchiveActions(note)
                                    }
                                }
                                if (menuFor == s.id) NoteRowMenu(note, s, state, onDismiss = { menuFor = null }, onForever = { confirmForever = listOf(s.id) })
                            }
                        }
                    }
                }
            }
        }
        confirmForever?.let { ids -> ConfirmForever(ids, onDone = { confirmForever = null; state.endSelection() }, onCancel = { confirmForever = null }) }
    }
}

/** What stays put above the list: the notebook, the views or the selection bar, and what the notebook needs (full, copies to tidy, the trash's own row). */
@Composable
internal fun NotesUi.NotesListHead(state: NotesListState, chips: Boolean = true) = Column {
    val t = tokens
    val revision by NotesStore.revision.collectAsState()
    val snap = state.snapshot
    // A tag that is gone (its last note was edited) leaves the view empty with its chip kept, so the person can still leave it.
    val atCap = (snap?.summaries?.size ?: 0) >= Shelf.MAX_NOTES
    var confirmForever by rememberSaveable { mutableStateOf<List<String>?>(null) }
    if (!state.selecting) NotebookPicker(Modifier.padding(horizontal = 4.dp))
    if (state.selecting) NotesSelectionBar(state, snap) { confirmForever = it }
    else if (chips) NotesViewChips(state, snap, Modifier.padding(top = 4.dp))
    // Counted off the main thread: a big shelf of copies is real work.
    var preview by remember { mutableStateOf(0 to 0) }
    LaunchedEffect(revision) { preview = kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.Default) { NotesStore.duplicateCopiesPreview(host) } }
    val (removable, kept) = preview
    var confirmTidy by rememberSaveable { mutableStateOf(false) }
    if (atCap) {
        Text(
            stringResource(R.string.notes_full),
            style = DeskLinkType.meta, color = t.coralText,
            modifier = Modifier.padding(vertical = 6.dp).fillMaxWidth().background(t.coralContainer, RoundedCornerShape(12.dp)).padding(12.dp),
        )
    }
    if (removable + kept > 0 && state.view == NoteView.All && !state.selecting) {
        SecondaryButton(
            stringResource(R.string.notes_tidy),
            {
                if (removable == 0) DeskToast.show(host, host.getString(R.string.notes_tidy_none, kept), true) else confirmTidy = true
            },
            tonal = true,
            height = 48.dp,
            modifier = Modifier.padding(vertical = 8.dp),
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
    if (state.view == NoteView.Trash && state.visibleIds.isNotEmpty()) TrashHeader(state.visibleIds)
    confirmForever?.let { ids -> ConfirmForever(ids, onDone = { confirmForever = null; state.endSelection() }, onCancel = { confirmForever = null }) }
}

@Composable
private fun NotesUi.NotesEmpty(state: NotesListState, query: String, onClearQuery: (() -> Unit)?, modifier: Modifier) {
    val view = state.view
    val searching = query.isNotBlank()
    val icon: Int
    val title: String
    val body: String
    when {
        searching -> { icon = R.drawable.sym_search; title = stringResource(R.string.notes_no_match); body = stringResource(R.string.notes_no_match_body) }
        view == NoteView.All -> { icon = R.drawable.sym_edit_note; title = stringResource(R.string.notes_empty_title); body = stringResource(R.string.notes_empty_body) }
        view == NoteView.Pinned -> { icon = R.drawable.sym_keep; title = stringResource(R.string.notes_empty_pinned_title); body = stringResource(R.string.notes_empty_pinned_body) }
        view == NoteView.Tasks -> { icon = R.drawable.sym_check_circle; title = stringResource(R.string.notes_empty_tasks_title); body = stringResource(R.string.notes_empty_tasks_body) }
        view == NoteView.Recent -> { icon = R.drawable.sym_edit_note; title = stringResource(R.string.notes_empty_recent_title); body = stringResource(R.string.notes_empty_recent_body) }
        view == NoteView.Archive -> { icon = R.drawable.sym_archive; title = stringResource(R.string.notes_empty_archive_title); body = stringResource(R.string.notes_empty_archive_body) }
        view == NoteView.Trash -> { icon = R.drawable.sym_delete; title = stringResource(R.string.notes_empty_trash_view_title); body = stringResource(R.string.notes_empty_trash_view_body) }
        view is NoteView.Tag -> { icon = R.drawable.sym_edit_note; title = stringResource(R.string.notes_empty_tag_title, view.name); body = stringResource(R.string.notes_empty_tag_body) }
        else -> { icon = R.drawable.sym_edit_note; title = stringResource(R.string.notes_empty_att_title); body = stringResource(R.string.notes_empty_att_body) }
    }
    EmptyState(icon, title, body, modifier) {
        when {
            searching && onClearQuery != null -> SecondaryButton(stringResource(R.string.notes_clear_search), onClearQuery, tonal = true, height = 48.dp)
            !searching && view == NoteView.All -> org.desklink.mobile.ui.compose.PrimaryButton(stringResource(R.string.notes_new), { editing.value = NotesActivity.fresh() }, icon = R.drawable.sym_add, height = 48.dp)
            view != NoteView.All -> SecondaryButton(stringResource(R.string.notes_show_all), { state.pick(NoteView.All) }, tonal = true, height = 48.dp)
        }
    }
}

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

/** Bold, underlined and in the accent: a match reads without colour too. */
internal fun highlighted(text: String, ranges: List<Span>, color: Color, offset: Int = 0): androidx.compose.ui.text.AnnotatedString =
    androidx.compose.ui.text.buildAnnotatedString {
        append(text)
        ranges.forEach { r ->
            val a = (r.start + offset).coerceIn(0, text.length)
            val b = (r.end + offset).coerceIn(a, text.length)
            if (b > a) addStyle(androidx.compose.ui.text.SpanStyle(color = color, fontWeight = FontWeight.Bold, textDecoration = androidx.compose.ui.text.style.TextDecoration.Underline), a, b)
        }
    }

/** The snippet of a search hit with an ellipsis where it was cut, its highlights moved to match. */
internal fun snippetText(hit: NoteHit, color: Color): androidx.compose.ui.text.AnnotatedString {
    val lead = if (hit.snippetStartsMidText) "…" else ""
    val text = lead + hit.snippet.trim() + if (hit.snippetEndsMidText) "…" else ""
    val trimmed = hit.snippet.length - hit.snippet.trimStart().length
    return highlighted(text, hit.snippetRanges, color, lead.length - trimmed)
}

/** Row gestures: a tap opens (toggles while selecting), a long press opens the menu. */
@OptIn(androidx.compose.foundation.ExperimentalFoundationApi::class)
@Composable
private fun Modifier.noteGestures(selecting: Boolean, checked: Boolean, onOpen: () -> Unit, onMenu: () -> Unit): Modifier =
    if (selecting) toggleable(value = checked, role = Role.Checkbox, onValueChange = { onOpen() })
    else combinedClickable(role = Role.Button, onLongClickLabel = stringResource(R.string.notes_menu_select), onLongClick = onMenu, onClick = onOpen)
        .semantics { customActions = listOf(androidx.compose.ui.semantics.CustomAccessibilityAction("…") { onMenu(); true }) }

@Composable
private fun SelectMark(checked: Boolean) {
    val t = tokens
    if (checked) Icon(painterResource(R.drawable.sym_check_circle), contentDescription = null, tint = t.accentText, modifier = Modifier.size(24.dp))
    else Box(Modifier.size(24.dp).border(2.dp, t.textDim, CircleShape))
}

/** The design's note row: a 50 x 64 sheet, the title, one line of the note, its tags, its time at the end (11/500 dim). The open note sits on glass. */
@Composable
private fun NotesUi.NoteRow(
    note: Note, s: NoteSummary, hit: NoteHit?, open: Boolean, selecting: Boolean, checked: Boolean, divider: Boolean,
    onOpen: () -> Unit, onMenu: () -> Unit, metaOverride: String?, extra: @Composable () -> Unit = {},
) {
    val t = tokens
    val pinned = stringResource(R.string.notes_pinned)
    val big = LocalDensity.current.fontScale > 1.3f
    val whenText = org.desklink.mobile.ui.compose.ltrRun(noteWhen(note.modified))
    val glass = t.surface2
    val accent = t.accentText
    val title = remember(note.label, hit, accent) { highlighted(note.label, if (note.title.isNotBlank()) hit?.titleRanges.orEmpty() else emptyList(), accent) }
    val line = remember(note, hit, accent) {
        if (hit != null && hit.snippetRanges.isNotEmpty()) snippetText(hit, accent) else androidx.compose.ui.text.AnnotatedString(NotesModel.preview(note))
    }
    val second: androidx.compose.ui.text.AnnotatedString = when {
        metaOverride != null -> androidx.compose.ui.text.AnnotatedString(metaOverride)
        else -> line
    }
    Column(Modifier.fillMaxWidth()) {
        Row(
            Modifier.fillMaxWidth()
                
                .drawBehind { if (open) drawRect(glass) }
                .noteGestures(selecting, checked, onOpen, onMenu)
                .semantics(mergeDescendants = true) { if (!selecting) selected = open }
                .heightIn(min = 48.dp).padding(horizontal = 18.dp, vertical = 14.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            if (selecting) SelectMark(checked)
            Column(Modifier.weight(1f)) {
                Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.Top) {
                    Text(title, style = DeskLinkType.rowTitle.copy(fontWeight = FontWeight.SemiBold), color = t.text, maxLines = if (big) 3 else 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        if (s.hasAttachment) Icon(painterResource(R.drawable.sym_image), contentDescription = stringResource(R.string.notes_has_attachment), tint = t.textDim, modifier = Modifier.size(14.dp))
                        if (note.pinned) Icon(painterResource(R.drawable.sym_keep_filled), contentDescription = pinned, tint = t.accentText, modifier = Modifier.size(14.dp))
                        if (metaOverride == null) org.desklink.mobile.ui.compose.screen.tabs.MonoWhen(whenText)
                    }
                }
                // A note that is only a title has no second line, not an empty one.
                if (second.isNotBlank()) Text(second, style = DeskLinkType.body.copy(fontSize = 14.sp, lineHeight = 20.sp), color = t.textDim, maxLines = if (big) 3 else 2, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(top = 3.dp))
                if (s.tags.isNotEmpty()) TagChips(s.tags, Modifier.padding(top = 6.dp))
            }
        }
        extra()
        if (divider) Hairline(Modifier.padding(horizontal = 18.dp))
    }
}

/** A note of tick boxes: its title row, the first four lines to tick ("2 of 4"); a tick is saved as an edit of the note (the desk sees it). */
@Composable
private fun NotesUi.ChecklistRow(note: Note, openOnly: Boolean, selecting: Boolean, checked: Boolean, divider: Boolean, onOpen: () -> Unit, onMenu: () -> Unit) {
    val t = tokens
    val all = remember(note.body) { NotesModel.checklist(note.body) }
    val items = if (openOnly) all.filter { !it.done } else all
    val ticked = all.count { it.done }
    val pinned = stringResource(R.string.notes_pinned)
    Column(Modifier.fillMaxWidth().padding(horizontal = 18.dp).padding(bottom = 8.dp)) {
        Row(
            Modifier.fillMaxWidth().heightIn(min = 56.dp).noteGestures(selecting, checked, onOpen, onMenu)
                .semantics(mergeDescendants = true) {}.padding(vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            if (selecting) SelectMark(checked)
            TextAndTrailing(
                Modifier.weight(1f),
                text = {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        if (note.pinned) Icon(painterResource(R.drawable.sym_keep_filled), contentDescription = pinned, tint = t.accentText, modifier = Modifier.size(16.dp))
                        Text(note.label, style = DeskLinkType.rowTitle, color = t.text, maxLines = 2, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false))
                    }
                },
                trailing = { Text(org.desklink.mobile.ui.compose.ltrRun(stringResource(R.string.notes_checklist_progress, ticked, all.size)), style = DeskLinkType.metaSmall.merge(DeskLinkType.rowSummary.tabular()), color = t.textFaint, maxLines = 1) },
            )
        }
        Column(Modifier.padding(start = 0.dp)) {
            items.take(4).forEach { item ->
                CheckItem(item.label, item.done, { done ->
                    NotesStore.editNote(host, note.id, loaded = note.modified) { it.copy(body = NotesModel.tick(it.body, item, done)) }
                }, color = t.text)
            }
            if (items.size > 4) Text(stringResource(R.string.notes_checklist_more, items.size - 4), style = DeskLinkType.metaSmall, color = t.textFaint, modifier = Modifier.padding(start = 8.dp, top = 2.dp))
        }
        if (divider) Hairline(Modifier.padding(top = 8.dp))
    }
}

@Composable
internal fun NotesUi.SnippetsScreen(externalQuery: String, top: androidx.compose.ui.unit.Dp) {
    val t = tokens
    val revision by NotesStore.revision.collectAsState()
    val all = remember(revision) { NotesStore.snippets(host) }
    val snippets = remember(all, externalQuery) { all.filter { NotesModel.matches(it, externalQuery) } }
    val haptics = org.desklink.mobile.ui.compose.components.rememberDeskHaptics()
    Column(Modifier.fillMaxSize()) {
        if (snippets.isEmpty()) {
            EmptyState(R.drawable.sym_content_paste, stringResource(if (externalQuery.isBlank()) R.string.snippets_empty_title else R.string.notes_no_match), stringResource(R.string.snippets_empty_body), Modifier.padding(top = top, bottom = org.desklink.mobile.ui.compose.shell.LocalFloatingBarInset.current).verticalScroll(rememberScrollState()))
        } else {
            val scroll = androidx.compose.foundation.lazy.rememberLazyListState()
            org.desklink.mobile.ui.compose.TrackAtmosphere(scroll)
            LazyColumn(state = scroll, contentPadding = PaddingValues(top = top, bottom = 24.dp + org.desklink.mobile.ui.compose.shell.LocalFloatingBarInset.current)) {
                itemsIndexed(snippets, key = { _, it -> it.id }) { i, snippet ->
                    val copyLabel = stringResource(R.string.snippets_copy_named, snippet.label)
                    val last = i == snippets.lastIndex
                    val top = if (i == 0) 24.dp else 0.dp
                    val bottom = if (last) 24.dp else 0.dp
                    Column(itemMotion().fillMaxWidth().clip(RoundedCornerShape(top, top, bottom, bottom)).background(t.surface)) {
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
                        if (!last) Hairline(Modifier.padding(horizontal = 16.dp))
                    }
                }
                item { Text(stringResource(R.string.snippets_copy_hint), style = DeskLinkType.metaSmall, color = t.textFaint, modifier = Modifier.padding(horizontal = 16.dp, vertical = 12.dp)) }
            }
        }
    }
}

/** What stays put above the snippets: the notebook, and pinning the clipboard. */
@Composable
internal fun NotesUi.SnippetsHead() = Column {
    val t = tokens
    NotebookPicker(Modifier.padding(horizontal = 4.dp))
    // Pinning the clipboard is the list's first row, like New terminal on the Terminals tab.
    Row(
        Modifier.padding(vertical = 12.dp).fillMaxWidth().clip(RoundedCornerShape(24.dp)).background(t.surface).heightIn(min = 56.dp).clickable(role = Role.Button) { pinClipboard(host) }.padding(horizontal = 16.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        Icon(painterResource(R.drawable.sym_keep), contentDescription = null, tint = t.accentText, modifier = Modifier.size(24.dp))
        Text(stringResource(R.string.snippets_pin_clipboard), style = DeskLinkType.rowTitle, color = t.accentText)
    }
}
