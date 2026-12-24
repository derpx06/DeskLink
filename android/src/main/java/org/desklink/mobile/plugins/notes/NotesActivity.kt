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
import org.desklink.mobile.extensions.isReadable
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
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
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
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.update
import org.desklink.mobile.R
import org.desklink.mobile.plugins.notes.att.AttImport
import org.desklink.mobile.plugins.notes.att.AttLimitsUi
import org.desklink.mobile.plugins.notes.att.AttMessages
import org.desklink.mobile.plugins.notes.att.AttRef
import org.desklink.mobile.plugins.notes.att.Attachments
import org.desklink.mobile.ui.compose.DeskLinkTheme
import org.desklink.mobile.ui.compose.MonoFamily
import org.desklink.mobile.ui.compose.components.DeskCard
import org.desklink.mobile.ui.compose.components.EmptyState
import org.desklink.mobile.ui.compose.components.LargeTitle
import org.desklink.mobile.ui.compose.components.ScreenHeader
import org.desklink.mobile.ui.compose.tokens

/**
 * The note editor (F6): saves as you type and reads markdown-lite. Also "Save to DeskLink notes" in the share sheet.
 * It lists nothing: the Notes tab is the one list of notes and snippets, so when there is no note to edit (or the
 * editor closes) this goes there.
 */
class NotesActivity : AppCompatActivity() {
    /** The note being edited: an id, [NEW] for one not written yet, or null for none (then the Notes tab shows). */
    private val editing = mutableStateOf<String?>(null)

    /** Which part of the Notes tab to land on when this closes. */
    private var snippets = false

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        if (!intent.isReadable()) return finish()
        savedInstanceState?.let {
            editing.value = it.getString(STATE_EDITING)
            storing.value = it.getString(STATE_STORING)
            // Turned while it was still asking about something shared: asked again, never dropped.
            if (it.getBoolean(STATE_ASKING)) handle(intent)
        } ?: handle(intent)
        setContent { DeskLinkTheme(this) { Root() } }
    }

    override fun onStop() {
        NotesStore.flush(this)
        super.onStop()
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        if (!intent.isReadable()) return
        setIntent(intent)
        handle(intent)
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        outState.putString(STATE_EDITING, editing.value)
        outState.putString(STATE_STORING, storing.value)
        outState.putBoolean(STATE_ASKING, pendingShare.value != null || pendingStreams.value != null)
    }

    private val pendingShare = mutableStateOf<Pair<String, String>?>(null)

    private fun saveShared(subject: String, text: String) {
        val (body, cut) = NotesStore.fit(text)
        val id = NotesStore.newNote(this, subject.lineSequence().first(), body)
        // A text that is too long is never cut without saying so.
        DeskToast.show(this, if (id == null) NotesStore.noNoteReason() else if (cut) R.string.notes_saved_shared_cut else R.string.notes_saved_shared, true)
        editing.value = id
    }

    /** Pictures and files shared in from another app (notes-att-v1): asked first, then stored in a new note. */
    private val pendingStreams = mutableStateOf<List<android.net.Uri>?>(null)

    @Suppress("DEPRECATION")
    // The sender's word: file: paths and this app's own provider are refused (as ShareIntake does).
    private fun sharedStreams(intent: Intent): List<android.net.Uri> = org.desklink.mobile.plugins.share.ShareUris.fromOutside(this, when (intent.action) {
        // Read as Parcelable and kept only when a Uri: another app may send anything in the extra (a list of strings
        // threw a ClassCastException here, on the main thread, from an exported alias).
        Intent.ACTION_SEND -> listOfNotNull(runCatching { intent.getParcelableExtra<android.os.Parcelable>(Intent.EXTRA_STREAM) as? android.net.Uri }.getOrNull())
        Intent.ACTION_SEND_MULTIPLE -> runCatching { intent.getParcelableArrayListExtra<android.os.Parcelable>(Intent.EXTRA_STREAM).orEmpty().filterIsInstance<android.net.Uri>() }.getOrDefault(emptyList())
        else -> emptyList()
    })

    private var sharedText: String? = null

    /** Cancel on a share question ends this screen: it must not open the Notes tab as if something had been saved. */
    private var cancelled = false

    private fun cancelShare() {
        cancelled = true
        pendingShare.value = null
        pendingStreams.value = null
        finish()
    }

    /** The note that shared files are being stored in, or null. This screen stays until then: the right to read them ends with it. */
    private val storing = mutableStateOf<String?>(null)

    private fun saveStreams(uris: List<android.net.Uri>) {
        val id = NotesStore.newNote(this, "", sharedText?.let { NotesStore.fit(it).first }.orEmpty()) ?: return DeskToast.show(this, NotesStore.noNoteReason())
        running.update { it + id }
        storing.value = id
        val context = applicationContext
        org.desklink.mobile.helpers.ThreadHelper.execute {
            try {
                store(context, id, uris)
            } finally {
                running.update { it - id }
            }
        }
    }

    private fun handle(intent: Intent) {
        when {
            sharedStreams(intent).isNotEmpty() -> {
                // Text that came with the pictures is the note's own words, not dropped.
                sharedText = intent.getCharSequenceExtra(Intent.EXTRA_TEXT)?.toString()?.takeIf { it.isNotBlank() }
                pendingStreams.value = sharedStreams(intent)
            }
            intent.action == Intent.ACTION_SEND -> {
                // Any app can send this intent: asked first (see Root), saved only on a yes.
                pendingShare.value = org.desklink.mobile.plugins.share.ShareIntake.forNotes(intent) ?: return
            }
            intent.getBooleanExtra(EXTRA_NEW, false) -> editing.value = fresh()
            intent.hasExtra(EXTRA_NOTE) -> editing.value = intent.getStringExtra(EXTRA_NOTE)
            // No note to edit: the Notes tab, on its Snippets segment if that was asked.
            else -> {
                snippets = intent.getBooleanExtra(EXTRA_SNIPPETS, false)
                editing.value = null
            }
        }
    }

    @Composable
    private fun Root() {
        pendingShare.value?.let { (subject, text) ->
            DeskDialog(
                onDismissRequest = { cancelShare() },
                title = stringResource(R.string.notes_confirm_save_title),
                text = { androidx.compose.material3.Text((subject.ifBlank { text }).take(200)) },
                confirm = DialogAction(stringResource(R.string.notes_confirm_save)) { pendingShare.value = null; saveShared(subject, text) },
                dismiss = DialogAction(stringResource(R.string.cancel)) { cancelShare() },
            )
        }
        pendingStreams.value?.let { uris ->
            DeskDialog(
                onDismissRequest = { cancelShare() },
                title = stringResource(R.string.att_share_title),
                text = { androidx.compose.material3.Text(androidx.compose.ui.res.pluralStringResource(R.plurals.att_share_body, uris.size, uris.size)) },
                confirm = DialogAction(stringResource(R.string.notes_confirm_save)) { pendingStreams.value = null; saveStreams(uris) },
                dismiss = DialogAction(stringResource(R.string.cancel)) { cancelShare() },
            )
        }
        val id = editing.value
        val kept = storing.value
        val busy = kept != null && kept in running.collectAsState().value
        LaunchedEffect(kept, busy) { if (kept != null && !busy) { editing.value = kept; storing.value = null } }
        // Nothing to edit, or the editor closed (and no share question open): the Notes tab, which is where the notes are listed.
        LaunchedEffect(id, pendingShare.value, pendingStreams.value, kept) {
            if (id == null && kept == null && pendingShare.value == null && pendingStreams.value == null && !cancelled && !isFinishing) {
                // A share from another app ends here, in that app's task: DeskLink's own screen would trap its Back.
                if (!sharedIn(intent)) startActivity(org.desklink.mobile.ui.MainActivity.notesIntent(this@NotesActivity, snippets))
                finish()
            }
        }
        if (id == null) {
            if (busy) BackHandler { DeskToast.show(this, R.string.notes_saving) }
            Box(Modifier.fillMaxSize().background(tokens.bg), contentAlignment = Alignment.Center) {
                if (busy) androidx.compose.material3.Text(stringResource(R.string.notes_saving), color = tokens.textDim, style = org.desklink.mobile.ui.compose.DeskLinkType.meta)
            }
        } else {
            BackHandler { editing.value = null }
            androidx.compose.runtime.key(id) { Editor(id) { editing.value = null } }
        }
    }

    private val ui by lazy { NotesUi(this, editing) }

    @Composable
    private fun Editor(id: String, onClose: () -> Unit) = ui.Editor(id, onDone = onClose)

    companion object {
        /** What every "a new note" starts with; [fresh] makes one. */
        const val NEW = "\u0000new"

        /** Another new note: each its own, so asking for one while a new note is open starts the next, not the same again. */
        fun fresh() = NEW + System.nanoTime()

        /** True for a share sheet's intent: such a launch must finish without opening the app. */
        fun sharedIn(intent: Intent?) = intent?.action == Intent.ACTION_SEND || intent?.action == Intent.ACTION_SEND_MULTIPLE
        private const val STATE_EDITING = "editing"
        private const val STATE_ASKING = "asking"
        private const val STATE_STORING = "storing"

        /** The notes shared files are being stored in now: outlives a rotation of the screen that shows it. */
        private val running = MutableStateFlow(emptySet<String>())

        private fun store(context: Context, id: String, uris: List<android.net.Uri>) {
            val lines = mutableListOf<String>()
            var refused: String? = null
            for (u in uris.take(AttLimitsUi.PICK_AT_ONCE)) {
                when (val r = Attachments.add(context, id, Attachments.describe(context, u))) {
                    is AttImport.Result.Added -> lines += AttRef.forEntry(r.hash, r.entry).line()
                    is AttImport.Result.Refused -> refused = AttMessages.refusal(context, r)
                }
            }
            if (lines.isNotEmpty() && !Attachments.nameIn(context, id, lines)) refused = context.getString(R.string.att_err_no_note)
            refused?.let { DeskToast.show(context, it, true) }
        }
        const val EXTRA_SNIPPETS = "snippets"

        const val EXTRA_NOTE = "note"
        const val EXTRA_NEW = "new"

        fun intent(context: Context, snippets: Boolean = false, noteId: String? = null, newNote: Boolean = false): Intent =
            Intent(context, NotesActivity::class.java).putExtra(EXTRA_SNIPPETS, snippets).putExtra(EXTRA_NEW, newNote)
                .apply { noteId?.let { putExtra(EXTRA_NOTE, it) } }

        /** One tap on a snippet: on the clipboard (Android 13+ shows its own confirmation). */
        fun copy(context: Context, text: String) {
            val clipboard = context.getSystemService(ClipboardManager::class.java) ?: return
            clipboard.setPrimaryClip(ClipData.newPlainText(context.getString(R.string.snippets_tab_label), text))
            if (android.os.Build.VERSION.SDK_INT < android.os.Build.VERSION_CODES.TIRAMISU) {
                DeskToast.show(context, R.string.snippets_copied)
            }
        }

        /** Pins the clipboard's text (read while this app is in front, as Android requires). */
        fun pinClipboard(context: Context) {
            val clipboard = context.getSystemService(ClipboardManager::class.java)
            val text = clipboard?.primaryClip?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.coerceToText(context)?.toString().orEmpty()
            val message = when (NotesStore.pin(context, text)) {
                NotesStore.PinResult.Pinned -> R.string.snippets_pinned
                NotesStore.PinResult.Empty -> R.string.snippets_clipboard_empty
                NotesStore.PinResult.TooLong -> R.string.snippets_too_long
                NotesStore.PinResult.Full -> R.string.snippets_full
                NotesStore.PinResult.Unavailable -> R.string.notes_unavailable
            }
            DeskToast.show(context, message)
        }
    }
}
