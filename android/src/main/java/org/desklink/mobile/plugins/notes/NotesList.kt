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

/** The notes list as the screen shows it, computed off the main thread. */
private class DerivedNotes(val total: Int, val found: Int, val blocks: List<NotesModel.Block>)

@Composable
internal fun NotesUi.NotesListScreen(externalQuery: String?, floatingNew: Boolean) {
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
private fun NotesUi.NoteRow(note: Note, onOpen: () -> Unit, divider: Boolean) {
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
private fun NotesUi.ChecklistRow(note: Note, onOpen: () -> Unit) {
    val t = tokens
    val items = remember(note.body) { NotesModel.checklist(note.body) }
    val ticked = items.count { it.done }
    val pinned = stringResource(R.string.notes_pinned)
    Column(Modifier.fillMaxWidth().padding(bottom = 8.dp)) {
        Row(
            Modifier.fillMaxWidth().heightIn(min = 56.dp).clickable(role = Role.Button, onClickLabel = stringResource(R.string.notes_edit), onClick = onOpen)
                .semantics(mergeDescendants = true) {}.padding(vertical = 8.dp),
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
        Column(Modifier.padding(start = 0.dp)) {
            items.take(4).forEach { item ->
                CheckItem(item.label, item.done, { done ->
                    NotesStore.editNote(host, note.id, loaded = note.modified) { it.copy(body = NotesModel.setChecked(it.body, item.line, done)) }
                }, color = t.text)
            }
            if (items.size > 4) Text(stringResource(R.string.notes_checklist_more, items.size - 4), style = DeskLinkType.metaSmall, color = t.textFaint, modifier = Modifier.padding(start = 8.dp, top = 2.dp))
        }
        Hairline(Modifier.padding(top = 8.dp))
    }
}

@Composable
internal fun NotesUi.SnippetsScreen(externalQuery: String) {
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
