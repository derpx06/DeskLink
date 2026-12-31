/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes.att

import android.content.ClipboardManager
import android.content.Context
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.collectAsState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.compose.foundation.gestures.detectTransformGestures
import androidx.compose.foundation.gestures.detectTapGestures
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.desklink.mobile.R
import org.desklink.mobile.helpers.PermissionRecovery
import org.desklink.mobile.plugins.notes.AttLimits
import org.desklink.mobile.ui.compose.DeskIconButton
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.components.DeskDialog
import org.desklink.mobile.ui.compose.components.DialogAction
import org.desklink.mobile.ui.compose.tokens

// ---- pickers ------------------------------------------------------------------------------------------------------

/** Registers the system pickers and hooks them to [env]: photo or video, any file, the camera, a replace, "Save to". */
@Composable
fun rememberAttPickers(env: AttEnv) {
    val context = LocalContext.current
    val res = LocalResources.current
    // Kept across a rotation, or Android ending the app, while the picker or the camera is in front.
    var replacing by rememberSaveable { mutableStateOf<String?>(null) }
    var saving by rememberSaveable { mutableStateOf<String?>(null) }
    var camera by rememberSaveable { mutableStateOf<String?>(null) }
    val media = rememberLauncherForActivityResult(ActivityResultContracts.PickMultipleVisualMedia(AttLimitsUi.PICK_AT_ONCE)) { uris ->
        val r = replacing; replacing = null
        if (uris.isNotEmpty()) env.attach(uris, r)
    }
    val files = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { uris ->
        val r = replacing; replacing = null
        if (uris.isNotEmpty()) env.attach(uris, r)
    }
    val shot = rememberLauncherForActivityResult(ActivityResultContracts.TakePicture()) { ok ->
        val f = camera?.let { java.io.File(it) } ?: return@rememberLauncherForActivityResult
        camera = null
        if (ok) env.attachCameraFile(f) else f.delete()
    }
    val create = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("*/*")) { uri ->
        val h = saving ?: return@rememberLauncherForActivityResult
        saving = null
        if (uri != null) env.scope.launch {
            val ok = withContext(Dispatchers.IO) { AttExternal.save(context, h, uri) }
            env.toast(res.getString(if (ok) R.string.att_saved else R.string.att_err_unreadable))
        }
    }
    fun takePhoto() {
        val f = AttExternal.cameraFile(context)
        camera = f.path
        runCatching { shot.launch(AttExternal.cameraUri(context, f)) }.onFailure { f.delete(); camera = null; env.toast(res.getString(R.string.att_err_no_camera)) }
    }
    // Android refuses the camera app to an app that names the camera permission (the QR scan does) and does not have it.
    val allowCamera = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { ok ->
        PermissionRecovery.onResult(context, ok)
        if (ok) takePhoto()
    }
    env.launch = { what ->
        when (what) {
            "image" -> media.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageAndVideo))
            "file" -> files.launch(arrayOf("*/*"))
            "camera" ->
                if (context.checkSelfPermission(android.Manifest.permission.CAMERA) == android.content.pm.PackageManager.PERMISSION_GRANTED) takePhoto()
                else PermissionRecovery.requestOrExplain(context, arrayOf(android.Manifest.permission.CAMERA)) { allowCamera.launch(it.first()) }
            "paste" -> clipboardImage(context)?.let { env.attach(listOf(it)) }
        }
    }
    env.replace = { h ->
        replacing = h
        files.launch(arrayOf("*/*"))
    }
    env.save = { h ->
        saving = h
        val e = env.meta.att[h]
        create.launch((e?.get("n") as? String) ?: "attachment")
    }
}

/** The image on the clipboard, if any. */
fun clipboardImage(context: Context): Uri? {
    val cm = context.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager ?: return null
    val clip = cm.primaryClip ?: return null
    if (clip.itemCount == 0 || cm.primaryClipDescription?.hasMimeType("image/*") != true) return null
    return clip.getItemAt(0).uri
}

/** The attach menu the toolbar's button opens. */
@Composable
fun AttachMenu(env: AttEnv) {
    val context = LocalContext.current
    DropdownMenu(expanded = env.menu, onDismissRequest = { env.menu = false }) {
        DropdownMenuItem(
            text = { Text(stringResource(R.string.att_menu_photo)) },
            leadingIcon = { Icon(painterResource(R.drawable.sym_image), null) },
            onClick = { env.menu = false; env.launch("image") },
        )
        DropdownMenuItem(
            text = { Text(stringResource(R.string.att_menu_file)) },
            leadingIcon = { Icon(painterResource(R.drawable.sym_upload_file), null) },
            onClick = { env.menu = false; env.launch("file") },
        )
        DropdownMenuItem(
            text = { Text(stringResource(R.string.att_menu_camera)) },
            leadingIcon = { Icon(painterResource(R.drawable.ic_stroke_camera), null) },
            onClick = { env.menu = false; env.launch("camera") },
        )
        if (clipboardImage(context) != null) DropdownMenuItem(
            text = { Text(stringResource(R.string.att_menu_paste)) },
            leadingIcon = { Icon(painterResource(R.drawable.sym_content_paste), null) },
            onClick = { env.menu = false; env.launch("paste") },
        )
        DropdownMenuItem(
            text = { Text(stringResource(R.string.att_gallery_title, AttManifest.live(env.meta).size)) },
            leadingIcon = { Icon(painterResource(R.drawable.sym_folder), null) },
            onClick = { env.menu = false; env.gallery = true },
        )
    }
}

// ---- state helpers ------------------------------------------------------------------------------------------------

/** Whether the blob of [hash] is on this phone (re-checked as transfers finish). */
@Composable
private fun rememberHave(hash: String): Boolean {
    val context = LocalContext.current
    val items by AttStatus.items.collectAsState()
    val have by produceState(false, hash, items.containsKey(hash)) { value = withContext(Dispatchers.IO) { Attachments.store(context).has(hash) } }
    return have
}

@Composable
private fun stateLabel(p: AttProgress?): String? = when (p?.state) {
    AttProgress.State.FAILED -> stringResource(R.string.att_state_failed)
    AttProgress.State.RECEIVING -> stringResource(R.string.att_state_receiving, if (p.total > 0) (p.done * 100 / p.total).toInt().coerceIn(0, 100) else 0)
    AttProgress.State.WAITING -> stringResource(R.string.att_state_waiting)
    null -> null
}

// ---- the card in the note ------------------------------------------------------------------------------------------

/** One attachment line of the body, drawn as a card: image, video, voice, or a file chip. A long press opens its menu. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun AttachmentRow(env: AttEnv, ref: AttRef, readOnly: Boolean, modifier: Modifier = Modifier, extraActions: List<CustomAccessibilityAction> = emptyList()) {
    val t = tokens
    val context = LocalContext.current
    val res = LocalResources.current
    val entry = AttManifest.live(env.meta)[ref.hash]
    if (entry == null) {
        Row(modifier.fillMaxWidth().heightIn(min = 48.dp).padding(vertical = 4.dp).background(t.surface2, RoundedCornerShape(12.dp)).padding(horizontal = 12.dp), verticalAlignment = Alignment.CenterVertically) {
            Icon(painterResource(R.drawable.sym_broken_image), null, tint = t.textFaint, modifier = Modifier.size(20.dp))
            Spacer(Modifier.width(10.dp))
            Text(stringResource(R.string.att_unavailable), style = DeskLinkType.meta, color = t.textFaint)
        }
        return
    }
    val mime = entry["m"] as? String ?: ""
    val kind = AttLimits.kind(mime)
    val size = (entry["s"] as? Long) ?: 0L
    val duration = (entry["d"] as? Long)
    val name = attNameOr(ref, entry)
    val have = rememberHave(ref.hash)
    val items by AttStatus.items.collectAsState()
    val progress = items[ref.hash]
    var menu by remember { mutableStateOf(false) }
    val sizeText = org.desklink.mobile.helpers.Sizes.iec(size)
    val description = when (kind) {
        AttLimits.Kind.IMAGE -> stringResource(R.string.att_cd_image, name)
        AttLimits.Kind.VIDEO -> stringResource(R.string.att_cd_video, name, duration?.let { AttMessages.duration(it) } ?: sizeText)
        AttLimits.Kind.AUDIO -> stringResource(R.string.att_cd_audio, name, duration?.let { AttMessages.duration(it) } ?: sizeText)
        else -> stringResource(R.string.att_cd_file, name, sizeText)
    }
    val open: () -> Unit = {
        when {
            !have -> if (progress?.state == AttProgress.State.FAILED) AttHub.retry()
            kind == AttLimits.Kind.IMAGE -> env.viewing = ref.hash
            else -> if (!AttExternal.open(context, ref.hash, entry["n"] as? String ?: name, mime)) env.toast(res.getString(R.string.att_no_app))
        }
    }
    val actions = buildList {
        add(CustomAccessibilityAction(res.getString(R.string.att_open)) { open(); true })
        add(CustomAccessibilityAction(res.getString(R.string.att_share)) { AttExternal.share(context, ref.hash, entry["n"] as? String ?: name, mime); true })
        if (!readOnly) add(CustomAccessibilityAction(res.getString(R.string.att_remove)) { env.remove(ref.hash); true })
        addAll(extraActions)
    }
    Box(modifier.fillMaxWidth().padding(vertical = 4.dp)) {
        Column(
            Modifier.fillMaxWidth()
                .semantics(mergeDescendants = true) { contentDescription = description; role = Role.Button; customActions = actions }
                .combinedClickable(onClick = open, onLongClick = { menu = true }),
        ) {
            when (kind) {
                AttLimits.Kind.IMAGE, AttLimits.Kind.VIDEO -> MediaCard(ref.hash, mime, have, kind == AttLimits.Kind.VIDEO, duration, progress)
                AttLimits.Kind.AUDIO -> AudioChip(ref.hash, name, sizeText, duration, have, progress)
                else -> FileChip(name, sizeText, mime, have, progress)
            }
            if (kind == AttLimits.Kind.IMAGE || kind == AttLimits.Kind.VIDEO) {
                Text(name, style = DeskLinkType.metaSmall, color = t.textDim, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(start = 4.dp, top = 4.dp))
            }
        }
        DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
            DropdownMenuItem(text = { Text(stringResource(R.string.att_open)) }, onClick = { menu = false; open() })
            DropdownMenuItem(text = { Text(stringResource(R.string.att_share)) }, onClick = { menu = false; if (!AttExternal.share(context, ref.hash, entry["n"] as? String ?: name, mime)) env.toast(res.getString(R.string.att_no_app)) })
            DropdownMenuItem(text = { Text(stringResource(R.string.att_save)) }, onClick = { menu = false; env.save(ref.hash) })
            if (!readOnly) {
                DropdownMenuItem(text = { Text(stringResource(R.string.att_rename)) }, onClick = { menu = false; env.renameTarget = ref.hash to name })
                DropdownMenuItem(text = { Text(stringResource(R.string.att_replace)) }, onClick = { menu = false; env.replace(ref.hash) })
                DropdownMenuItem(text = { Text(stringResource(R.string.att_remove)) }, onClick = { menu = false; env.remove(ref.hash) })
            }
        }
    }
}

private const val CARD_PX = 900
private const val VIEW_PX = 2048

@Composable
private fun MediaCard(hash: String, mime: String, have: Boolean, video: Boolean, duration: Long?, progress: AttProgress?) {
    val t = tokens
    val context = LocalContext.current
    var bmp by remember(hash, have) { mutableStateOf(AttThumbs.cached(hash, CARD_PX)) }
    LaunchedEffect(hash, have) { if (have && bmp == null) bmp = AttThumbs.load(context, hash, mime, CARD_PX) }
    val shape = RoundedCornerShape(14.dp)
    val b = bmp
    Box(
        Modifier.fillMaxWidth().widthIn(max = 480.dp).clip(shape).background(t.surface2).then(
            if (b != null) Modifier.aspectRatio((b.width.toFloat() / b.height).coerceIn(0.6f, 2.2f)) else Modifier.heightIn(min = 140.dp),
        ),
        contentAlignment = Alignment.Center,
    ) {
        if (b != null) {
            Image(b, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
        } else if (!(video && have)) { // the play button is drawn there
            Icon(painterResource(if (video) R.drawable.sym_movie else if (have) R.drawable.sym_broken_image else R.drawable.sym_image), null, tint = t.textFaint, modifier = Modifier.size(36.dp))
        }
        if (video && have) {
            Box(Modifier.size(52.dp).clip(CircleShape).background(t.scrim), contentAlignment = Alignment.Center) {
                Icon(painterResource(R.drawable.sym_play_arrow), null, tint = t.terminalFg, modifier = Modifier.size(32.dp))
            }
        }
        if (video && duration != null) {
            Text(
                AttMessages.duration(duration), style = DeskLinkType.metaSmall, color = t.terminalFg,
                modifier = Modifier.align(Alignment.BottomEnd).padding(8.dp).background(t.scrim, RoundedCornerShape(8.dp)).padding(horizontal = 6.dp, vertical = 2.dp),
            )
        }
        if (!have) StateBadge(progress, Modifier.align(Alignment.BottomStart).padding(8.dp))
    }
}

@Composable
private fun StateBadge(progress: AttProgress?, modifier: Modifier = Modifier) {
    val t = tokens
    val label = stateLabel(progress) ?: stringResource(R.string.att_state_waiting)
    val failed = progress?.state == AttProgress.State.FAILED
    Row(modifier.background(if (failed) t.coralContainer else t.accentContainer, RoundedCornerShape(10.dp)).padding(horizontal = 8.dp, vertical = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        Icon(painterResource(if (failed) R.drawable.sym_warning else R.drawable.sym_refresh), null, tint = if (failed) t.coralText else t.onAccentContainer, modifier = Modifier.size(14.dp))
        Spacer(Modifier.width(6.dp))
        Text(label, style = DeskLinkType.metaSmall, color = if (failed) t.coralText else t.onAccentContainer)
        if (failed) Text(" · " + stringResource(R.string.att_retry), style = DeskLinkType.chip, color = t.coralText)
    }
}

@Composable
private fun FileChip(name: String, size: String, mime: String, have: Boolean, progress: AttProgress?) {
    val t = tokens
    val icon = when {
        mime == "application/pdf" || mime.startsWith("text/") -> R.drawable.sym_description
        mime.contains("zip") || mime.contains("compressed") || mime.contains("tar") -> R.drawable.sym_folder_zip
        else -> R.drawable.sym_upload_file
    }
    Row(Modifier.fillMaxWidth().heightIn(min = 56.dp).background(t.surface2, RoundedCornerShape(14.dp)).padding(horizontal = 12.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.size(40.dp).clip(RoundedCornerShape(10.dp)).background(t.accentContainer), contentAlignment = Alignment.Center) {
            Icon(painterResource(icon), null, tint = t.onAccentContainer, modifier = Modifier.size(22.dp))
        }
        Spacer(Modifier.width(12.dp))
        Column(Modifier.weight(1f)) {
            Text(name, style = DeskLinkType.rowTitle, color = t.text, maxLines = 2, overflow = TextOverflow.Ellipsis)
            Text(if (have) size else stateLabel(progress) ?: stringResource(R.string.att_state_waiting), style = DeskLinkType.metaSmall, color = if (progress?.state == AttProgress.State.FAILED) t.coralText else t.textDim)
        }
    }
}

/** A voice note or audio file with a small player (the blob decrypts through a media data source, nothing is written out). */
@Composable
private fun AudioChip(hash: String, name: String, size: String, duration: Long?, have: Boolean, progress: AttProgress?) {
    val t = tokens
    val context = LocalContext.current
    var playing by remember { mutableStateOf(false) }
    var player by remember { mutableStateOf<android.media.MediaPlayer?>(null) }
    DisposableEffect(hash) { onDispose { runCatching { player?.release() }; player = null } }
    // Being opened: a second tap on a player that is not ready put it in its error state for good.
    var opening by remember { mutableStateOf(false) }
    fun failed(m: android.media.MediaPlayer) {
        m.release()
        if (player === m) player = null
        playing = false; opening = false
        org.desklink.mobile.ui.compose.components.DeskToast.show(context, R.string.att_err_unreadable)
    }
    fun toggle() {
        if (opening) return
        val p = player
        if (p != null) {
            if (playing) { p.pause(); playing = false } else { p.start(); playing = true }
            return
        }
        val m = android.media.MediaPlayer()
        player = m
        opening = true
        m.setOnCompletionListener { playing = false; it.seekTo(0) }
        m.setOnPreparedListener { opening = false; it.start(); playing = true }
        m.setOnErrorListener { it, _, _ -> failed(it); true }
        runCatching {
            m.setDataSource(BlobDataSource(Attachments.store(context), hash))
            m.prepareAsync()
        }.onFailure { failed(m) }
    }
    Row(Modifier.fillMaxWidth().heightIn(min = 56.dp).background(t.surface2, RoundedCornerShape(14.dp)).padding(horizontal = 4.dp, vertical = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        DeskIconButton(
            if (playing) R.drawable.sym_pause else R.drawable.sym_play_arrow,
            stringResource(if (playing) R.string.att_pause else R.string.att_play),
            onClick = { if (have) toggle() },
            enabled = have, tint = t.accentText,
        )
        Column(Modifier.weight(1f).padding(end = 8.dp)) {
            Text(name, style = DeskLinkType.rowTitle, color = t.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(if (have) (duration?.let { AttMessages.duration(it) } ?: size) else stateLabel(progress) ?: stringResource(R.string.att_state_waiting), style = DeskLinkType.metaSmall, color = t.textDim)
        }
    }
}

// ---- the sync line --------------------------------------------------------------------------------------------------

/** "Syncing 2 of 3 files", "N files are waiting for a computer", or "N files couldn't sync · Retry"; nothing when every file is here. */
@Composable
fun AttSyncLine(env: AttEnv, modifier: Modifier = Modifier) {
    val t = tokens
    val context = LocalContext.current
    val items by AttStatus.items.collectAsState()
    val live = AttManifest.live(env.meta).keys.toList()
    val have by produceState(live.size, live, items) { value = withContext(Dispatchers.IO) { live.count { Attachments.store(context).has(it) } } }
    val missing = live.size - have
    if (live.isEmpty() || missing <= 0) return
    val failed = live.count { items[it]?.state == AttProgress.State.FAILED }
    val connected = AttHub.connected()
    val text = when {
        failed > 0 -> pluralStringResource(R.plurals.att_sync_failed, failed, failed)
        connected -> stringResource(R.string.att_sync_progress, have, live.size)
        else -> pluralStringResource(R.plurals.att_sync_waiting, missing, missing)
    }
    Row(modifier.fillMaxWidth().heightIn(min = 48.dp).semantics(mergeDescendants = true) { }, verticalAlignment = Alignment.CenterVertically) {
        Icon(painterResource(if (failed > 0) R.drawable.sym_warning else R.drawable.sym_refresh), null, tint = if (failed > 0) t.coralText else t.textDim, modifier = Modifier.size(16.dp))
        Spacer(Modifier.width(6.dp))
        Text(text, style = DeskLinkType.metaSmall, color = if (failed > 0) t.coralText else t.textDim, modifier = Modifier.weight(1f, fill = false))
        if (failed > 0) {
            Box(Modifier.heightIn(min = 48.dp).combinedClickable(role = Role.Button, onClick = { AttHub.retry() }).padding(horizontal = 12.dp), contentAlignment = Alignment.Center) {
                Text(stringResource(R.string.att_retry), style = DeskLinkType.chip, color = t.accentText)
            }
        }
    }
}

// ---- viewer, gallery, rename ------------------------------------------------------------------------------------------

/** Full screen picture with pinch and double-tap zoom; share, save and delete are in its bar. */
@Composable
fun AttViewer(env: AttEnv, hash: String, readOnly: Boolean) {
    val t = tokens
    val context = LocalContext.current
    val res = LocalResources.current
    val entry = env.meta.att[hash] ?: return
    val mime = entry["m"] as? String ?: ""
    val name = entry["n"] as? String ?: ""
    var bmp by remember(hash) { mutableStateOf(AttThumbs.cached(hash, VIEW_PX)) }
    LaunchedEffect(hash) { if (bmp == null) bmp = AttThumbs.load(context, hash, mime, VIEW_PX) }
    var scale by remember { mutableFloatStateOf(1f) }
    var ox by remember { mutableFloatStateOf(0f) }
    var oy by remember { mutableFloatStateOf(0f) }
    Dialog(onDismissRequest = { env.viewing = null }, properties = DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false)) {
        Box(Modifier.fillMaxSize().background(t.terminalBg)) {
            bmp?.let { b ->
                Image(
                    b, stringResource(R.string.att_cd_image, name),
                    Modifier.fillMaxSize()
                        .pointerInput(Unit) {
                            detectTransformGestures { _, pan, zoom, _ ->
                                scale = (scale * zoom).coerceIn(1f, 6f)
                                if (scale == 1f) { ox = 0f; oy = 0f } else { ox += pan.x; oy += pan.y }
                            }
                        }
                        .pointerInput(Unit) { detectTapGestures(onDoubleTap = { if (scale > 1f) { scale = 1f; ox = 0f; oy = 0f } else scale = 2.5f }) }
                        .graphicsLayer { scaleX = scale; scaleY = scale; translationX = ox; translationY = oy },
                    contentScale = ContentScale.Fit,
                )
            }
            Row(Modifier.align(Alignment.TopCenter).fillMaxWidth().padding(8.dp), verticalAlignment = Alignment.CenterVertically) {
                DeskIconButton(R.drawable.sym_close, stringResource(R.string.att_close), onClick = { env.viewing = null }, tint = t.terminalFg)
                Spacer(Modifier.weight(1f))
                DeskIconButton(R.drawable.sym_share, stringResource(R.string.att_share), onClick = { if (!AttExternal.share(context, hash, name, mime)) env.toast(res.getString(R.string.att_no_app)) }, tint = t.terminalFg)
                DeskIconButton(R.drawable.sym_download, stringResource(R.string.att_save), onClick = { env.save(hash) }, tint = t.terminalFg)
                if (!readOnly) DeskIconButton(R.drawable.sym_delete, stringResource(R.string.att_remove), onClick = { env.viewing = null; env.remove(hash) }, tint = t.terminalFg)
            }
        }
    }
}

/** Every attachment of the note, as a list of cards, with "Free up space" when blobs nothing references are kept. */
@Composable
fun AttGallery(env: AttEnv, readOnly: Boolean) {
    val t = tokens
    val context = LocalContext.current
    val res = LocalResources.current
    val live = AttManifest.live(env.meta).toList()
    var freeable by remember { mutableStateOf(0L) }
    LaunchedEffect(live.size) { freeable = withContext(Dispatchers.IO) { Attachments.freeable(context) } }
    Dialog(onDismissRequest = { env.gallery = false }, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Column(Modifier.fillMaxSize().background(t.bg).padding(top = 8.dp)) {
            Row(Modifier.fillMaxWidth().padding(horizontal = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                DeskIconButton(R.drawable.sym_close, stringResource(R.string.att_close), onClick = { env.gallery = false })
                Text(stringResource(R.string.att_gallery_title, live.size), style = DeskLinkType.rowTitle, color = t.text, modifier = Modifier.weight(1f).padding(horizontal = 8.dp))
            }
            if (live.isEmpty()) Text(stringResource(R.string.att_gallery_empty), style = DeskLinkType.meta, color = t.textDim, modifier = Modifier.padding(16.dp))
            LazyColumn(Modifier.weight(1f).fillMaxWidth(), contentPadding = androidx.compose.foundation.layout.PaddingValues(horizontal = 16.dp, vertical = 8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                items(live, key = { it.first }) { (hash, entry) ->
                    AttachmentRow(env, AttRef.forEntry(hash, entry), readOnly)
                }
            }
            if (freeable > 0) {
                Box(Modifier.fillMaxWidth().heightIn(min = 48.dp).combinedClickable(role = Role.Button, onClick = {
                    env.scope.launch {
                        val n = withContext(Dispatchers.IO) { Attachments.sweep(context, immediate = true); freeable }
                        env.toast(res.getString(R.string.att_freed, org.desklink.mobile.helpers.Sizes.iec(n)))
                        freeable = 0
                    }
                }), contentAlignment = Alignment.Center) {
                    Text(stringResource(R.string.att_free_space, org.desklink.mobile.helpers.Sizes.iec(freeable)), style = DeskLinkType.chip, color = t.accentText)
                }
            }
        }
    }
}

/** The rename dialog (a long press, Rename): only the reference text changes; the original name stays in the manifest. */
@Composable
fun AttRenameDialog(env: AttEnv) {
    val target = env.renameTarget ?: return
    val t = tokens
    val text = target.second
    DeskDialog(
        onDismissRequest = { env.renameTarget = null },
        title = stringResource(R.string.att_rename_title),
        confirm = DialogAction(stringResource(R.string.att_ok), enabled = text.isNotBlank()) { env.rename(target.first, text); env.renameTarget = null },
        dismiss = DialogAction(stringResource(R.string.att_cancel)) { env.renameTarget = null },
    ) {
        val hint = stringResource(R.string.att_rename_hint)
        BasicTextField(
            value = text, onValueChange = { env.renameTarget = target.first to it.replace("\n", "").take(80) }, singleLine = true,
            textStyle = DeskLinkType.body.copy(color = t.text), cursorBrush = SolidColor(t.accent),
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).background(t.surface2, RoundedCornerShape(12.dp)).padding(12.dp).semantics { contentDescription = hint },
        )
    }
}
