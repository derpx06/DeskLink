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
class NotesUi(
    internal val host: ComponentActivity,
    val editing: androidx.compose.runtime.MutableState<String?>,
    /** Shows [message] with an Undo that runs `undo`; null where there is no snackbar (the full-screen Notes activity). */
    internal val undoable: ((message: String, undo: () -> Unit) -> Unit)? = null,
    /** Whether notes can reach a computer right now: a paired one with its WebRTC feature link up (notes are feature traffic). */
    internal val syncReady: () -> Boolean = ::computerSyncReady,
    internal val notWritten: kotlinx.coroutines.flow.StateFlow<Boolean> = NotesStore.notWritten,
) {
    /** The notes list ([externalQuery]: the Notes tab's own search field; [floatingNew]: the New note button floats over the list). See NotesList.kt. */
    @Composable
    fun NotesList(
        externalQuery: String? = null,
        floatingNew: Boolean = true,
        state: NotesListState = rememberNotesListState(host),
        chips: Boolean = true,
        /** Set when the caller shows [NotesListHead] itself, over the list: how much of the list's top it covers. */
        top: androidx.compose.ui.unit.Dp? = null,
        onClearQuery: (() -> Unit)? = null,
    ) = NotesListScreen(externalQuery, floatingNew, state, chips, top, onClearQuery)

    /** Whether the computer is reachable for notes, read from the live link every 2 s (a link that drops must stop saying "both"). */
    @Composable
    fun rememberSynced(): androidx.compose.runtime.State<Boolean> = androidx.compose.runtime.produceState(syncReady()) { while (true) { value = syncReady(); delay(2_000) } }

    @Composable
    fun SnippetsList(externalQuery: String = "", top: androidx.compose.ui.unit.Dp) = SnippetsScreen(externalQuery, top)

    /** The note editor ([onTagClick]: a #tag chip was tapped; the tag comes without the `#`). See NoteEditor.kt. */
    @Composable
    fun Editor(start: String, embedded: Boolean = false, inPane: Boolean = false, onTagClick: (String) -> Unit = {}, onDone: () -> Unit) = EditorScreen(start, embedded, inPane, onTagClick, onDone)
}
