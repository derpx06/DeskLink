/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */
package org.desklink.mobile.plugins.folders

import org.desklink.mobile.ui.compose.cardEdge
import org.desklink.mobile.ui.compose.DeskLinkShape
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.screenTopPadding
import org.desklink.mobile.ui.compose.components.DeskToast
import android.content.ClipData
import org.desklink.mobile.helpers.DeskNames
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.DocumentsContract
import android.webkit.MimeTypeMap
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.annotation.DrawableRes
import androidx.appcompat.app.AppCompatActivity
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.clickable
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.foundation.horizontalScroll
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.calculateStartPadding
import androidx.compose.foundation.layout.calculateEndPadding
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.text
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.FileProvider
import org.desklink.mobile.DeskLinkApplication
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.IconHues
import org.desklink.mobile.ui.compose.hueTint
import org.desklink.mobile.ui.compose.isHighContrast
import org.desklink.mobile.ui.compose.pressScale
import org.desklink.mobile.ui.compose.components.IconTile
import org.desklink.mobile.ui.compose.components.glass
import org.desklink.mobile.plugins.share.TransferRecord
import org.desklink.mobile.plugins.share.hasPicture
import org.desklink.mobile.plugins.share.previewKind
import org.desklink.mobile.ui.compose.DeskLinkTheme
import org.desklink.mobile.ui.compose.MonoFamily
import org.desklink.mobile.ui.compose.DeskTextButton
import org.desklink.mobile.ui.compose.PrimaryButton
import org.desklink.mobile.ui.compose.SecondaryButton
import org.desklink.mobile.ui.compose.components.DeskDialog
import org.desklink.mobile.ui.compose.components.DeskProgressBar
import org.desklink.mobile.ui.compose.components.DeskTextField
import org.desklink.mobile.ui.compose.components.DialogAction
import org.desklink.mobile.ui.compose.components.HeroCard
import org.desklink.mobile.ui.compose.screen.transfers.BucketStatus
import org.desklink.mobile.ui.compose.screen.transfers.bucketStatus
import org.desklink.mobile.ui.compose.screen.transfers.recentBucketFiles
import org.desklink.mobile.ui.compose.components.IconCircle
import org.desklink.mobile.ui.compose.components.IconTile
import org.desklink.mobile.ui.compose.components.StatusDot
import org.desklink.mobile.ui.compose.screen.transfers.BucketBreakdown
import androidx.compose.ui.semantics.heading
import androidx.compose.foundation.layout.widthIn
import org.desklink.mobile.ui.compose.components.LargeTitle
import org.desklink.mobile.ui.compose.components.ScreenHeader
import org.desklink.mobile.ui.compose.components.shimmer
import androidx.compose.runtime.produceState
import org.desklink.mobile.plugins.share.PreviewKind
import org.desklink.mobile.ui.compose.screen.transfers.kindGlyphTint
import org.desklink.mobile.ui.compose.screen.transfers.extensionBadge
import org.desklink.mobile.ui.compose.screen.transfers.FilePreview
import org.desklink.mobile.ui.compose.screen.transfers.Thumbnails
import org.desklink.mobile.ui.compose.screen.transfers.iconFor
import org.desklink.mobile.ui.compose.screen.transfers.rememberFilePreview
import org.desklink.mobile.ui.compose.tokens
import java.io.File
import androidx.activity.ComponentActivity
import org.desklink.mobile.plugins.folders.BucketActivity.Companion.folderUri
import org.desklink.mobile.plugins.folders.BucketActivity.Companion.skipText
import org.desklink.mobile.plugins.folders.BucketActivity.Companion.summaryText
import org.desklink.mobile.plugins.folders.BucketActivity.Companion.MAX_SHARED

/** What the Bucket screen asks the engine to do; a test swaps it to see which was asked. */
interface BucketCommands {
    fun syncNow(deviceId: String)
    fun setPaused(deviceId: String, paused: Boolean)
    fun turnOff(deviceId: String)
    fun resolve(deviceId: String, path: String, how: BucketEngine.Resolve)
}

/** The real thing. */
object EngineCommands : BucketCommands {
    override fun syncNow(deviceId: String) = BucketEngine.syncNow(deviceId)
    override fun setPaused(deviceId: String, paused: Boolean) = BucketEngine.setPaused(deviceId, paused)
    override fun turnOff(deviceId: String) = BucketEngine.turnOff(deviceId)
    override fun resolve(deviceId: String, path: String, how: BucketEngine.Resolve) = BucketEngine.resolve(deviceId, path, how)
}

/**
 * The Bucket's screen as a reusable piece: the Bucket activity hosts it full screen, and the Files tab
 * hosts it ([embedded]) under its own header. Everything that needs an Activity goes through [host].
 *
 * [pendingUris] / [pendingText]: shared in from another app, added as soon as the Bucket is on.
 */
class BucketUi(
    private val host: ComponentActivity,
    private val pendingUris: androidx.compose.runtime.MutableState<List<Uri>> = mutableStateOf(emptyList()),
    private val pendingText: androidx.compose.runtime.MutableState<String?> = mutableStateOf(null),
    /** Whether the computer is reachable now (a test says it without a running app). */
    private val isConnected: (String) -> Boolean = { id -> DeskLinkApplication.getInstance().getDevice(id)?.hasActiveWebRtcFeatureTransport == true },
    private val commands: BucketCommands = EngineCommands,
) {
    private val resources get() = host.resources
    private val cacheDir get() = host.cacheDir
    private val packageName get() = host.packageName
    private val contentResolver get() = host.contentResolver
    private fun getString(id: Int, vararg args: Any) = host.getString(id, *args)
    private fun runOnUiThread(block: () -> Unit) = host.runOnUiThread(block)
    private fun startActivity(intent: Intent) = host.startActivity(intent)
    private fun <T : Any> getSystemService(cls: Class<T>): T? = host.getSystemService(cls)

    @Composable
    fun Screen(
        deviceId: String,
        onBack: () -> Unit,
        embedded: Boolean = false,
        /** More list items after the Bucket's card (the Files tab's filter chips and file rows). Used with [embedded] only. */
        below: (androidx.compose.foundation.lazy.LazyListScope.() -> Unit)? = null,
        /** Items before the Bucket row (the Files tab's filter chips). Used with [embedded] only. */
        above: (androidx.compose.foundation.lazy.LazyListScope.() -> Unit)? = null,
        /** The page's gap between blocks and its side padding (the design's 32 / 12 on a phone). Used with [embedded] only. */
        sectionGap: androidx.compose.ui.unit.Dp = org.desklink.mobile.ui.compose.components.pageGap(false),
        sidePadding: PaddingValues = PaddingValues(horizontal = 12.dp),
        /** What the clock covers of the list. Used with [embedded] only. */
        topPadding: androidx.compose.ui.unit.Dp = 0.dp,
        /** The Files tab's "Send files" (to the computer). */
        onSendFiles: () -> Unit = {},
    ) {
        val t = tokens
        val context = LocalContext.current
        val desk = remember(deviceId) { DeskNames.of(deviceId) }
        val views by BucketEngine.views.collectAsState()
        val view = views[deviceId]
        val on = view?.treeUri != null && view.phase != Phase.ASKING
        var plusMenu by remember { mutableStateOf(false) }
        var overflow by remember { mutableStateOf(false) }
        var photo by rememberSaveable { mutableStateOf<String?>(null) }
        // Where we are in the Bucket ("" = the top), and what is selected (long-press starts selecting).
        var path by rememberSaveable { mutableStateOf("") }
        var selected by rememberSaveable { mutableStateOf(setOf<String>()) }
        var newFolder by rememberSaveable { mutableStateOf(false) }
        var moving by rememberSaveable { mutableStateOf(false) }
        var confirmRemove by rememberSaveable { mutableStateOf(false) }
        val selecting = selected.isNotEmpty()
        BackHandler((selecting || path.isNotEmpty()) && org.desklink.mobile.ui.compose.shell.LocalPageSettled.current) { if (selecting) selected = emptySet() else path = BucketLevel.parent(path) }

        fun report(result: BucketEngine.AddResult) = runOnUiThread { toast(addMessage(result)) }

        val pickFolder = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { tree ->
            tree ?: return@rememberLauncherForActivityResult
            if (!BucketEngine.turnOn(host, deviceId, tree)) toast(getString(R.string.bucket_folder_failed))
        }
        // Decided when the banner is tapped (a missing folder starts fresh, a revoked grant keeps its records), not when the picker returns.
        var fixFresh by rememberSaveable { mutableStateOf(false) }
        val pickFix = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { tree ->
            tree ?: return@rememberLauncherForActivityResult
            when (BucketEngine.fix(host, deviceId, tree, fixFresh)) {
                BucketEngine.FixResult.OK -> Unit
                BucketEngine.FixResult.FAILED -> toast(getString(R.string.bucket_folder_failed))
                BucketEngine.FixResult.OTHER_FOLDER -> toast(getString(R.string.bucket_fix_other_folder))
            }
        }
        val pickFiles = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { uris ->
            if (uris.isNotEmpty()) BucketEngine.add(deviceId, uris.take(MAX_SHARED), path, ::report)
        }
        val pickSource = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { tree ->
            tree ?: return@rememberLauncherForActivityResult
            BucketEngine.addTree(deviceId, tree, path, ::report)
        }
        val pickDestination = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { tree ->
            tree ?: return@rememberLauncherForActivityResult
            BucketEngine.saveCopy(deviceId, selected, tree) { n -> runOnUiThread { toast(resources.getQuantityString(R.plurals.bucket_saved, n, n)) } }
            selected = emptySet()
        }
        val takePhoto = rememberLauncherForActivityResult(ActivityResultContracts.TakePicture()) { ok ->
            // Not `path`: that is the folder the photo goes into.
            val shot = photo ?: return@rememberLauncherForActivityResult
            photo = null
            val file = File(shot)
            if (ok && file.length() > 0) {
                BucketEngine.add(deviceId, listOf(Uri.fromFile(file)), path) { r -> file.delete(); report(r) }
            } else {
                file.delete()
            }
        }

        // Shared in from another app: never added on its own (any app can send this intent, and what is added reaches the
        // computer). Asked first, naming what it is; only then added.
        val shared = pendingUris.value
        val sharedText = pendingText.value
        if (on && (shared.isNotEmpty() || sharedText != null)) {
            DeskDialog(
                onDismissRequest = { pendingUris.value = emptyList(); pendingText.value = null },
                title = if (shared.isNotEmpty()) pluralStringResource(R.plurals.bucket_confirm_add_title, shared.size, shared.size) else stringResource(R.string.bucket_confirm_add_text_title),
                text = { Text(if (shared.isNotEmpty()) stringResource(R.string.bucket_confirm_add_body) else sharedText.orEmpty().take(200)) },
                confirm = DialogAction(stringResource(R.string.bucket_confirm_add)) {
                    val uris = pendingUris.value
                    val text = pendingText.value
                    pendingUris.value = emptyList(); pendingText.value = null
                    if (uris.isNotEmpty()) BucketEngine.add(deviceId, uris, path, ::report)
                    if (text != null) BucketEngine.addText(deviceId, text, path) { ok -> runOnUiThread { toast(getString(if (ok) R.string.bucket_text_added else R.string.bucket_text_failed)) } }
                },
                dismiss = DialogAction(stringResource(R.string.cancel)) { pendingUris.value = emptyList(); pendingText.value = null },
            )
        }

        if (newFolder) {
            var name by rememberSaveable { mutableStateOf("") }
            DeskDialog(
                onDismissRequest = { newFolder = false },
                title = stringResource(R.string.bucket_new_folder),
                text = { DeskTextField(name, { name = it.replace("/", "").take(100) }, Modifier.fillMaxWidth(), label = stringResource(R.string.bucket_new_folder), singleLine = true) },
                confirm = DialogAction(stringResource(R.string.bucket_create), enabled = name.isNotBlank()) {
                    newFolder = false
                    BucketEngine.newFolder(deviceId, path, name) { ok -> if (!ok) runOnUiThread { toast(getString(R.string.bucket_new_folder_failed)) } }
                },
                dismiss = DialogAction(stringResource(R.string.cancel)) { newFolder = false },
            )
        }
        if (confirmRemove) {
            DeskDialog(
                onDismissRequest = { confirmRemove = false },
                title = resources.getQuantityString(R.plurals.bucket_remove_many_title, selected.size, selected.size),
                text = { Text(stringResource(R.string.bucket_remove_body, desk)) },
                confirm = DialogAction(stringResource(R.string.bucket_remove), destructive = true) { confirmRemove = false; BucketEngine.remove(deviceId, selected); selected = emptySet() },
                dismiss = DialogAction(stringResource(R.string.cancel)) { confirmRemove = false },
            )
        }
        if (moving) {
            val targets = BucketLevel.targets(view?.items.orEmpty(), selected)
            DeskDialog(
                onDismissRequest = { moving = false },
                title = stringResource(R.string.bucket_move_to),
                text = {
                    Column {
                        if (targets.isEmpty()) Text(stringResource(R.string.bucket_move_nowhere), style = DeskLinkType.body)
                        targets.forEach { target ->
                            Text(
                                if (target.isEmpty()) stringResource(R.string.bucket_title) else target.replace("/", " › "),
                                style = DeskLinkType.rowTitle,
                                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).clickable(role = Role.Button) {
                                    moving = false
                                    BucketEngine.move(deviceId, selected, target) { moved, refused ->
                                        runOnUiThread { toast(if (refused > 0) resources.getQuantityString(R.plurals.bucket_move_refused, refused, refused) else resources.getQuantityString(R.plurals.bucket_moved, moved, moved)) }
                                    }
                                    selected = emptySet()
                                }.padding(vertical = 12.dp),
                            )
                        }
                    }
                },
                dismiss = DialogAction(stringResource(R.string.cancel)) { moving = false },
            )
        }
        val headerActions: @Composable androidx.compose.foundation.layout.RowScope.() -> Unit = {
            if (on) {
                Box {
                    org.desklink.mobile.ui.compose.components.CircleIconButton(R.drawable.sym_more_vert, stringResource(R.string.bucket_more), { overflow = true })
                    DropdownMenu(expanded = overflow, onDismissRequest = { overflow = false }) {
                        DropdownMenuItem(text = { Text(stringResource(R.string.bucket_sync_now)) }, onClick = { overflow = false; commands.syncNow(deviceId) })
                        DropdownMenuItem(
                            text = { Text(stringResource(if (view?.userPaused == true) R.string.bucket_resume else R.string.bucket_pause)) },
                            onClick = { overflow = false; commands.setPaused(deviceId, view?.userPaused != true) },
                        )
                        DropdownMenuItem(text = { Text(stringResource(R.string.bucket_turn_off)) }, onClick = { overflow = false; commands.turnOff(deviceId) })
                    }
                }
            }
        }
        // In the Files tab the tab supplies the window's bars and the title; here only the Bucket's own controls.
        Column(Modifier.fillMaxSize().then(if (embedded) Modifier else Modifier.screenTopPadding())) {
            if (embedded) {
                EmbeddedBody(
                    view, desk, deviceId, on, below, above, sectionGap, sidePadding, topPadding,
                    onTurnOn = { pickFolder.launch(folderUri()) },
                    onFix = { fresh -> fixFresh = fresh; pickFix.launch(folderUri()) },
                )
                return@Column
            }
            if (selecting) SelectionBar(
                count = selected.size,
                onClose = { selected = emptySet() },
                onAll = { selected = view?.items?.filter { BucketLevel.parent(it.path) == path }?.map { it.path }?.toSet().orEmpty() },
                onShare = { shareMany(view, selected); selected = emptySet() },
                onSave = { pickDestination.launch(null) },
                onMove = { moving = true },
                onRemove = { confirmRemove = true },
            ) else Row(Modifier.fillMaxWidth().padding(horizontal = 12.dp).padding(top = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                org.desklink.mobile.ui.compose.components.CircleIconButton(R.drawable.sym_arrow_back, stringResource(R.string.navigate_up), onBack)
                Spacer(Modifier.weight(1f))
                headerActions()
            }
            // Only inside a folder: at the top it would be an empty 48 dp band under the header.
            if (on && !selecting && path.isNotEmpty()) Breadcrumb(path) { path = it }
            // Off, the invitation is the title.
            // The content tabs' title block: light title, the status as dim meta ("Up to date · Last synced 3 minutes ago · 1.3 MiB").
            if (!embedded && on && !selecting) Column(Modifier.padding(horizontal = 12.dp, vertical = 6.dp)) {
                val name = path.substringAfterLast('/').ifEmpty { stringResource(R.string.bucket_title) }
                org.desklink.mobile.ui.compose.screen.tabs.SerifTitle(name)
                Text(status(view!!, desk), style = DeskLinkType.tabSub, color = t.textDim, modifier = Modifier.padding(top = 6.dp))
            }
            if (!embedded && !on && path.isEmpty()) LargeTitle(stringResource(R.string.bucket_title), subtitle = null)
            view?.summary?.takeIf { on }?.let { Box(Modifier.padding(start = 20.dp, end = 20.dp, bottom = 14.dp)) { SyncHeader(it, view.userPaused, desk) } }
            Box(Modifier.weight(1f)) {
                when {
                    view?.phase == Phase.ASKING -> HeroBody(desk, waiting = true, offered = false, onTurnOn = {}, onDecline = {})
                    !on -> HeroBody(
                        desk,
                        waiting = false,
                        offered = view?.offered == true,
                        onTurnOn = { pickFolder.launch(folderUri()) },
                        onDecline = { BucketEngine.decline(deviceId) },
                    )
                    else -> Content(view!!, desk, deviceId, path, selected, onFix = { fresh -> fixFresh = fresh; pickFix.launch(folderUri()) }, onOpen = { path = it; selected = emptySet() }, onSelect = { p -> selected = if (p in selected) selected - p else selected + p }, onSaveCopy = { p -> selected = setOf(p); pickDestination.launch(null) })
                }
                if (on && !selecting) {
                    Box(Modifier.align(Alignment.BottomEnd).navigationBarsPadding().padding(16.dp)) {
                        org.desklink.mobile.ui.compose.DeskExtendedFab(stringResource(R.string.bucket_add), R.drawable.sym_add, { plusMenu = true })
                        DropdownMenu(expanded = plusMenu, onDismissRequest = { plusMenu = false }) {
                            DropdownMenuItem(
                                text = { Text(stringResource(R.string.bucket_add_files)) },
                                leadingIcon = { Icon(painterResource(R.drawable.sym_upload_file), contentDescription = null) },
                                onClick = { plusMenu = false; pickFiles.launch(arrayOf("*/*")) },
                            )
                            DropdownMenuItem(
                                text = { Text(stringResource(R.string.bucket_add_folder)) },
                                leadingIcon = { Icon(painterResource(R.drawable.sym_folder_zip), contentDescription = null) },
                                onClick = { plusMenu = false; pickSource.launch(null) },
                            )
                            if (BucketLevel.canMakeFolder(path)) DropdownMenuItem(
                                text = { Text(stringResource(R.string.bucket_new_folder)) },
                                leadingIcon = { Icon(painterResource(R.drawable.sym_add), contentDescription = null) },
                                onClick = { plusMenu = false; newFolder = true },
                            )
                            DropdownMenuItem(
                                text = { Text(stringResource(R.string.bucket_add_photo)) },
                                leadingIcon = { Icon(painterResource(R.drawable.sym_image), contentDescription = null) },
                                onClick = {
                                    plusMenu = false
                                    val file = File(File(cacheDir, "bucket-photo").apply { mkdirs() }, "Photo ${System.currentTimeMillis()}.jpg")
                                    photo = file.path
                                    runCatching { takePhoto.launch(FileProvider.getUriForFile(context, "$packageName.fileprovider", file)) }
                                        .onFailure { toast(getString(R.string.bucket_no_camera)) }
                                },
                            )
                            DropdownMenuItem(
                                text = { Text(stringResource(R.string.bucket_add_paste)) },
                                leadingIcon = { Icon(painterResource(R.drawable.sym_content_paste), contentDescription = null) },
                                onClick = { plusMenu = false; paste(deviceId, path) },
                            )
                        }
                    }
                }
            }
        }
    }

    /** Selection mode: the count, Select all, and the bulk actions. */
    @Composable
    private fun SelectionBar(count: Int, onClose: () -> Unit, onAll: () -> Unit, onShare: () -> Unit, onSave: () -> Unit, onMove: () -> Unit, onRemove: () -> Unit) {
        val t = tokens
        var more by remember { mutableStateOf(false) }
        Row(Modifier.fillMaxWidth().height(56.dp).padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            IconButton(onClick = onClose, modifier = Modifier.size(48.dp)) {
                Icon(painterResource(R.drawable.sym_close), contentDescription = stringResource(R.string.bucket_selection_done), tint = t.text)
            }
            Text(
                resources.getQuantityString(R.plurals.bucket_selected, count, count),
                style = DeskLinkType.stateTitle.copy(fontWeight = FontWeight.Medium), modifier = Modifier.weight(1f).semantics { liveRegion = LiveRegionMode.Polite },
            )
            TextButton(onClick = onAll, modifier = Modifier.heightIn(min = 48.dp)) { Text(stringResource(R.string.bucket_select_all)) }
            IconButton(onClick = onRemove, modifier = Modifier.size(48.dp)) {
                Icon(painterResource(R.drawable.sym_delete), contentDescription = stringResource(R.string.bucket_remove), tint = t.text)
            }
            Box {
                IconButton(onClick = { more = true }, modifier = Modifier.size(48.dp)) {
                    Icon(painterResource(R.drawable.sym_more_vert), contentDescription = stringResource(R.string.bucket_more), tint = t.text)
                }
                DropdownMenu(expanded = more, onDismissRequest = { more = false }) {
                    DropdownMenuItem(text = { Text(stringResource(R.string.bucket_move_to)) }, onClick = { more = false; onMove() })
                    DropdownMenuItem(text = { Text(stringResource(R.string.bucket_share)) }, onClick = { more = false; onShare() })
                    DropdownMenuItem(text = { Text(stringResource(R.string.bucket_save_copy)) }, onClick = { more = false; onSave() })
                }
            }
        }
    }

    /** "Bucket › Holidays › 2026": each part opens that level (48 dp tall). */
    @Composable
    private fun Breadcrumb(path: String, onOpen: (String) -> Unit) {
        val t = tokens
        val root = stringResource(R.string.bucket_title)
        val crumbs = BucketLevel.crumbs(path, root)
        Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = 12.dp), verticalAlignment = Alignment.CenterVertically) {
            crumbs.forEachIndexed { i, (label, target) ->
                val last = i == crumbs.lastIndex
                if (i > 0) Text("›", color = t.textFaint, style = DeskLinkType.rowTitle)
                Text(
                    label,
                    fontSize = if (path.isEmpty()) 0.sp else 16.sp,
                    fontWeight = if (last) FontWeight.Medium else FontWeight.Normal,
                    color = if (last) t.text else t.accentText,
                    maxLines = 1,
                    modifier = Modifier.heightIn(min = 48.dp).wrapContentHeight(Alignment.CenterVertically)
                        .clickable(enabled = !last, role = Role.Button, onClickLabel = label) { onOpen(target) }.padding(horizontal = 8.dp),
                )
            }
        }
    }

    /** One clear sentence for what an add did, and what was left out. */
    private fun addMessage(r: BucketEngine.AddResult): String {
        val parts = mutableListOf<String>()
        if (r.added > 0) parts += resources.getQuantityString(R.plurals.bucket_added, r.added, r.added)
        if (r.tooLarge > 0) parts += getString(R.string.bucket_too_large)
        if (r.bucketFull > 0) parts += getString(R.string.bucket_full)
        if (r.overAddLimit > 0) parts += getString(R.string.bucket_over_add_limit, r.overAddLimit)
        if (r.tooDeep > 0) parts += getString(R.string.bucket_too_deep_left_out, r.tooDeep)
        if (r.failed > 0) parts += getString(R.string.bucket_skipped, r.failed)
        if (r.cancelled) parts += getString(R.string.bucket_add_cancelled)
        return parts.joinToString(". ").ifEmpty { getString(R.string.bucket_nothing_added) }
    }

    private fun shareMany(view: BucketView?, paths: Set<String>) {
        val uris = ArrayList(view?.items.orEmpty().filter { !it.dir && it.path in paths }.mapNotNull { it.uri })
        if (uris.isEmpty()) return toast(getString(R.string.bucket_share_files_only))
        val send = Intent(Intent.ACTION_SEND_MULTIPLE).setType("*/*").putParcelableArrayListExtra(Intent.EXTRA_STREAM, uris).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        runCatching { startActivity(Intent.createChooser(send, null)) }
    }

    /** "realme-desk · Last synced 2 min ago · 1.2 GB". */
    @Composable
    private fun status(view: BucketView, desk: String): String {
        val connected = isConnected(view.deviceId)
        val sync = when {
            !connected -> stringResource(R.string.bucket_waiting_for, desk)
            view.phase == Phase.SYNCING || view.phase == Phase.SCANNING -> stringResource(R.string.bucket_syncing)
            view.userPaused -> stringResource(R.string.bucket_paused_by_you)
            view.lastSync != null -> stringResource(R.string.bucket_up_to_date, org.desklink.mobile.helpers.TimeWords.ago(view.lastSync, System.currentTimeMillis(), stringResource(R.string.time_just_now)))
            else -> stringResource(R.string.bucket_with, desk)
        }
        return "$sync · ${org.desklink.mobile.helpers.Sizes.iec(view.bytes)}"
    }

    /** While files move: "Syncing 3 files · 1.1 GB of 2.4 GB · about 4 min left", a thin bar and the speed. */
    @Composable
    private fun SyncHeader(summary: ProgressSummary, userPaused: Boolean, desk: String) {
        val t = tokens
        val line = summaryLine(summary, userPaused, desk)
        Column(
            Modifier.fillMaxWidth().semantics(mergeDescendants = true) { contentDescription = line },
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            Text(line, style = DeskLinkType.meta, color = t.textDim)
            // The speed sits beside the bar, not alone under it.
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                DeskProgressBar(summary.fraction, Modifier.weight(1f))
                if (summary.bytesPerSecond > 0 && !summary.paused) {
                    Text(
                        BucketSyncNotification.words(host).perSecond.format(org.desklink.mobile.helpers.Sizes.iec(summary.bytesPerSecond)),
                        style = DeskLinkType.metaSmall.merge(org.desklink.mobile.ui.compose.DeskLinkType.tabular), color = t.textDim,
                    )
                }
            }
        }
    }

    @Composable
    private fun HeroBody(desk: String, waiting: Boolean, offered: Boolean, onTurnOn: () -> Unit, onDecline: () -> Unit) {
        val t = tokens
        Column(Modifier.fillMaxSize()) {
            Column(Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(horizontal = 16.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
                Text(
                    stringResource(if (offered) R.string.bucket_offered_title else R.string.bucket_turn_on_title, desk),
                    style = DeskLinkType.screenTitle.copy(fontWeight = FontWeight.Medium), modifier = Modifier.padding(top = 8.dp).semantics { heading() },
                )
                Text(stringResource(R.string.bucket_turn_on_body, desk), style = DeskLinkType.rowTitle, color = t.textDim)
                listOf(
                    Triple(R.drawable.sym_add, R.string.bucket_feat_drop_title, R.string.bucket_feat_drop_body),
                    Triple(R.drawable.sym_refresh, R.string.bucket_feat_sync_title, R.string.bucket_feat_sync_body),
                    Triple(R.drawable.sym_warning, R.string.bucket_feat_conflict_title, R.string.bucket_feat_conflict_body),
                ).forEach { (icon, title, body) ->
                    Row(Modifier.semantics(mergeDescendants = true) {}, horizontalArrangement = Arrangement.spacedBy(16.dp)) {
                        Icon(painterResource(icon), contentDescription = null, tint = t.textDim, modifier = Modifier.size(24.dp))
                        Column {
                            Text(stringResource(title), style = DeskLinkType.rowTitle)
                            Text(stringResource(body), style = DeskLinkType.body, color = t.textDim)
                        }
                    }
                }
                Text(stringResource(R.string.bucket_pick_hint), style = DeskLinkType.meta, color = t.textDim)
            }
            Column(Modifier.fillMaxWidth().navigationBarsPadding().padding(16.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                if (waiting) {
                    Text(stringResource(R.string.bucket_asking, desk), style = DeskLinkType.body, color = t.textDim)
                } else {
                    PrimaryButton(stringResource(R.string.bucket_turn_on), onTurnOn, icon = R.drawable.sym_inventory, height = 48.dp, modifier = Modifier.fillMaxWidth())
                    if (offered) DeskTextButton(stringResource(R.string.bucket_not_now), onDecline, Modifier.fillMaxWidth())
                }
            }
        }
    }

    @Composable
    private fun Content(view: BucketView, desk: String, deviceId: String, path: String, selected: Set<String>, onFix: (Boolean) -> Unit, onOpen: (String) -> Unit, onSelect: (String) -> Unit, onSaveCopy: (String) -> Unit) {
        val t = tokens
        val scope = androidx.compose.runtime.rememberCoroutineScope()
        var previewFor by rememberItem(view.items)
        var notYet by rememberItem(view.items)
        var menuFor by rememberItem(view.items)
        var renaming by rememberItem(view.items)
        var removing by rememberItem(view.items)
        var resolving by rememberItem(view.items)
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
        LazyVerticalGrid(
            columns = GridCells.Adaptive(if (LocalDensity.current.fontScale > org.desklink.mobile.ui.compose.TextScale.LARGE) 300.dp else 156.dp),
            contentPadding = PaddingValues(12.dp, 4.dp, 12.dp, 96.dp),
            horizontalArrangement = Arrangement.spacedBy(10.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
            modifier = Modifier.fillMaxSize().widthIn(max = 720.dp),
        ) {
            item(span = { GridItemSpan(maxLineSpan) }) { Banners(view, desk, deviceId, onFix) }
            val tiles = BucketLevel.tiles(view.items, path)
            if (tiles.isEmpty()) {
                item(span = { GridItemSpan(maxLineSpan) }) {
                    Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 48.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        Icon(painterResource(R.drawable.sym_inventory), contentDescription = null, tint = t.hueTint(IconHues.bucket).glyph, modifier = Modifier.size(32.dp))
                        Text(stringResource(R.string.bucket_empty_title), style = DeskLinkType.stateTitle.copy(fontWeight = FontWeight.Medium), textAlign = TextAlign.Center)
                        Text(stringResource(R.string.bucket_empty_body, desk), style = DeskLinkType.body, color = t.textDim, textAlign = TextAlign.Center)
                        Text(stringResource(R.string.bucket_ways_in), style = DeskLinkType.meta, color = t.textDim, textAlign = TextAlign.Center)
                    }
                }
            }
            // Recently used: the three newest files of the top level, once there are enough tiles for a list to need one.
            val recent = if (path.isEmpty() && tiles.size >= 6) tiles.filter { !it.item.dir }.sortedByDescending { it.item.mtime }.take(3) else emptyList()
            if (recent.isNotEmpty()) {
                item(key = "recent-head", span = { GridItemSpan(maxLineSpan) }) {
                    org.desklink.mobile.ui.compose.screen.tabs.MicroLabel(stringResource(R.string.bucket_recent), Modifier.padding(start = 4.dp, top = 8.dp))
                }
                items(recent, key = { "recent/" + it.item.path }) { tile ->
                    Tile(
                        tile, desk, deviceId, selected = tile.item.path in selected, selecting = selected.isNotEmpty(),
                        onMenu = { menuFor = tile.item }, onResolve = { resolving = tile.item },
                        onOpenFile = { tapFile(tile.item, scope, onPreview = { previewFor = it }, onNotYet = { notYet = it }) },
                        onOpenFolder = { onOpen(tile.item.path) }, onToggle = { onSelect(tile.item.path) },
                    )
                }
                item(key = "all-head", span = { GridItemSpan(maxLineSpan) }) {
                    org.desklink.mobile.ui.compose.screen.tabs.MicroLabel(stringResource(R.string.bucket_all), Modifier.padding(start = 4.dp, top = 8.dp))
                }
            }
            items(tiles, key = { it.item.path }) { tile ->
                Tile(
                    tile, desk, deviceId, selected = tile.item.path in selected, selecting = selected.isNotEmpty(),
                    onMenu = { menuFor = tile.item }, onResolve = { resolving = tile.item },
                    onOpenFile = { tapFile(tile.item, scope, onPreview = { previewFor = it }, onNotYet = { notYet = it }) },
                    onOpenFolder = { onOpen(tile.item.path) }, onToggle = { onSelect(tile.item.path) },
                )
            }
            if (view.notSynced.isNotEmpty()) item(span = { GridItemSpan(maxLineSpan) }) { NotSynced(view, deviceId) }
        }
        }
        menuFor?.let { item ->
            ItemMenu(
                item, onDismiss = { menuFor = null }, onRename = { renaming = item }, onRemove = { removing = item },
                onOpen = { tapFile(item, scope, onPreview = { previewFor = it }, onNotYet = { notYet = it }) },
                onOpenWith = { if (item.uri == null) notYet = item else scope.launch { handOver(item, HandOver.CHOOSER) } },
                onShare = { if (item.uri == null) notYet = item else scope.launch { handOver(item, HandOver.SHARE) } },
                onSave = { if (item.uri == null) notYet = item else onSaveCopy(item.path) },
                onSelect = { onSelect(item.path) },
            )
        }
        previewFor?.let { item ->
            val uri = item.uri
            if (uri != null) BucketPreview(
                item.name, uri, BucketOpen.plan(true, BucketOpen.kind(item.name)),
                onClose = { previewFor = null },
                onOpenWith = { previewFor = null; scope.launch { handOver(item, HandOver.CHOOSER) } },
            )
        }
        notYet?.let { item ->
            DeskDialog(
                onDismissRequest = { notYet = null },
                title = stringResource(R.string.bucket_not_yet_title, item.name),
                text = { Text(stringResource(R.string.bucket_not_yet_body, desk)) },
                confirm = DialogAction(stringResource(R.string.bucket_not_yet_retry)) { notYet = null; BucketEngine.retryGaveUp(deviceId); BucketEngine.syncNow(deviceId) },
                dismiss = DialogAction(stringResource(R.string.bucket_not_yet_wait)) { notYet = null },
            )
        }
        renaming?.let { item ->
            var name by rememberSaveable(item.path) { mutableStateOf(item.name) }
            DeskDialog(
                onDismissRequest = { renaming = null },
                title = stringResource(R.string.bucket_rename),
                text = { DeskTextField(name, { name = it.replace("/", "").take(200) }, Modifier.fillMaxWidth(), label = stringResource(R.string.terminal_rename_hint), singleLine = true) },
                confirm = DialogAction(stringResource(R.string.bucket_rename)) {
                    renaming = null
                    BucketEngine.rename(deviceId, item.path, name) { ok -> if (!ok) runOnUiThread { toast(getString(R.string.bucket_rename_failed)) } }
                },
                dismiss = DialogAction(stringResource(R.string.cancel)) { renaming = null },
            )
        }
        removing?.let { item ->
            DeskDialog(
                onDismissRequest = { removing = null },
                title = stringResource(R.string.bucket_remove_title, item.name),
                text = { Text(stringResource(R.string.bucket_remove_body, desk)) },
                confirm = DialogAction(stringResource(R.string.bucket_remove), destructive = true) { removing = null; BucketEngine.remove(deviceId, listOf(item.path)) },
                dismiss = DialogAction(stringResource(R.string.cancel)) { removing = null },
            )
        }
        resolving?.let { item ->
            DeskDialog(
                onDismissRequest = { resolving = null },
                title = stringResource(R.string.bucket_conflict_title),
                text = { ConflictBody(item.name, desk) { how -> resolving = null; commands.resolve(deviceId, item.path, how) } },
                dismiss = DialogAction(stringResource(R.string.cancel)) { resolving = null },
            )
        }
    }

    /** "Changed on both": what happened, "Keep both" as the one filled choice, the two sides as text buttons. */
    @Composable
    private fun ConflictBody(name: String, desk: String, onResolve: (BucketEngine.Resolve) -> Unit = {}) {
        Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Text(stringResource(R.string.bucket_conflict_body, name, desk), style = DeskLinkType.body, modifier = Modifier.padding(bottom = 12.dp))
            PrimaryButton(stringResource(R.string.bucket_keep_both, desk), { onResolve(BucketEngine.Resolve.BOTH) }, Modifier.fillMaxWidth(), height = 48.dp)
            DeskTextButton(stringResource(R.string.bucket_keep_phone, desk), { onResolve(BucketEngine.Resolve.PHONE) }, Modifier.fillMaxWidth())
            DeskTextButton(stringResource(R.string.bucket_keep_desk, desk), { onResolve(BucketEngine.Resolve.DESK) }, Modifier.fillMaxWidth())
        }
    }

    /** The dialog's card on its own, for a screenshot (a real dialog is a window of its own). */
    @Composable
    internal fun ConflictCard(name: String, desk: String) =
        org.desklink.mobile.ui.compose.components.DeskDialogCard(stringResource(R.string.bucket_conflict_title), null, DialogAction(stringResource(R.string.cancel)) {}) { ConflictBody(name, desk) }

    /** Everything that needs a word above the files: adding, the phase's warnings, a full phone or Bucket. Nothing when all is well. */
    @Composable
    private fun Banners(view: BucketView, desk: String, deviceId: String, onFix: (Boolean) -> Unit, modifier: Modifier = Modifier) {
        Column(modifier, verticalArrangement = Arrangement.spacedBy(8.dp)) {
            view.adding?.let { (done, total) ->
                Banner(stringResource(R.string.bucket_adding, done + 1, total), action = stringResource(R.string.cancel), progress = (done.toFloat() / total), onAction = BucketEngine::cancelAdd)
            }
            if (view.phase == Phase.HELD_EMPTY) {
                Banner(stringResource(R.string.bucket_held_empty, desk), action = stringResource(R.string.bucket_held_confirm), warn = true, action2 = stringResource(R.string.bucket_fix), onAction2 = { onFix(BucketFix.startsFresh(Phase.HELD_EMPTY)) }) { BucketEngine.confirmEmpty(deviceId) }
            }
            if (view.phase == Phase.NO_ACCESS) Banner(stringResource(R.string.bucket_no_access, desk), action = stringResource(R.string.bucket_fix), warn = true, onAction = { onFix(BucketFix.startsFresh(Phase.NO_ACCESS)) })
            if (view.phase == Phase.LISTING_FAILED) Banner(stringResource(R.string.bucket_listing_failed), warn = true)
            if (view.phase == Phase.NOT_ON_DESK) Banner(stringResource(R.string.bucket_not_on_desk, desk), warn = true)
            if (view.storageFull) Banner(stringResource(R.string.bucket_storage_full), warn = true)
            if (view.phase == Phase.TOO_MANY) Banner(stringResource(R.string.bucket_too_many), warn = true)
            if (view.bytes > FolderSync.warnAt(view.limit)) {
                Banner(stringResource(if (view.bytes >= view.limit) R.string.bucket_full else R.string.bucket_large, org.desklink.mobile.helpers.Sizes.iec(view.bytes)), warn = view.bytes >= view.limit)
            }
        }
    }

    /** "Not synced (N)" with a reason each, and the retry for files that could not be fetched. */
    @Composable
    private fun NotSynced(view: BucketView, deviceId: String) {
        val t = tokens
        val reasons = view.notSynced.groupBy { it.second }.map { (why, list) ->
            stringResource(skipText(why), list.size) + ": " + list.take(3).joinToString(", ") { it.first.substringAfterLast('/') } + if (list.size > 3) "…" else ""
        }
        Column {
            Text(
                stringResource(R.string.bucket_not_synced, view.notSynced.size) + "\n" + reasons.joinToString("\n"),
                style = DeskLinkType.metaSmall, color = t.textDim, modifier = Modifier.padding(top = 8.dp),
            )
            if (view.notSynced.any { it.second == Skip.COULDNT_FETCH }) {
                DeskTextButton(stringResource(R.string.bucket_retry_fetch), { BucketEngine.retryGaveUp(deviceId) })
            }
        }
    }

    /**
     * The Files tab's whole Bucket part: warnings, the Bucket row, then [below] (the transfers). The row opens the folder browser,
     * its own screen, where adding, selecting, moving and the sync menu live. Items carry their own side padding (see [recentTransfers]).
     */
    @Composable
    private fun EmbeddedBody(
        view: BucketView?,
        desk: String,
        deviceId: String,
        on: Boolean,
        below: (androidx.compose.foundation.lazy.LazyListScope.() -> Unit)?,
        above: (androidx.compose.foundation.lazy.LazyListScope.() -> Unit)?,
        gap: androidx.compose.ui.unit.Dp,
        side: PaddingValues,
        top: androidx.compose.ui.unit.Dp,
        onTurnOn: () -> Unit,
        onFix: (Boolean) -> Unit,
    ) {
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
            val listState = androidx.compose.foundation.lazy.rememberLazyListState()
            org.desklink.mobile.ui.compose.TrackAtmosphere(listState)
            androidx.compose.foundation.lazy.LazyColumn(
                Modifier.fillMaxSize().widthIn(max = 720.dp), state = listState,
                contentPadding = PaddingValues(start = side.calculateStartPadding(androidx.compose.ui.platform.LocalLayoutDirection.current), end = side.calculateEndPadding(androidx.compose.ui.platform.LocalLayoutDirection.current), top = 10.dp + top, bottom = 100.dp + org.desklink.mobile.ui.compose.shell.LocalFloatingBarInset.current),
            ) {
                above?.invoke(this)
                item(key = "bucket") {
                    // At least 20 dp under the header, whatever the page gap (the tablet's is 14).
                    Box(Modifier.padding(top = maxOf(gap - 7.dp, 20.dp))) {
                        if (view != null && on) BucketRow(view, desk, deviceId, onFix)
                        else BucketInvite(desk, waiting = view?.phase == Phase.ASKING, offered = view?.offered == true, onTurnOn, onDecline = { BucketEngine.decline(deviceId) })
                    }
                }
                if (view != null && on && view.notSynced.isNotEmpty()) item(key = "not-synced") { Box(Modifier.padding(top = 8.dp)) { NotSynced(view, deviceId) } }
                below?.invoke(this)
            }
        }
    }

    /** Off: what the Bucket is, and one button (a single folder pick is all Android needs). Flat, on the page. */
    @Composable
    private fun BucketInvite(desk: String, waiting: Boolean, offered: Boolean, onTurnOn: () -> Unit, onDecline: () -> Unit) {
        val t = tokens
        // The same card as the Bucket row once it is on: surface, 16 inside.
        Column(Modifier.fillMaxWidth().background(t.surface, DeskLinkShape.banner).cardEdge(DeskLinkShape.banner).padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                IconTile(R.drawable.sym_inventory, size = 44.dp, radius = 14.dp, container = t.hueTint(IconHues.bucket).tile, content = t.hueTint(IconHues.bucket).glyph)
                Text(
                    stringResource(if (offered) R.string.bucket_offered_title else R.string.bucket_turn_on_title, desk),
                    style = DeskLinkType.stateTitle.copy(fontWeight = FontWeight.Medium), modifier = Modifier.weight(1f).semantics { heading() },
                )
            }
            Text(stringResource(R.string.bucket_hero_body, desk), style = DeskLinkType.body, color = t.textDim)
            if (waiting) {
                Text(stringResource(R.string.bucket_asking, desk), style = DeskLinkType.body, color = t.textDim)
            } else {
                // The button first, the one-time folder note after it as a caption: what to do before how it works. Tonal: Send files is
                // this page's one filled button.
                org.desklink.mobile.ui.compose.DeskTonalButton(stringResource(R.string.bucket_turn_on), onTurnOn, icon = R.drawable.sym_inventory, height = 48.dp, modifier = Modifier.fillMaxWidth())
                if (offered) DeskTextButton(stringResource(R.string.bucket_not_now), onDecline, Modifier.fillMaxWidth())
                Text(stringResource(R.string.bucket_pick_hint), style = DeskLinkType.metaSmall, color = t.textDim)
            }
        }
    }

    /**
     * On: ONE row. "Bucket", then "Up to date . 14 items . same on both" (or what it is doing), a chevron, and under it a strip of
     * the four newest items. The whole row opens the Bucket.
     */
    @Composable
    private fun BucketRow(view: BucketView, desk: String, deviceId: String, onFix: (Boolean) -> Unit) {
        val t = tokens
        val context = LocalContext.current
        val status = bucketStatus(view, isConnected(view.deviceId))
        val files = remember(view.items) { view.items.count { !it.dir } }
        val count = pluralStringResource(R.plurals.files_bucket_items, files, files)
        val line = when (status) {
            BucketStatus.WAITING -> stringResource(R.string.files_bucket_row_other, stringResource(R.string.bucket_waiting_for, desk), count)
            BucketStatus.SYNCING -> stringResource(R.string.files_bucket_row_other, stringResource(R.string.bucket_syncing), count)
            BucketStatus.PAUSED -> stringResource(R.string.files_bucket_row_other, stringResource(R.string.bucket_paused_by_you), count)
            BucketStatus.UP_TO_DATE -> stringResource(R.string.files_bucket_row_in_step, count)
        }
        val dot = when (status) {
            BucketStatus.WAITING -> t.amber
            BucketStatus.SYNCING -> t.accent
            BucketStatus.PAUSED -> t.textFaint
            BucketStatus.UP_TO_DATE -> t.mintText
        }
        val title = stringResource(R.string.bucket_title)
        val summary = view.summary
        val said = if (summary != null) summaryLine(summary, view.userPaused, desk) else line
        val rowCd = stringResource(R.string.files_bucket_row_cd, title, said)
        Column {
            Banners(view, desk, deviceId, onFix, Modifier.padding(bottom = 8.dp))
            // The Bucket card: surface, 16 inside. A 40 dp neutral tile, the name and its state, then what it holds as a bar.
            Column(
                Modifier.fillMaxWidth().pressScale().background(t.surface, DeskLinkShape.banner).cardEdge(DeskLinkShape.banner).clip(DeskLinkShape.banner)
                    .clickable(role = Role.Button, onClickLabel = stringResource(R.string.files_bucket_open)) { startActivity(BucketActivity.intent(context, deviceId)) }
                    .semantics(mergeDescendants = true) { contentDescription = rowCd }
                    .padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    IconTile(R.drawable.sym_inventory, size = 40.dp, radius = 12.dp, container = t.hueTint(IconHues.bucket).tile, content = t.hueTint(IconHues.bucket).glyph)
                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        Text(title, style = DeskLinkType.rowTitle.copy(fontSize = 16.sp, fontWeight = FontWeight.Medium), modifier = Modifier.semantics { heading() })
                        if (summary != null) {
                            SyncHeader(summary, view.userPaused, desk)
                        } else {
                            Row(verticalAlignment = Alignment.Top, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                StatusDot(dot, Modifier.padding(top = 6.dp))
                                Text(line, style = DeskLinkType.tabSub, color = t.textDim)
                            }
                        }
                    }
                    Icon(painterResource(R.drawable.sym_chevron_right), contentDescription = null, tint = t.textFaint, modifier = Modifier.size(16.dp))
                }
                if (summary == null && view.bytes > 0) {
                    DeskProgressBar((view.bytes.toFloat() / view.limit).coerceIn(0.02f, 1f), Modifier.height(6.dp).fillMaxWidth(), track = t.fill)
                    Text(
                        org.desklink.mobile.ui.compose.ltrRun(stringResource(R.string.bucket_used_of, org.desklink.mobile.helpers.Sizes.iec(view.bytes), org.desklink.mobile.helpers.Sizes.iec(view.limit))),
                        style = DeskLinkType.metaSmall, color = t.textDim,
                    )
                }
            }
        }
    }

    /** A word above the files, flat: a tint (coral when it needs you), no outline; its buttons are text buttons (48 dp). */
    @Composable
    private fun Banner(text: String, action: String? = null, warn: Boolean = false, progress: Float? = null, action2: String? = null, onAction2: () -> Unit = {}, onAction: () -> Unit = {}) {
        val t = tokens
        Column(
            Modifier.fillMaxWidth().clip(DeskLinkShape.banner).background(if (warn) t.coralContainer else t.surface2)
                .padding(start = 16.dp, end = 8.dp, top = 8.dp, bottom = if (action == null) 8.dp else 0.dp),
        ) {
            Text(text, style = DeskLinkType.body, modifier = Modifier.padding(vertical = 4.dp).padding(end = 8.dp))
            progress?.let { LinearProgressIndicator({ it }, Modifier.fillMaxWidth().padding(end = 8.dp, top = 4.dp, bottom = 4.dp).height(4.dp), color = t.accent, trackColor = t.fill, drawStopIndicator = {}, gapSize = 0.dp) }
            if (action != null) {
                @OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class)
                androidx.compose.foundation.layout.FlowRow(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(0.dp, Alignment.End)) {
                    action2?.let { DeskTextButton(it, onAction2) }
                    DeskTextButton(action, onAction)
                }
            }
        }
    }

    @OptIn(ExperimentalFoundationApi::class)
    @Composable
    private fun Tile(tile: BucketTile, desk: String, deviceId: String, selected: Boolean, selecting: Boolean, onMenu: () -> Unit, onResolve: () -> Unit, onOpenFile: () -> Unit, onOpenFolder: () -> Unit, onToggle: () -> Unit) {
        val item = tile.item
        val t = tokens
        val context = LocalContext.current
        val sizePx = with(LocalDensity.current) { 180.dp.roundToPx() }
        val size = if (item.dir) resources.getQuantityString(R.plurals.bucket_folder_count, tile.count, tile.count) + " · " + org.desklink.mobile.helpers.Sizes.iec(tile.bytes) else org.desklink.mobile.helpers.Sizes.iec(item.size)
        val origin = if (item.dir) null else when (item.from) {
            Side.DESK -> stringResource(R.string.bucket_from, desk)
            Side.PHONE -> stringResource(R.string.bucket_from_this_phone)
            null -> null
        }
        val state = when (tile.state) {
            BucketItem.State.SYNCED -> stringResource(R.string.bucket_state_synced)
            BucketItem.State.SENDING -> stringResource(R.string.bucket_state_sending, desk)
            BucketItem.State.RECEIVING -> stringResource(R.string.bucket_state_receiving, desk)
            BucketItem.State.WAITING -> stringResource(R.string.bucket_waiting_for, desk)
            BucketItem.State.CONFLICT -> stringResource(R.string.bucket_state_conflict)
        }
        val progressLine = (item.progress ?: tile.progress?.let { Progress(it.done, it.total, it.etaSeconds, it.bytesPerSecond, it.paused) })
            ?.let { BucketProgress.line(it, { b -> org.desklink.mobile.helpers.Sizes.iec(b) }, BucketSyncNotification.words(context)) }
        val description = listOfNotNull(item.name, size, origin, state, progressLine).joinToString(", ")
        val moreLabel = stringResource(R.string.bucket_item_menu, item.name)
        // Flat: the picture and its words sit on the page; only a selection or a conflict draws an outline, round the picture.
        val outlineTarget = if (selected) t.accent else if (tile.state == BucketItem.State.CONFLICT) t.coral else Color.Transparent
        // The ring eases in (and out) with the selection; at once under reduced motion.
        val outline by androidx.compose.animation.animateColorAsState(outlineTarget, androidx.compose.animation.core.tween(if (org.desklink.mobile.ui.compose.components.rememberReducedMotion()) 0 else 180), label = "tile-ring")
        Column(
            Modifier
                .pressScale()
                .clip(RoundedCornerShape(16.dp))
                // A tap opens (or says why it cannot); a long press is the menu, which has Select. While selecting both toggle.
                .combinedClickable(role = Role.Button, onLongClick = if (selecting) onToggle else onMenu, onLongClickLabel = if (selecting) stringResource(R.string.bucket_select) else moreLabel) {
                    when (BucketOpen.tap(selecting, item.dir, tile.state == BucketItem.State.CONFLICT)) {
                        BucketOpen.Tap.TOGGLE -> onToggle()
                        BucketOpen.Tap.OPEN_FOLDER -> onOpenFolder()
                        BucketOpen.Tap.RESOLVE -> onResolve()
                        BucketOpen.Tap.OPEN_FILE -> onOpenFile()
                    }
                }
                .semantics(mergeDescendants = true) {
                    contentDescription = description
                    this.selected = selected
                },
        ) {
            Box(
                Modifier.fillMaxWidth().aspectRatio(4f / 3f).clip(RoundedCornerShape(16.dp)).background(t.fill).border(if (selected || tile.state == BucketItem.State.CONFLICT) 2.dp else 1.dp, if (outline == Color.Transparent) t.hairline else outline, RoundedCornerShape(16.dp)),
                contentAlignment = Alignment.Center,
            ) {
                val kind = previewKind(null, item.name)
                val uri = item.uri
                val context = LocalContext.current
                // A load that never answers (a provider that hangs) ends as "no picture" after 8 s: never an endless shimmer.
                val preview by produceState<FilePreview?>(null, uri, item.mtime, sizePx) {
                    value = if (uri == null || item.dir || !kind.hasPicture) null else {
                        val record = TransferRecord(uri.toString() + item.mtime, deviceId, desk, item.name, item.size, false, item.mtime, uri.toString(), null)
                        kotlinx.coroutines.withTimeoutOrNull(PREVIEW_TIMEOUT_MS) { Thumbnails.load(context, record, sizePx) } ?: FilePreview(loading = false)
                    }
                }
                val wantsLoad = uri != null && !item.dir && kind.hasPicture
                when (tileBody(item.dir, wantsLoad, preview)) {
                    TileBody.FOLDER -> KindTile(R.drawable.sym_folder, null, "")
                    TileBody.SHIMMER -> Box(Modifier.fillMaxSize().shimmer())
                    TileBody.PICTURE -> Image(preview!!.bitmap!!.asImageBitmap(), contentDescription = null, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize())
                    TileBody.KIND -> KindTile(if (preview?.missing == true) R.drawable.sym_broken_image else iconFor(kind), kind, extensionBadge(item.name))
                }
                Badge(tile.state, item.progress ?: tile.progress?.let { Progress(it.done, it.total, it.etaSeconds, it.bytesPerSecond, it.paused) }, Modifier.align(Alignment.TopEnd).padding(6.dp))
                if (selected) {
                    Box(Modifier.align(Alignment.TopStart).padding(6.dp).size(26.dp).background(t.accent, CircleShape), contentAlignment = Alignment.Center) {
                        Icon(painterResource(R.drawable.sym_check_circle), contentDescription = null, tint = t.onAccent, modifier = Modifier.size(18.dp))
                    }
                }
                // 48 dp to touch, a 32 dp disc to see, over the picture's lower corner.
                IconButton(onClick = onMenu, modifier = Modifier.align(Alignment.BottomEnd).size(48.dp)) {
                    Box(Modifier.size(32.dp).background(t.surface.copy(alpha = 0.92f), CircleShape), contentAlignment = Alignment.Center) {
                        Icon(painterResource(R.drawable.sym_more_vert), contentDescription = moreLabel, tint = t.text, modifier = Modifier.size(20.dp))
                    }
                }
            }
            // The caption has the tile's whole width: the menu is on the picture's corner, not beside the name.
            Column(Modifier.fillMaxWidth().padding(start = 4.dp, end = 4.dp, top = 4.dp, bottom = 4.dp)) {
                // The name has up to two lines (a long one is cut in the middle) and the line right under it says one thing, the most urgent.
                // A zero-width space after "-" and "_" lets a long name wrap there, not in the middle of a word; the semantics keep the real name.
                Text(item.name.replace(Regex("([-_])(?=.)"), "$1\u200B"), style = DeskLinkType.body.copy(fontWeight = FontWeight.Medium), maxLines = 2, overflow = TextOverflow.MiddleEllipsis, modifier = Modifier.clearAndSetSemantics { text = AnnotatedString(item.name) })
                val second = when {
                    progressLine != null -> progressLine to t.accentText
                    item.restored -> stringResource(R.string.bucket_restored_note, desk) to t.textDim
                    tile.state == BucketItem.State.WAITING || tile.state == BucketItem.State.CONFLICT ->
                        state to (if (tile.state == BucketItem.State.CONFLICT) t.coralText else t.textDim)
                    else -> listOfNotNull(size, origin).joinToString(" · ") to t.textDim
                }
                Text(second.first, style = DeskLinkType.metaSmall.merge(org.desklink.mobile.ui.compose.DeskLinkType.tabular), color = second.second, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
    }

    /** The kind tile: the glyph in its hue on the neutral glass tile, with the extension badge; a folder takes the Bucket hue. */
    @Composable
    private fun KindTile(@DrawableRes icon: Int, kind: PreviewKind?, badge: String) {
        val t = tokens
        val tint = if (kind == null) t.textDim else kindGlyphTint(kind)
        Box(Modifier.fillMaxSize().background(t.surface2), contentAlignment = Alignment.Center) {
            Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(6.dp)) {
                Icon(painterResource(icon), contentDescription = null, tint = tint, modifier = Modifier.size(40.dp))
                if (badge.isNotEmpty()) Text(badge, style = DeskLinkType.metaSmall.copy(fontWeight = FontWeight.SemiBold), color = t.textDim)
            }
        }
    }

    /** Synced tick, a ring while it moves, a conflict mark; nothing while it waits (the text says so). */
    @Composable
    private fun Badge(state: BucketItem.State, progress: Progress?, modifier: Modifier) {
        val t = tokens
        val background = Modifier.size(26.dp).background(t.surface.copy(alpha = 0.92f), CircleShape)
        when (state) {
            BucketItem.State.SYNCED -> Box(modifier.then(background), contentAlignment = Alignment.Center) {
                Icon(painterResource(R.drawable.sym_check_circle), contentDescription = null, tint = t.mintText, modifier = Modifier.size(18.dp))
            }
            BucketItem.State.SENDING, BucketItem.State.RECEIVING -> Box(modifier.then(background), contentAlignment = Alignment.Center) {
                // Determinate: how much of this file has moved.
                CircularProgressIndicator({ progress?.fraction ?: 0f }, Modifier.size(18.dp), color = if (progress?.paused == true) t.textFaint else t.accent, strokeWidth = 2.5.dp, trackColor = t.fill, gapSize = 0.dp)
            }
            BucketItem.State.CONFLICT -> Box(modifier.then(background), contentAlignment = Alignment.Center) {
                Icon(painterResource(R.drawable.sym_warning), contentDescription = null, tint = t.coralText, modifier = Modifier.size(18.dp))
            }
            BucketItem.State.WAITING -> Unit
        }
    }

    @Composable
    private fun ItemMenu(item: BucketItem, onDismiss: () -> Unit, onRename: () -> Unit, onRemove: () -> Unit, onOpen: () -> Unit = {}, onOpenWith: () -> Unit = {}, onShare: () -> Unit = {}, onSave: () -> Unit = {}, onSelect: () -> Unit = {}) {
        DeskDialog(
            onDismissRequest = onDismiss,
            title = item.name,
            text = {
                Column {
                    // A file always lists its actions: one that is not on this device yet answers with why, instead of being missing.
                    listOfNotNull(
                        Triple(R.string.bucket_open, R.drawable.sym_open_in_new) { onOpen() }.takeIf { !item.dir },
                        Triple(R.string.bucket_open_with, R.drawable.sym_open_in_new) { onOpenWith() }.takeIf { !item.dir },
                        Triple(R.string.bucket_share, R.drawable.sym_share) { onShare() }.takeIf { !item.dir },
                        Triple(R.string.bucket_save_copy, R.drawable.sym_content_paste) { onSave() }.takeIf { !item.dir },
                        Triple(R.string.bucket_select, R.drawable.sym_check_circle) { onSelect() },
                        Triple(R.string.bucket_rename, R.drawable.sym_edit) { onRename() },
                        Triple(R.string.bucket_remove, R.drawable.sym_delete) { onRemove() },
                    ).forEach { (label, icon, action) ->
                        Row(
                            Modifier.fillMaxWidth().heightIn(min = 48.dp).clip(RoundedCornerShape(12.dp))
                                .combinedClickable(role = Role.Button) { onDismiss(); action() }.padding(horizontal = 8.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(14.dp),
                        ) {
                            Icon(painterResource(icon), contentDescription = null, tint = tokens.textDim, modifier = Modifier.size(22.dp))
                            Text(stringResource(label), style = DeskLinkType.rowTitle)
                        }
                    }
                }
            },
            dismiss = DialogAction(stringResource(R.string.cancel)) { onDismiss() },
        )
    }

    private fun mime(name: String) =
        BucketOpen.mime(name, MimeTypeMap.getSingleton().getMimeTypeFromExtension(name.substringAfterLast('.', "").lowercase()))

    enum class HandOver { CHOOSER, SHARE }

    /**
     * A tap on a file, and "Open": a document not on this device yet is said ([onNotYet]); an image, PDF or text opens in the
     * app ([onPreview]); anything else goes to another app through the chooser..
     */
    private fun tapFile(item: BucketItem, scope: kotlinx.coroutines.CoroutineScope, onPreview: (BucketItem) -> Unit, onNotYet: (BucketItem) -> Unit) {
        when (BucketOpen.plan(item.uri != null, BucketOpen.kind(item.name))) {
            BucketOpen.Plan.NOT_SYNCED -> onNotYet(item)
            BucketOpen.Plan.EXTERNAL -> scope.launch { handOver(item, HandOver.CHOOSER) }
            else -> onPreview(item)
        }
    }

    /** A cache copy shared by FileProvider with a read grant (the tree's own uri may not be readable by another app); every failure is a message. */
    private suspend fun handOver(item: BucketItem, how: HandOver) {
        val source = item.uri ?: return
        val staged = withContext(kotlinx.coroutines.Dispatchers.IO) { runCatching { BucketOpen.stage(host, source, item.name) } }.getOrNull()
        if (staged == null) return toast(getString(R.string.bucket_open_failed, item.name))
        val type = mime(item.name)
        val intent = when (how) {
            HandOver.CHOOSER -> BucketOpen.viewIntent(staged, type, item.name, chooser = true)
            HandOver.SHARE -> Intent.createChooser(
                Intent(Intent.ACTION_SEND).setType(type).putExtra(Intent.EXTRA_STREAM, staged).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION).also { it.clipData = ClipData.newRawUri(item.name, staged) },
                item.name,
            ).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION).also { it.clipData = ClipData.newRawUri(item.name, staged) }
        }
        when (runCatching { BucketOpen.start(host, intent) }.getOrNull()) {
            BucketOpen.Started.OK -> Unit
            BucketOpen.Started.NO_APP -> toast(getString(R.string.bucket_no_app_body, item.name))
            null -> toast(getString(R.string.bucket_open_failed, item.name))
        }
    }

    private fun copy(item: BucketItem) {
        val uri = item.uri ?: return
        getSystemService(ClipboardManager::class.java)?.setPrimaryClip(ClipData.newUri(contentResolver, item.name, uri))
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) toast(getString(R.string.snippets_copied))
    }

    /** "Paste": a copied file, or text and links saved as files (F8b). */
    private fun paste(deviceId: String, into: String) {
        val clip = getSystemService(ClipboardManager::class.java)?.primaryClip?.takeIf { it.itemCount > 0 }?.getItemAt(0)
        val uri = clip?.uri
        val text = clip?.coerceToText(host)?.toString()
        when {
            uri != null -> BucketEngine.add(deviceId, listOf(uri), into) { r -> runOnUiThread { toast(addMessage(r)) } }
            !text.isNullOrBlank() -> BucketEngine.addText(deviceId, text, into) { ok -> runOnUiThread { toast(getString(if (ok) R.string.bucket_text_added else R.string.bucket_text_failed)) } }
            else -> toast(getString(R.string.snippets_clipboard_empty))
        }
    }

    private fun toast(text: String) = DeskToast.show(host, text)

    private fun summaryLine(summary: ProgressSummary, userPaused: Boolean, desk: String) = summaryText(host, summary, userPaused, desk)
}

private const val PREVIEW_TIMEOUT_MS = 8_000L

/** What a Bucket tile's picture area shows. */
internal enum class TileBody { FOLDER, SHIMMER, PICTURE, KIND }

/** Shimmer only while a load is genuinely running ([preview] null = not answered yet, and only if one was wanted); no uri, failed, refused or missing = the kind tile. */
internal fun tileBody(dir: Boolean, wantsLoad: Boolean, preview: FilePreview?): TileBody = when {
    dir -> TileBody.FOLDER
    preview?.bitmap != null -> TileBody.PICTURE
    wantsLoad && (preview == null || preview.loading) -> TileBody.SHIMMER
    else -> TileBody.KIND
}

/** The file a pop-up is about, kept by its path: the pop-up stays open over a rotation, and goes when the file does. */
private class PickedItem(private val path: androidx.compose.runtime.MutableState<String?>, private val items: List<BucketItem>) {
    operator fun getValue(owner: Any?, property: kotlin.reflect.KProperty<*>): BucketItem? = path.value?.let { p -> items.find { it.path == p } }
    operator fun setValue(owner: Any?, property: kotlin.reflect.KProperty<*>, item: BucketItem?) { path.value = item?.path }
}

@Composable
private fun rememberItem(items: List<BucketItem>) = PickedItem(rememberSaveable { mutableStateOf(null) }, items)
