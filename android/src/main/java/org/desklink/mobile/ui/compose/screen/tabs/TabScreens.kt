/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.screen.tabs

import org.desklink.mobile.ui.compose.findActivity
import org.desklink.mobile.ui.compose.itemMotion
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.screenTopPadding
import android.os.Build
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.ui.graphics.Color
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import org.desklink.mobile.ui.compose.components.deskSwitchColors
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.runtime.collectAsState
import org.desklink.mobile.DeskLinkApplication
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.components.glass
import org.desklink.mobile.ui.compose.enter
import org.desklink.mobile.plugins.folders.BucketUi
import org.desklink.mobile.plugins.notes.NotesActivity
import org.desklink.mobile.plugins.notes.NotesListHead
import org.desklink.mobile.plugins.notes.SnippetsHead
import org.desklink.mobile.plugins.notes.isTrashed
import org.desklink.mobile.plugins.notes.handleListKey
import androidx.compose.foundation.focusable
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import org.desklink.mobile.plugins.notes.NotesUi
import org.desklink.mobile.ui.compose.components.Hairline
import org.desklink.mobile.ui.compose.components.DeskSearchField
import org.desklink.mobile.ui.compose.components.dismissKeyboardOnScroll
import org.desklink.mobile.ui.compose.components.EmptyState
import org.desklink.mobile.ui.compose.components.SegmentedControl
import org.desklink.mobile.ui.compose.components.GroupRow
import org.desklink.mobile.ui.compose.components.LargeTitle
import org.desklink.mobile.ui.compose.components.SectionHeader
import org.desklink.mobile.ui.compose.components.StatusDot
import org.desklink.mobile.ui.compose.components.SessionPreview
import org.desklink.mobile.ui.compose.components.SessionPreviews
import org.desklink.mobile.ui.compose.screen.settings.ClipboardAutoSyncRows
import org.desklink.mobile.ui.compose.screen.settings.clipboardSummary
import org.desklink.mobile.ui.compose.DeskIconButton
import org.desklink.mobile.ui.compose.PrimaryButton
import org.desklink.mobile.ui.compose.SecondaryButton
import org.desklink.mobile.ui.compose.screen.transfers.FileFilter
import org.desklink.mobile.ui.compose.screen.transfers.FilesView
import org.desklink.mobile.ui.compose.screen.transfers.LiveTransfer
import org.desklink.mobile.ui.compose.screen.transfers.RECENT_LIMIT
import org.desklink.mobile.ui.compose.screen.transfers.TransferActions
import org.desklink.mobile.ui.compose.screen.transfers.recentTransfers
import org.desklink.mobile.ui.compose.tokens
import org.desklink.mobile.webrtc.terminal.TerminalLinkState
import org.desklink.mobile.plugins.share.TransferRecord

// ---- Files ----------------------------------------------------------------------------------------------------

/** The Bucket above, "Recent transfers" below it: one scrolling grid. */
@Composable
fun FilesTab(
    bucket: BucketUi,
    deviceId: String,
    deskName: String,
    live: LiveTransfer?,
    records: List<TransferRecord>,
    revision: Int,
    actions: TransferActions,
    /** Where received files go, in words ("the Downloads folder", a folder's name). */
    savedIn: String = "",
    /** Verified files that arrived but could not be saved, kept for a retry. */
    unsaved: List<org.desklink.mobile.plugins.share.UnpublishedFiles.Item> = emptyList(),
    /** Sends that cannot go on and must be shared again. */
    sendAgain: List<org.desklink.mobile.plugins.share.SendAgain.Item> = emptyList(),
    onSendAgain: (String) -> Unit = {},
    onDismissSendAgain: (String) -> Unit = {},
    /** Ids whose "Try again" is running. */
    retrying: List<String> = emptyList(),
    onRetryUnsaved: (String) -> Unit = {},
    onDiscardUnsaved: (String) -> Unit = {},
    /** A failed send's "Share again" (null for a failed receive, which only the computer can send again) and its dismissal. */
    onRetryLive: (() -> Unit)? = null,
    onDismissLive: () -> Unit = {},
    /** The other transfers under way beside [live], each with its own Cancel. */
    alsoLive: List<Pair<LiveTransfer, () -> Unit>> = emptyList(),
    /** The list is not known yet: designed placeholders instead of an empty state. */
    loading: Boolean = false,
    /** The list could not be read: one sentence and "Try again" ([onRetryLoad]). */
    error: Boolean = false,
    onRetryLoad: () -> Unit = {},
) {
    val t = tokens
    val wide = org.desklink.mobile.ui.compose.components.rememberWidthClass() != org.desklink.mobile.ui.compose.components.WidthClass.Compact
    // On a wide window a tap on a file picks it for the detail pane; the pane's Open is the system viewer, as on a phone.
    var selectedId by rememberSaveable { mutableStateOf<String?>(null) }
    // The tablet's preview pane put away with its close button (nothing open until a row is tapped again).
    var previewClosed by rememberSaveable { mutableStateOf(false) }
    // A removal waits five seconds behind "Undo" before it is made (the row is hidden meanwhile); leaving the tab makes it final, a
    // rotation does not.
    var pendingId by rememberSaveable { mutableStateOf<String?>(null) }
    val pending = records.find { it.id == pendingId }
    val latest by androidx.compose.runtime.rememberUpdatedState(records)
    val commit = { latest.find { it.id == pendingId }?.let { actions.onRemove(it) }; pendingId = null }
    val host = androidx.compose.ui.platform.LocalContext.current.findActivity()
    androidx.compose.runtime.DisposableEffect(Unit) { onDispose { if (host?.isChangingConfigurations != true) commit() } }
    val shownRecords = remember(records, pending) { if (pending == null) records else records.filter { it.id != pending?.id } }
    val paneActions = remember(actions, wide) {
        TransferActions(
            actions.onBack, actions.onSendFiles, actions.onCancelLive,
            onOpen = if (wide) ({ selectedId = it.id; previewClosed = false }) else actions.onOpen, onShare = actions.onShare, onOpenWith = actions.onOpenWith,
            onRemove = { if (it.id == selectedId) selectedId = null; commit(); pendingId = it.id },
        )
    }
    val detailActions = remember(actions, paneActions) { TransferActions(actions.onBack, actions.onSendFiles, actions.onCancelLive, actions.onOpen, actions.onShare, actions.onOpenWith, paneActions.onRemove) }
    var showAll by rememberSaveable { mutableStateOf(false) }
    var filter by rememberSaveable { mutableIntStateOf(0) }
    var searching by rememberSaveable { mutableStateOf(false) }
    var query by rememberSaveable { mutableStateOf("") }
    val searchFocus = remember { androidx.compose.ui.focus.FocusRequester() }
    // Opening the box puts the cursor in it once it has been laid out; closing it forgets the words, so the list is whole again.
    LaunchedEffect(searching) {
        if (searching) { androidx.compose.runtime.withFrameNanos { }; runCatching { searchFocus.requestFocus() } } else query = ""
    }
    androidx.activity.compose.BackHandler(enabled = searching && org.desklink.mobile.ui.compose.shell.LocalPageSettled.current) { searching = false }
    // Rows enter with a stagger on the first composition of the tab only.
    var entered by remember { mutableStateOf(false) }
    val animateIn = !entered
    LaunchedEffect(Unit) { kotlinx.coroutines.delay(700); entered = true }
    val gap = org.desklink.mobile.ui.compose.components.pageGap(wide)
    // Preview closed on a wide window: the files as a grid of cards across the whole width; a tap opens the preview pane again.
    val grid = wide && previewClosed
    val listPane: @Composable () -> Unit = {
    org.desklink.mobile.ui.compose.components.FrostedTop { top ->
    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
    // One column on a phone and in the list pane; a single column of 720 dp when the window is wide but not split.
    Box(Modifier.fillMaxSize().widthIn(max = if (grid) 1200.dp else 720.dp)) {
        // At the largest text the live card and the notices would fill the screen before the first file: they fold into one line
        // (what is moving, how many files need you) and open on a tap.
        val attention = sendAgain.size + unsaved.size
        val folds = androidx.compose.ui.platform.LocalDensity.current.fontScale > org.desklink.mobile.ui.compose.TextScale.HUGE && (live != null || attention > 0)
        var open by rememberSaveable { mutableStateOf(false) }
        // Everything above the list is part of it, in the design's order: the title, what needs you, the chips, then the Bucket.
        val head: androidx.compose.foundation.lazy.LazyListScope.() -> Unit = {
            item(key = "files-header") {
                Row(verticalAlignment = Alignment.Top, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Column(Modifier.weight(1f)) {
                        SerifTitle(stringResource(R.string.files_title), size = 36, mark = true)
                        if (savedIn.isNotEmpty()) Text(stringResource(R.string.files_saved_in, savedIn), style = DeskLinkType.tabSub, color = t.textDim, modifier = Modifier.padding(top = 6.dp))
                    }
                    // Only with files to look through; the icon turns into a cross while the box is open.
                    if (shownRecords.isNotEmpty() && !error && !loading) {
                        val searchLabel = stringResource(if (searching) R.string.files_search_close else R.string.files_search)
                        org.desklink.mobile.ui.compose.components.CircleIconButton(
                            if (searching) R.drawable.sym_close else R.drawable.sym_search, searchLabel, { searching = !searching },
                        )
                    }
                }
            }
            if (folds) item(key = "files-fold") {
                // The name on its own line (a name without spaces is shortened in the middle, never broken), the state under it.
                val detail = listOfNotNull(
                    live?.let { it.progress?.let { p -> "${(p * 100).toInt()}%" } ?: it.label },
                    if (attention > 0) androidx.compose.ui.res.pluralStringResource(R.plurals.files_attention, attention, attention) else null,
                ).joinToString(" \u00b7 ")
                val action = stringResource(if (open) R.string.files_hide_details else R.string.files_show_details)
                Row(
                    Modifier.padding(top = gap).fillMaxWidth().clip(RoundedCornerShape(16.dp)).background(t.surface)
                        .clickable(role = Role.Button, onClickLabel = action) { open = !open }
                        .heightIn(min = 56.dp).padding(start = 16.dp, end = 12.dp, top = 8.dp, bottom = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    Column(Modifier.weight(1f)) {
                        live?.let { Text(it.name, style = DeskLinkType.body.copy(fontWeight = FontWeight.Medium), maxLines = 1, overflow = androidx.compose.ui.text.style.TextOverflow.MiddleEllipsis) }
                        Text(detail, style = DeskLinkType.body, color = t.textDim)
                    }
                    Icon(painterResource(if (open) R.drawable.sym_expand_less else R.drawable.sym_expand_more), contentDescription = null, tint = t.textDim, modifier = Modifier.size(24.dp))
                }
            }
            if (!folds || open) {
                // One card for everything that moves. The first transfer can end while others go on: they keep the card.
                val rest = if (live != null) alsoLive else alsoLive.drop(1)
                val cancelFirst = if (live != null) actions.onCancelLive else alsoLive.firstOrNull()?.second ?: {}
                (live ?: alsoLive.firstOrNull()?.first)?.let { l -> item(key = "files-live") { Box(itemMotion().padding(top = gap)) { org.desklink.mobile.ui.compose.screen.transfers.LiveCard(l, cancelFirst, onRetry = onRetryLive.takeIf { live != null }, onDismiss = if (live != null) onDismissLive else cancelFirst, others = rest) } } }
                if (sendAgain.isNotEmpty() || unsaved.isNotEmpty()) item(key = "files-notices") {
                    // Notices scroll inside a share of the screen: several of them, or a large font, must not push the files off it.
                    val screenHeight = androidx.compose.ui.platform.LocalConfiguration.current.screenHeightDp
                    val fraction = if (androidx.compose.ui.platform.LocalDensity.current.fontScale > 1.3f && screenHeight >= 600) 0.7f else 0.45f
                    Column(itemMotion().padding(top = gap).heightIn(max = (screenHeight * fraction).dp).verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        sendAgain.forEach { item -> SendAgainCard(item, onSendAgain, onDismissSendAgain) }
                        unsaved.forEach { item -> UnsavedCard(item, item.id in retrying, onRetryUnsaved, onDiscardUnsaved) }
                    }
                }
            }
            if (shownRecords.isNotEmpty() && !error && !loading) item(key = "recent-chips") {
                Column(itemMotion()) {
                    // Slides open under the title and closes the same way: the chips and the list follow it, nothing jumps.
                    val still = org.desklink.mobile.ui.compose.LocalReducedMotion.current
                    androidx.compose.animation.AnimatedVisibility(
                        visible = searching,
                        enter = if (still) androidx.compose.animation.EnterTransition.None else androidx.compose.animation.expandVertically() + androidx.compose.animation.fadeIn(),
                        exit = if (still) androidx.compose.animation.ExitTransition.None else androidx.compose.animation.shrinkVertically() + androidx.compose.animation.fadeOut(),
                    ) {
                        PillSearchField(
                            query, { query = it; showAll = false }, stringResource(R.string.files_search_hint), stringResource(R.string.palette_clear),
                            Modifier.padding(top = gap - 7.dp), focusRequester = searchFocus,
                        )
                    }
                    org.desklink.mobile.ui.compose.screen.transfers.FileChipsRow(FileFilter.entries[filter], { filter = it.ordinal; showAll = false }, Modifier.padding(top = gap - 7.dp))
                }
            }
        }
        // Filtered and grouped when the files, the chip or "Show all" change, not on every tick of the screen.
        val limit = if (showAll) Int.MAX_VALUE else RECENT_LIMIT
        val view = androidx.compose.runtime.remember(shownRecords, filter, limit, query) { FilesView.of(shownRecords, FileFilter.entries[filter], limit, query) }
        bucket.Screen(
            deviceId, onBack = {}, embedded = true, onSendFiles = actions.onSendFiles, above = head, sectionGap = gap, topPadding = top,
            sidePadding = if (wide) PaddingValues(start = 4.dp, end = 28.dp) else PaddingValues(horizontal = 12.dp),
            below = {
                when {
                    error -> item(key = "files-error") {
                        EmptyState(R.drawable.sym_broken_image, stringResource(R.string.files_error_title), stringResource(R.string.files_error_body)) {
                            PrimaryButton(stringResource(R.string.files_try_again), onRetryLoad, height = 48.dp)
                        }
                    }
                    loading -> item(key = "files-loading") { Box(Modifier.padding(top = gap)) { org.desklink.mobile.ui.compose.screen.transfers.FilesSkeleton() } }
                    else -> recentTransfers(
                        deskName, live, shownRecords, revision, paneActions, selectedId = if (wide && !previewClosed) selectedId else null,
                        filter = FileFilter.entries[filter], onFilter = { filter = it.ordinal; showAll = false },
                        view = view, limit = limit, onShowAll = { showAll = true }, animateIn = animateIn, gap = gap, grid = grid, query = query,
                    )
                }
            },
        )
        // The same floating button as Notes' New note: sending is the screen's main action, one tap from anywhere in the list.
        // With no files the empty state has its own Send files button, so the floating one waits for the first.
        if (pending == null && (shownRecords.isNotEmpty() || live != null)) org.desklink.mobile.ui.compose.DeskExtendedFab(
            stringResource(R.string.home_send_files), R.drawable.sym_upload_file, actions.onSendFiles,
            // Inside the list's own edge, as on Notes: beside the preview the list ends 28 dp before its pane does.
            Modifier.align(Alignment.BottomEnd).padding(end = if (wide) 32.dp else 16.dp, bottom = 16.dp + org.desklink.mobile.ui.compose.shell.LocalFloatingBarInset.current),
        )
        pending?.let { r ->
            org.desklink.mobile.ui.compose.screen.transfers.UndoBar(
                stringResource(R.string.files_removed, r.name), stringResource(R.string.undo),
                onUndo = { pendingId = null }, onExpire = { commit() },
                modifier = Modifier.align(Alignment.BottomCenter).padding(bottom = org.desklink.mobile.ui.compose.shell.LocalFloatingBarInset.current),
                key = r.id,
            )
        }
    }
    }
    }
    }
    if (!wide || previewClosed) { listPane(); return }
    org.desklink.mobile.ui.compose.components.TwoPane(
        list = listPane,
        detail = {
            org.desklink.mobile.ui.compose.screen.transfers.FilePreviewPane(
                // Only what the filter lists can be previewed: a PDF stays open under "Images" no longer.
                if (previewClosed) null else {
                    val listed = org.desklink.mobile.ui.compose.screen.transfers.FilesView.of(shownRecords, FileFilter.entries[filter], Int.MAX_VALUE, query).groups.flatMap { it.second }
                    listed.firstOrNull { it.id == selectedId } ?: listed.firstOrNull()
                },
                deskName, revision, detailActions, onClose = { previewClosed = true },
            )
        },
        listWidth = 440.dp, divider = false, listFraction = 0.41f,
    )
}

/** A send that cannot go on: plain words, and the two things that can be done. */
@Composable
private fun SendAgainCard(
    item: org.desklink.mobile.plugins.share.SendAgain.Item,
    onSendAgain: (String) -> Unit,
    onDismiss: (String) -> Unit,
) = NoticeCard(
    stringResource(R.string.send_again_title, item.name),
    stringResource(if (item.unreadable) R.string.send_again_body_unreadable else R.string.send_again_body_changed),
    stringResource(R.string.send_again_button), { onSendAgain(item.id) },
    stringResource(R.string.send_again_dismiss), { onDismiss(item.id) },
)

/** A file that arrived whole but could not be saved. */
@Composable
private fun UnsavedCard(
    item: org.desklink.mobile.plugins.share.UnpublishedFiles.Item,
    busy: Boolean,
    onRetry: (String) -> Unit,
    onDiscard: (String) -> Unit,
) = NoticeCard(
    stringResource(R.string.files_unsaved_title, item.name),
    if (item.storageFull) stringResource(R.string.files_unsaved_body_full) else stringResource(R.string.files_unsaved_body),
    // While it runs a second tap would start a second copy: the buttons do nothing until it has an answer.
    stringResource(if (busy) R.string.files_saving_label else R.string.files_unsaved_retry), { if (!busy) onRetry(item.id) },
    stringResource(R.string.files_unsaved_discard), { if (!busy) onDiscard(item.id) },
)

/** A file that needs a decision, flat: what happened in the coral tint, then two text buttons (48 dp) at the end. */
@Composable
private fun NoticeCard(title: String, body: String, primary: String, onPrimary: () -> Unit, secondary: String, onSecondary: () -> Unit) {
    val t = tokens
    Column(
        Modifier
            .fillMaxWidth()
            .background(t.coralContainer, org.desklink.mobile.ui.compose.DeskLinkShape.banner)
            .padding(start = 16.dp, end = 8.dp, top = 12.dp, bottom = 4.dp),
    ) {
        Column(Modifier.padding(end = 8.dp).semantics(mergeDescendants = true) {}, verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(title, style = DeskLinkType.section.copy(fontWeight = FontWeight.Medium), color = t.coralText)
            Text(body, style = DeskLinkType.body, color = t.text)
        }
        @OptIn(ExperimentalLayoutApi::class)
        FlowRow(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(0.dp, Alignment.End)) {
            org.desklink.mobile.ui.compose.DeskTextButton(secondary, onSecondary)
            org.desklink.mobile.ui.compose.DeskTextButton(primary, onPrimary)
        }
    }
}

// ---- Notes ----------------------------------------------------------------------------------------------------

/**
 * Notes | Snippets | Clipboard. The clipboard sync switch stays in the header (it is the same setting as the first row of the
 * Clipboard page); the search field above the segments searches notes and snippets.
 */
@Composable
fun NotesTab(
    notes: NotesUi,
    host: android.app.Activity,
    deskName: String,
    clipboardOn: Boolean,
    onClipboard: (Boolean) -> Unit,
    onSendClipboard: () -> Unit,
    onMessage: (String) -> Unit,
    /** A segment asked for from outside (1 = Snippets); [onSegmentShown] says it was taken. */
    segmentRequest: Int? = null,
    onSegmentShown: () -> Unit = {},
) {
    val t = tokens
    // Declared before the editor takes over, so the search and the segment are still there when it closes.
    var segment by rememberSaveable { mutableIntStateOf(0) }
    LaunchedEffect(segmentRequest) { segmentRequest?.let { segment = it; onSegmentShown() } }
    var query by rememberSaveable { mutableStateOf("") }
    // The caller reads the setting from preferences, which Compose does not observe: the switch follows a tap at once, and
    // the caller's value whenever that changes (F41: it stayed "on" after a tap turned sharing off, and the next tap sent "off" again).
    var shared by remember(clipboardOn) { mutableStateOf(clipboardOn) }
    val setShared: (Boolean) -> Unit = { shared = it; onClipboard(it) }
    val editing = notes.editing.value
    val list = org.desklink.mobile.plugins.notes.rememberNotesListState(host)
    val wide = org.desklink.mobile.ui.compose.components.rememberWidthClass() != org.desklink.mobile.ui.compose.components.WidthClass.Compact
    // Three columns (rail | list | editor) from 900 dp; below that the rail's views are the chip row above the list.
    val threeColumns = androidx.compose.ui.platform.LocalConfiguration.current.screenWidthDp >= 900
    val editor: @Composable (String) -> Unit = { id ->
        // A different note (or a new one) starts a fresh editor; the shell takes the tab bar off the keyboard's inset.
        androidx.compose.runtime.key(id) {
            notes.Editor(
                id, embedded = true, inPane = wide,
                // A tag tapped in the editor filters the list by it and closes the editor on a phone.
                onTagClick = { tag -> list.pick(org.desklink.mobile.plugins.notes.NoteView.Tag(tag)); if (!wide) notes.editing.value = null },
            ) { notes.editing.value = null }
        }
    }
    val searchFocus = remember { androidx.compose.ui.focus.FocusRequester() }
    val paneFocus = remember { androidx.compose.ui.focus.FocusRequester() }
    var searchHasFocus by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) { if (wide) runCatching { paneFocus.requestFocus() } }
    LaunchedEffect(editing) { if (editing == null) list.focus = false }
    // No separate rail column: the views are always the chip row at the top of the list.
    val railShown = false
    val listPane: @Composable () -> Unit = {
    Box(
        Modifier.fillMaxSize()
            .focusRequester(paneFocus).focusable()
            .onPreviewKeyEvent { e -> e.type == KeyEventType.KeyDown && segment < 2 && notes.handleListKey(list, e, searchHasFocus) { runCatching { searchFocus.requestFocus() } } },
        contentAlignment = Alignment.TopCenter,
    ) {
    // One column on a wide screen (a tablet): lines stay short. The page's own side padding: 12 on a phone, 4 / 28 in a list pane.
    val side = if (wide) PaddingValues(start = 4.dp, end = 28.dp) else PaddingValues(horizontal = 12.dp)
    org.desklink.mobile.ui.compose.components.FrostedTop(Modifier.dismissKeyboardOnScroll(), header = {
    Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.TopCenter) {
    Column(Modifier.widthIn(max = 720.dp).padding(side)) {
        val big = androidx.compose.ui.platform.LocalDensity.current.fontScale > org.desklink.mobile.ui.compose.TextScale.LARGE
        val revision by org.desklink.mobile.plugins.notes.NotesStore.revision.collectAsState()
        val count = remember(revision) { org.desklink.mobile.plugins.notes.NotesStore.notes(host).count { !it.isTrashed } }
        val synced by notes.rememberSynced()
        // The computer whose notebook is shown, not merely the one the home screen is on.
        val bookName = remember(revision) {
            org.desklink.mobile.plugins.notes.NotesStore.notebooks(host).let { (books, shown) -> books.firstOrNull { it.first == shown }?.second }
        }.orEmpty().ifEmpty { deskName }
        val sub = if (segment == 1) {
            val snippets = remember(revision) { org.desklink.mobile.plugins.notes.NotesStore.snippets(host).size }
            androidx.compose.ui.res.pluralStringResource(R.plurals.snippets_count, snippets, snippets)
        } else if (segment == 2) stringResource(if (shared) R.string.settings_quick_clipboard_on else R.string.home_clipboard_off, deskName)
        else if (synced) androidx.compose.ui.res.pluralStringResource(R.plurals.notes_count_synced, count, count, bookName) else androidx.compose.ui.res.pluralStringResource(R.plurals.notes_count_local, count, count)
        Row(Modifier.fillMaxWidth().padding(top = 10.dp), horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.Top) {
            Column(Modifier.weight(1f)) {
                SerifTitle(stringResource(R.string.notes_title), mark = true)
                Text(sub, style = DeskLinkType.tabSub, color = t.textDim, maxLines = 2, overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis, modifier = Modifier.padding(top = 6.dp))
            }
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                // The same height with or without the buttons, so the segments below do not jump when the view changes.
                if (segment == 0) {
                    if (wide && editing != null) org.desklink.mobile.ui.compose.components.CircleIconButton(R.drawable.sym_aspect_ratio, stringResource(R.string.notes_focus_enter), { list.focus = true })
                    org.desklink.mobile.plugins.notes.NotesSortButton(list)
                } else Spacer(Modifier.height(48.dp))
            }
        }
        Spacer(Modifier.height(14.dp))
        val segments = listOf(stringResource(R.string.notes_tab_notes), stringResource(R.string.notes_tab_snippets), stringResource(R.string.notes_tab_clipboard))
        val search: @Composable (Modifier) -> Unit = { m ->
            PillSearchField(
                query, { query = it }, stringResource(if (big) R.string.notes_search else R.string.notes_search_all), stringResource(R.string.palette_clear),
                m.onFocusChanged { searchHasFocus = it.hasFocus }, focusRequester = searchFocus,
            )
        }
        // Decided by the room this pane has, not the window's width (the list is a 360 dp pane beside the editor on a tablet).
        androidx.compose.foundation.layout.BoxWithConstraints {
            if (maxWidth >= 640.dp) {
                // Wide or sideways: the search and the three views share one row (a landscape phone has no height to spend on two).
                Row(Modifier, horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
                    if (segment < 2) search(Modifier.weight(1f)) else Box(Modifier.weight(1f))
                    SegmentedControl(segments, segment, { segment = it }, Modifier.width(360.dp))
                }
            } else {
                Column(Modifier, verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    SegmentedControl(segments, segment, { segment = it })
                    if (segment < 2) search(Modifier)
                }
            }
        }
        when (segment) {
            0 -> notes.NotesListHead(list, chips = !railShown)
            1 -> notes.SnippetsHead()
        }
    }
    }
    }) { headHeight ->
        val top = headHeight + 4.dp
        Box(Modifier.fillMaxSize().widthIn(max = 720.dp).padding(side)) {
            when (segment) {
                0 -> {
                    notes.NotesList(query, floatingNew = true, state = list, top = top, onClearQuery = { query = "" })
                    if (!list.selecting && list.view != org.desklink.mobile.plugins.notes.NoteView.Trash) {
                        org.desklink.mobile.plugins.notes.NotesFab(
                            { notes.editing.value = NotesActivity.fresh() },
                            Modifier.align(Alignment.BottomEnd).padding(end = 4.dp, bottom = 16.dp + org.desklink.mobile.ui.compose.shell.LocalFloatingBarInset.current),
                        )
                    }
                }
                1 -> notes.SnippetsList(query, top)
                else -> ClipboardPanel(host, deskName, shared, setShared, onSendClipboard, onMessage, top, history = !wide)
            }
        }
    }
    }
    }
    // A phone: the editor slides over the list. A tablet or a wide window: the list stays, the editor is its detail.
    // One editor at a time: a second one alive during the move would save over the first, so note to note swaps at once.
    if (!wide) {
        org.desklink.mobile.ui.compose.shell.PageSwap(editing, depth = { if (it == null) 0 else 1 }, contentKey = { it != null }) { id -> if (id == null) listPane() else editor(id) }
        return
    }
    val detail: @Composable () -> Unit = {
        Box(Modifier.fillMaxSize().screenTopPadding().padding(end = 22.dp, bottom = 18.dp)) {
            // One editor at a time (a second one alive during a cross-fade would save over the first): a new pick fades in.
            androidx.compose.runtime.key(editing) { val id = editing
                org.desklink.mobile.ui.compose.components.DetailPane(Modifier.fillMaxSize().then(Modifier.enter()), padding = 0.dp) {
                    if (id != null) editor(id)
                    else Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                        // Only the Notes tab starts a note here: Snippets and Clipboard have their own lists.
                        if (segment == 0) EmptyState(R.drawable.sym_edit_note, stringResource(R.string.notes_select_title), stringResource(R.string.notes_select_body)) {
                            PrimaryButton(stringResource(R.string.notes_new), { notes.editing.value = NotesActivity.fresh() }, icon = R.drawable.sym_add, height = 48.dp)
                        } else if (segment == 1) EmptyState(R.drawable.sym_keep, stringResource(R.string.snippets_select_title), stringResource(R.string.snippets_select_body)) {}
                        else ClipboardHistory(host)
                    }
                }
            }
        }
    }
    // The editor's own header carries the expand / collapse button (it is the same toggle as Focus mode in the list's header).
    val expand = remember(list.focus) { org.desklink.mobile.plugins.notes.editor.NoteExpand(list.focus) { list.focus = !list.focus } }
    val detailWithExpand: @Composable () -> Unit = {
        androidx.compose.runtime.CompositionLocalProvider(org.desklink.mobile.plugins.notes.editor.LocalNoteExpand provides expand) { detail() }
    }
    if (list.focus) {
        // Focus mode: the editor alone, collapsed again from its own header.
        Box(Modifier.fillMaxSize()) { detailWithExpand() }
        return
    }
    Row(Modifier.fillMaxSize()) {
        if (railShown) org.desklink.mobile.plugins.notes.NotesRail(list, Modifier.width(200.dp).fillMaxHeight().screenTopPadding().padding(start = 16.dp, end = 8.dp, top = 96.dp))
        org.desklink.mobile.ui.compose.components.TwoPane(
            list = listPane,
            detail = detailWithExpand,
            modifier = Modifier.weight(1f),
            listWidth = 400.dp, divider = false, listFraction = 0.41f,
        )
    }
}

/** Why there is no list of earlier copies, and how to keep one. */
@Composable
private fun ClipboardHistory(host: android.app.Activity) =
    EmptyState(R.drawable.sym_content_paste, stringResource(R.string.notes_clipboard_history_title), stringResource(R.string.notes_clipboard_history_body)) {
        SecondaryButton(stringResource(R.string.notes_clipboard_pin), { NotesActivity.pinClipboard(host) }, tonal = true, height = 48.dp, icon = R.drawable.sym_keep)
    }

/** Sync, automatic sync, send now, and the truth about history: Android lets an app read only what is on the clipboard now. */
@Composable
private fun ClipboardPanel(
    host: android.app.Activity,
    deskName: String,
    on: Boolean,
    onChange: (Boolean) -> Unit,
    onSendClipboard: () -> Unit,
    onMessage: (String) -> Unit,
    top: androidx.compose.ui.unit.Dp,
    /** Off beside the wide window's pane, which says the same thing in the room it has. */
    history: Boolean = true,
) {
    val context = LocalContext.current
    val prefs = remember { androidx.preference.PreferenceManager.getDefaultSharedPreferences(context) }
    var revision by remember { mutableIntStateOf(0) }
    @Suppress("UNUSED_EXPRESSION") revision
    val scroll = rememberScrollState()
    org.desklink.mobile.ui.compose.TrackAtmosphere(scroll)
    Column(Modifier.fillMaxSize().verticalScroll(scroll).padding(top = top)) {
        // The share switch first, with what it does in one line; the rows under it only when it is on. One card, as in Settings.
        org.desklink.mobile.ui.compose.screen.settings.SettingsGroup(Modifier.padding(top = 12.dp)) {
            GroupRow(
                stringResource(R.string.settings_phone_clipboard),
                icon = R.drawable.sym_content_paste,
                subtitle = if (on) clipboardSummary(deskName) else stringResource(R.string.home_clipboard_off),
                checked = on,
                onClick = { onChange(!on) },
            )
            if (on && Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) ClipboardAutoSyncRows(deskName, prefs, onMessage, changed = { revision++ })
            if (on) GroupRow(stringResource(R.string.home_send_clipboard, deskName), icon = R.drawable.sym_upload, onClick = onSendClipboard)
        }
        if (history) ClipboardHistory(host)
        Spacer(Modifier.height(org.desklink.mobile.ui.compose.shell.LocalFloatingBarInset.current))
    }
}
