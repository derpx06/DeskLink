/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.ui.compose.screen.pairing

import org.desklink.mobile.ui.compose.screenTopPadding
import org.desklink.mobile.ui.compose.components.DeskToast
import androidx.annotation.DrawableRes
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.ui.draw.clip
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.viewinterop.AndroidView
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import com.google.zxing.BarcodeFormat
import com.journeyapps.barcodescanner.BarcodeView
import com.journeyapps.barcodescanner.DefaultDecoderFactory
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.components.safeContentHorizontal
import org.desklink.mobile.ui.compose.DarkTokens
import org.desklink.mobile.ui.compose.DeskLinkFixed
import org.desklink.mobile.ui.compose.components.glass
import org.desklink.mobile.ui.compose.MonoFamily
import org.desklink.mobile.ui.compose.components.DarkSystemBars
import org.desklink.mobile.ui.compose.components.LaptopGlyph
import org.desklink.mobile.ui.compose.DeskLinkShape
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.DeskTextButton
import org.desklink.mobile.ui.compose.PrimaryButton
import org.desklink.mobile.ui.compose.SecondaryButton
import org.desklink.mobile.ui.compose.components.DeskBottomSheet
import org.desklink.mobile.ui.compose.components.StepRow
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.saveable.rememberSaveable
import org.desklink.mobile.ui.compose.tokens

/** Where to get DeskLink for the computer. */
const val DESKTOP_APP_URL = "https://github.com/derpx06/DeskLink/releases"

// ---- welcome ----------------------------------------------------------------------------------------

/**
 * Before any computer is paired: the drawn computer-and-phone scene, the headline and one line, the three steps to the QR code, one
 * primary button, and the install and guide links as quiet text under it. A wide window puts the scene beside the words; a tall one
 * stacks them and the scene takes the space the words leave. What does not fit scrolls (large text, short screens).
 */
@Composable
fun WelcomeScreen(onPair: () -> Unit, onSettings: () -> Unit, onGuide: () -> Unit = {}, onShowCode: (() -> Unit)? = null) {
    val t = tokens
    var installSheet by rememberSaveable { mutableStateOf(false) }
    Box(Modifier.fillMaxSize().background(t.bg).safeContentHorizontal(), contentAlignment = Alignment.TopCenter) {
    org.desklink.mobile.ui.compose.Atmosphere()
    BoxWithConstraints(Modifier.fillMaxSize()) {
    val wide = maxWidth >= 600.dp
    val short = maxHeight < 480.dp
    Column(Modifier.widthIn(max = 1040.dp).fillMaxSize().screenTopPadding().navigationBarsPadding()) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 12.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(stringResource(R.string.app_name).uppercase(), style = DeskLinkType.meta.copy(fontFamily = MonoFamily, letterSpacing = 1.4.sp), color = t.textDim, modifier = Modifier.padding(start = 12.dp))
            Spacer(Modifier.weight(1f))
            // Name, appearance and network options before any computer is paired.
            IconButton(onClick = onSettings, modifier = Modifier.size(48.dp)) {
                Icon(painterResource(R.drawable.sym_settings), contentDescription = stringResource(R.string.settings), tint = t.textDim)
            }
        }
        Box(Modifier.weight(1f).fillMaxWidth()) {
            val words: @Composable (Modifier) -> Unit = { m ->
                Column(m.padding(horizontal = 8.dp)) {
                    // Two lines: the second in italic and the accent, as the mockup has it.
                    val lines = stringResource(R.string.welcome_title).split("\n")
                    org.desklink.mobile.ui.compose.screen.onboarding.SerifHeadline(lines.first() + "\n", lines.drop(1).joinToString("\n"), size = 46.sp)
                    Text(stringResource(R.string.welcome_body), style = DeskLinkType.lede, color = t.textDim, modifier = Modifier.padding(top = 8.dp))
                    // Where the code is: the step people get stuck on. Numbered lines under one heading.
                    Column(Modifier.fillMaxWidth().padding(top = 24.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                        Text(stringResource(R.string.welcome_qr_title), style = DeskLinkType.section, color = t.accentText, modifier = Modifier.semantics { heading() })
                        listOf(R.string.welcome_qr_1, R.string.welcome_qr_2, R.string.welcome_qr_3).forEachIndexed { i, text -> StepRow(i + 1, stringResource(text)) }
                    }
                }
            }
            if (wide) {
                Row(Modifier.fillMaxSize().padding(horizontal = 16.dp), horizontalArrangement = Arrangement.spacedBy(32.dp), verticalAlignment = Alignment.CenterVertically) {
                    WelcomeArt(Modifier.weight(1f).fillMaxWidth().heightIn(max = 460.dp).fillMaxHeight(0.9f))
                    // A phone turned sideways has no room for everything: the words scroll and "Pair with a computer" stays on screen under them.
                    val actions: @Composable (Boolean) -> Unit = { primary -> WelcomeActions(onPair, onGuide, { installSheet = true }, onShowCode, Modifier.padding(start = 8.dp, end = 8.dp, top = 24.dp, bottom = 16.dp), primary) }
                    Column(Modifier.weight(1f)) {
                        Column(Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState())) {
                            words(Modifier)
                            actions(!short)
                        }
                        if (short) PrimaryButton(stringResource(R.string.welcome_pair), onPair, Modifier.fillMaxWidth().padding(horizontal = 8.dp, vertical = 8.dp), icon = R.drawable.sym_qr_code_scanner)
                    }
                }
            } else {
                // The words are measured first and scroll if a large font needs it; the picture gets what they leave, and none of
                // their room. (A weight inside the scrolling column gave it no height and it drew over the headline.)
                Column(Modifier.fillMaxSize().padding(horizontal = 16.dp)) {
                    WelcomeArt(Modifier.weight(1f).fillMaxWidth().padding(vertical = 4.dp))
                    words(Modifier.verticalScroll(rememberScrollState()).padding(top = 20.dp, bottom = 12.dp))
                }
            }
        }
        if (!wide) WelcomeActions(onPair, onGuide, { installSheet = true }, onShowCode, Modifier.padding(horizontal = 24.dp, vertical = 8.dp))
    }
    }
    }
    if (installSheet) DeskBottomSheet(onDismiss = { installSheet = false }) { InstallLinkContent() }
}

/** The one primary button, then two quiet text links; never a second filled button. */
@Composable
private fun WelcomeActions(onPair: () -> Unit, onGuide: () -> Unit, onInstall: () -> Unit, onShowCode: (() -> Unit)?, modifier: Modifier = Modifier, primary: Boolean = true) {
    Column(modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
        if (primary) PrimaryButton(stringResource(R.string.welcome_pair), onPair, Modifier.fillMaxWidth(), icon = R.drawable.sym_qr_code_scanner)
        if (onShowCode != null) SecondaryButton(stringResource(R.string.welcome_show_code), onShowCode, Modifier.fillMaxWidth().padding(top = 8.dp), tonal = true)
        @OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class)
        androidx.compose.foundation.layout.FlowRow(Modifier.padding(top = 4.dp), horizontalArrangement = Arrangement.spacedBy(4.dp, Alignment.CenterHorizontally), itemVerticalAlignment = Alignment.CenterVertically) {
            DeskTextButton(stringResource(R.string.welcome_send_install_link), onInstall)
            DeskTextButton(stringResource(R.string.guide_open), onGuide, icon = R.drawable.sym_info)
        }
    }
}

/** Where to get DeskLink for the computer, with the two ways to hand the address over. */
@Composable
internal fun InstallLinkContent() {
    val t = tokens
    val context = androidx.compose.ui.platform.LocalContext.current
    val installMessage = stringResource(R.string.welcome_install_message, DESKTOP_APP_URL)
    Column(Modifier.fillMaxWidth().navigationBarsPadding().padding(start = 24.dp, end = 24.dp, bottom = 24.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(stringResource(R.string.welcome_install_sheet_title), style = org.desklink.mobile.ui.compose.DeskLinkType.sheetTitle, color = t.text, modifier = Modifier.semantics { heading() })
        Text(stringResource(R.string.welcome_install_text, DESKTOP_APP_URL), style = DeskLinkType.rowSummary, color = t.textDim)
        Spacer(Modifier.height(8.dp))
        @OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class)
        androidx.compose.foundation.layout.FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            SecondaryButton(stringResource(R.string.welcome_install_copy), {
                context.getSystemService(android.content.ClipboardManager::class.java)
                    ?.setPrimaryClip(android.content.ClipData.newPlainText("DeskLink", DESKTOP_APP_URL))
                DeskToast.show(context, R.string.welcome_install_copied)
            }, height = 48.dp, tonal = true)
            SecondaryButton(stringResource(R.string.welcome_install_share), {
                val send = android.content.Intent(android.content.Intent.ACTION_SEND).setType("text/plain")
                    .putExtra(android.content.Intent.EXTRA_TEXT, installMessage)
                runCatching { context.startActivity(android.content.Intent.createChooser(send, null)) }
            }, height = 48.dp, tonal = true)
        }
    }
}

// ---- scanner ------------------------------------------------------------------------------------------

/** A computer on this network that has not been paired. */
@Immutable
/** [type]: a phone or tablet nearby (two phones can pair too) is drawn as one, not as a laptop. */
data class NearbyComputer(val id: String, val name: String, val type: org.desklink.mobile.DeviceType = org.desklink.mobile.DeviceType.LAPTOP)

// The camera screen is always dark, whatever the theme: its colours are the dark tokens, never the current ones.
private val ScanText = DarkTokens.text
private val ScanDim = DarkTokens.textDim
private val ScanLink = DarkTokens.accentText

/**
 * The camera behind brackets, and the computers found on this network to pair by code instead.
 * [camera] false shows why there is no picture, and a way to allow it.
 */
@Composable
fun ScanScreen(
    nearby: List<NearbyComputer>,
    camera: Boolean,
    onAllowCamera: () -> Unit,
    /** Android will not ask for the camera again: the button says "Open settings" (it already opens the page). */
    cameraBlocked: Boolean = false,
    /** False while pairing or after a failure or cancel: the camera is off until [onRescan]. */
    scanning: Boolean = true,
    /** Why the camera is off, if it is ([QrScanFlow.State.Stopped.message] null: the person cancelled). */
    stopped: org.desklink.mobile.ui.QrScanFlow.State.Stopped? = null,
    onRescan: () -> Unit = {},
    /** A new value restarts the camera (it pauses on every code it reads). */
    attempt: Int = 0,
    onCode: (String) -> Unit,
    onPairNearby: (String) -> Unit,
    onClose: () -> Unit,
    /** The camera could not start (another app holds it, or none): said, not a black square. */
    onCameraError: (() -> Unit)? = null,
    /** Pair without a code: add the computer by its address. */
    onTypeAddress: () -> Unit = {},
    /** Show a code on this device instead of scanning one. */
    onShowCode: (() -> Unit)? = null,
) {
    DarkSystemBars()
    // The flashlight: only on a device that has one, and off again with every new attempt.
    val hasFlash = androidx.compose.ui.platform.LocalContext.current.packageManager.hasSystemFeature(android.content.pm.PackageManager.FEATURE_CAMERA_FLASH)
    var torch by androidx.compose.runtime.saveable.rememberSaveable(attempt) { androidx.compose.runtime.mutableStateOf(false) }
    Box(Modifier.fillMaxSize().background(DarkTokens.bg)) {
        if (camera && scanning) androidx.compose.runtime.key(attempt) { QrCamera(onError = onCameraError, torch = torch, onCode = onCode) }
        // Scrims over the live picture: under the title row and behind the hint, so neither is lost on a white wall.
        Box(Modifier.fillMaxWidth().height(120.dp).background(org.desklink.mobile.ui.compose.scanScrimBrush()))
        // The page keeps out of a notch and the system bars on every side (landscape, folds).
        Column(Modifier.fillMaxSize().safeContentHorizontal().screenTopPadding().navigationBarsPadding()) {
            Row(Modifier.fillMaxWidth().height(60.dp).padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                IconButton(onClick = onClose, modifier = Modifier.size(48.dp)) {
                    Icon(painterResource(R.drawable.sym_close), contentDescription = stringResource(R.string.qr_close), tint = ScanText)
                }
                Text(stringResource(R.string.scan_title), style = org.desklink.mobile.ui.compose.DeskLinkType.barTitle, color = ScanText, modifier = Modifier.weight(1f, fill = false).semantics { heading() })
                if (camera && scanning && hasFlash) {
                    Spacer(Modifier.weight(1f))
                    IconButton(onClick = { torch = !torch }, modifier = Modifier.size(48.dp)) {
                        Icon(
                            painterResource(R.drawable.sym_flashlight),
                            contentDescription = stringResource(if (torch) R.string.scan_torch_off else R.string.scan_torch_on),
                            tint = if (torch) ScanLink else ScanText,
                        )
                    }
                }
            }
            BoxWithConstraints(Modifier.weight(1f).fillMaxWidth(), contentAlignment = Alignment.TopCenter) {
                // A short, wide window (landscape, a small floating window): the camera frame on the left, the panel on the right.
                val sideBySide = maxWidth > maxHeight * 1.25f && maxWidth >= 480.dp
                val big = LocalDensity.current.fontScale > org.desklink.mobile.ui.compose.TextScale.CROWDED + 0.15f
                // The frame follows the window, not a fixed 232 dp: 60 % of the shorter side, between 168 and 300 dp.
                val frame = (minOf(if (sideBySide) maxWidth / 2 else maxWidth, maxHeight) * 0.6f).coerceIn(168.dp, 300.dp)
                val hintText = stopped?.message?.takeIf { it.isNotBlank() } ?: stringResource(R.string.scan_hint)
                val cameraPane: @Composable (Modifier) -> Unit = { m ->
                    Column(m, horizontalAlignment = Alignment.CenterHorizontally) {
                        Brackets(Modifier.then(if (big) Modifier.fillMaxWidth().padding(horizontal = 24.dp) else Modifier.width(frame)).heightIn(min = frame), camera, cameraBlocked, onAllowCamera, stopped, onRescan)
                        // After a failure the reason replaces the hint, as a live region so a screen reader says it. A dark pill keeps it readable on any picture.
                        Text(
                            hintText,
                            style = org.desklink.mobile.ui.compose.DeskLinkType.lead,
                            color = ScanText,
                            textAlign = TextAlign.Center,
                            modifier = Modifier
                                .padding(top = 20.dp, start = 24.dp, end = 24.dp)
                                .background(DeskLinkFixed.scanBg.copy(alpha = 0.6f), DeskLinkShape.card)
                                .padding(horizontal = 16.dp, vertical = 10.dp)
                                .semantics { if (stopped?.message != null) liveRegion = LiveRegionMode.Assertive },
                        )
                    }
                }
                val panel: @Composable (Modifier) -> Unit = { m ->
                    // One raised panel: the computers on this network, then the way in by address. Flat rows inside it.
                    Column(m.background(DarkTokens.surface, DeskLinkShape.sheet).padding(top = 8.dp, bottom = 12.dp)) {
                        nearby.forEach { computer -> NearbyRow(computer) { onPairNearby(computer.id) } }
                        TypeAddressRow(onTypeAddress)
                        onShowCode?.let { ShowCodeRow(it) }
                    }
                }
                if (sideBySide) {
                    Row(Modifier.fillMaxSize()) {
                        Box(Modifier.weight(1f).fillMaxHeight().verticalScroll(rememberScrollState()), contentAlignment = Alignment.Center) { cameraPane(Modifier.padding(vertical = 8.dp)) }
                        panel(Modifier.width(360.dp).fillMaxHeight().verticalScroll(rememberScrollState()))
                    }
                } else {
                    // Scrolls when large text or a short screen leaves no room; otherwise the nearby computers sit at the bottom.
                    Column(Modifier.widthIn(max = 720.dp).verticalScroll(rememberScrollState()).heightIn(min = maxHeight)) {
                        cameraPane(Modifier.fillMaxWidth().padding(top = 24.dp))
                        Spacer(Modifier.weight(1f))
                        panel(Modifier.fillMaxWidth().padding(top = 16.dp))
                    }
                }
            }
        }
    }
}

@Composable
private fun Brackets(
    modifier: Modifier,
    camera: Boolean,
    cameraBlocked: Boolean,
    onAllowCamera: () -> Unit,
    stopped: org.desklink.mobile.ui.QrScanFlow.State.Stopped? = null,
    onRescan: () -> Unit = {},
) {
    val density = LocalDensity.current
    Box(
        modifier.drawBehind {
            val w = with(density) { 3.dp.toPx() }
            val arm = with(density) { 44.dp.toPx() }
            val r = with(density) { 24.dp.toPx() }
            // Four corners of one rounded outline, each clipped to its own arm.
            for ((x, y) in listOf(0f to 0f, size.width - arm to 0f, 0f to size.height - arm, size.width - arm to size.height - arm)) {
                clipRect(x, y, x + arm, y + arm) {
                    drawRoundRect(ScanText, Offset(w / 2, w / 2), Size(size.width - w, size.height - w), CornerRadius(r), style = Stroke(w))
                }
            }
        },
        contentAlignment = Alignment.Center,
    ) {
        if (stopped != null) {
            // Camera off on purpose: said why, and scanning resumes only when asked.
            Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(12.dp), modifier = Modifier.padding(20.dp)) {
                SecondaryButton(stringResource(R.string.scan_again), onRescan, tonal = true, height = 48.dp)
            }
        } else if (!camera) {
            Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(12.dp), modifier = Modifier.padding(24.dp)) {
                Text(stringResource(R.string.scan_camera_needed), style = org.desklink.mobile.ui.compose.DeskLinkType.meta, color = ScanText.copy(alpha = 0.8f), textAlign = TextAlign.Center)
                SecondaryButton(stringResource(if (cameraBlocked) R.string.perm_open_settings else R.string.scan_allow_camera), onAllowCamera, tonal = true, height = 48.dp)
            }
        }
    }
}

/** "Type the computer's address instead": for a network that does not show computers to each other. */
@Composable
private fun TypeAddressRow(onClick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().heightIn(min = 56.dp).clickable(role = Role.Button, onClick = onClick).padding(horizontal = 24.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        Icon(painterResource(R.drawable.sym_keyboard), contentDescription = null, tint = ScanLink, modifier = Modifier.size(24.dp))
        Text(stringResource(R.string.scan_type_address), style = org.desklink.mobile.ui.compose.DeskLinkType.section.copy(fontWeight = FontWeight.Medium), color = ScanLink, modifier = Modifier.weight(1f))
    }
}

/** "Show a pairing code instead": for a device that has no camera, or two phones with one camera between them. */
@Composable
private fun ShowCodeRow(onClick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().heightIn(min = 56.dp).clickable(role = Role.Button, onClick = onClick).padding(horizontal = 24.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        Icon(painterResource(R.drawable.sym_qr_code_scanner), contentDescription = null, tint = ScanLink, modifier = Modifier.size(24.dp))
        Text(stringResource(R.string.scan_show_code), style = org.desklink.mobile.ui.compose.DeskLinkType.section.copy(fontWeight = FontWeight.Medium), color = ScanLink, modifier = Modifier.weight(1f))
    }
}

@Composable
private fun NearbyRow(computer: NearbyComputer, onPair: () -> Unit) {
    val onThisNetwork = stringResource(R.string.scan_on_this_network)
    Row(
        Modifier.fillMaxWidth().heightIn(min = 64.dp).padding(start = 24.dp, end = 16.dp, top = 8.dp, bottom = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        Box(Modifier.size(24.dp), contentAlignment = Alignment.Center) {
            when (computer.type) {
                org.desklink.mobile.DeviceType.LAPTOP, org.desklink.mobile.DeviceType.DESKTOP -> LaptopGlyph(ScanDim)
                else -> Icon(
                    painterResource(computer.type.toDrawableId()), contentDescription = null,
                    tint = ScanDim, modifier = Modifier.size(24.dp),
                )
            }
        }
        // A name has no space to break at: its size stops growing at 1.3x so it is never split in the middle.
        Column(Modifier.weight(1f).semantics(mergeDescendants = true) {}, verticalArrangement = Arrangement.spacedBy(2.dp)) {
            org.desklink.mobile.ui.compose.components.CappedFontScale(1.3f) {
                Text(computer.name, style = org.desklink.mobile.ui.compose.DeskLinkType.rowTitle, color = ScanText, maxLines = 2)
                Text(onThisNetwork, style = org.desklink.mobile.ui.compose.DeskLinkType.meta, color = ScanDim)
            }
        }
        val pair = stringResource(R.string.scan_pair_named, computer.name)
        Box(
            Modifier
                .heightIn(min = 48.dp)
                .clickable(role = Role.Button, onClick = onPair)
                .semantics { contentDescription = pair },
            contentAlignment = Alignment.Center,
        ) {
            Text(
                stringResource(R.string.home_pair),
                style = org.desklink.mobile.ui.compose.DeskLinkType.rowSummary.copy(fontWeight = FontWeight.Medium),
                color = DarkTokens.onAccent,
                modifier = Modifier.background(DarkTokens.accent, DeskLinkShape.stadium).padding(horizontal = 20.dp, vertical = 8.dp),
            )
        }
    }
}

/**
 * zxing's `RotationListener` asks `context.applicationContext` for the WindowManager, and the application is not a
 * visual context: Android logs an IncorrectContextUse error on every resume. Answering with the activity itself fixes it.
 */
private class VisualAppContext(base: android.content.Context) : android.content.ContextWrapper(base) {
    override fun getApplicationContext(): android.content.Context = this
}

/** zxing's camera view, decoding QR codes until one is read; paused with the screen. */
@Composable
internal fun QrCamera(onError: (() -> Unit)? = null, torch: Boolean = false, onCode: (String) -> Unit) {
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    val callback by rememberUpdatedState(onCode)
    val failed by rememberUpdatedState(onError)
    val density = LocalDensity.current
    BoxWithConstraints(Modifier.fillMaxSize()) {
        // The whole picture is read, not just the bracketed square: a code anywhere in view pairs.
        val width = with(density) { maxWidth.roundToPx() }
        val height = with(density) { maxHeight.roundToPx() }
        val view = remember { mutableListOf<BarcodeView>() }
        AndroidView(
            modifier = Modifier.fillMaxSize().clearAndSetSemantics { },
            factory = { context ->
                BarcodeView(VisualAppContext(context)).apply {
                    decoderFactory = DefaultDecoderFactory(listOf(BarcodeFormat.QR_CODE))
                    framingRectSize = com.journeyapps.barcodescanner.Size(width, height)
                    decodeContinuous { result -> result.text?.let { text -> pause(); callback(text) } }
                    // No camera, or one another app holds: said at once instead of a black square.
                    addStateListener(object : com.journeyapps.barcodescanner.CameraPreview.StateListener {
                        override fun previewSized() = Unit
                        override fun previewStarted() = Unit
                        override fun previewStopped() = Unit
                        override fun cameraError(error: Exception?) { failed?.invoke() }
                        override fun cameraClosed() = Unit
                    })
                    view += this
                }
            },
        )
        androidx.compose.runtime.LaunchedEffect(torch) { view.forEach { it.setTorch(torch) } }
        DisposableEffect(lifecycle) {
            val observer = LifecycleEventObserver { _, event ->
                when (event) {
                    Lifecycle.Event.ON_RESUME -> view.forEach(BarcodeView::resume)
                    Lifecycle.Event.ON_PAUSE -> view.forEach(BarcodeView::pause)
                    else -> Unit
                }
            }
            lifecycle.addObserver(observer)
            if (lifecycle.currentState.isAtLeast(Lifecycle.State.RESUMED)) view.forEach(BarcodeView::resume)
            onDispose {
                lifecycle.removeObserver(observer)
                view.forEach(BarcodeView::pause)
            }
        }
    }
}

// ---- comparing codes ----------------------------------------------------------------------------------------

enum class PairStage {
    /** The computer asked: compare the codes, then They match or They don't. */
    ASKED,

    /** This phone asked: the computer has to accept. */
    WAITING,

    /** Not paired (refused, failed or cancelled): ask again. */
    IDLE,
}

@Immutable
data class PairCodeState(val name: String, val code: String?, val stage: PairStage, val message: String? = null)

@Composable
fun PairCodeScreen(state: PairCodeState, onCancel: () -> Unit, onMatch: () -> Unit, onRequest: () -> Unit) {
    org.desklink.mobile.ui.compose.SecureWindow()
    val t = tokens
    var matched by rememberSaveable(state.stage, state.code) { mutableStateOf(false) }
    // It scanned this device's code: there are no digits to compare, only a yes to give.
    val scanned = state.stage == PairStage.ASKED && state.code == null
    val codeCard: @Composable (Modifier) -> Unit = { modifier ->
        state.code?.takeIf { state.stage != PairStage.IDLE }?.let { code ->
            val description = stringResource(R.string.pair_code_description, code.toList().joinToString(" "))
            Box(
                modifier
                    .background(t.surface, DeskLinkShape.hero)
                    .border(1.dp, t.hairline, DeskLinkShape.hero)
                    .padding(vertical = 36.dp)
                    .clearAndSetSemantics { contentDescription = description },
                contentAlignment = Alignment.Center,
            ) {
                // Left to right in every language: right to left showed "482 913" as "913 482", which the computer does not show.
                // The text stops growing at 1.3x and the groups of three are whole units: at a narrow width or a large font the
                // second group goes under the first, never a digit pair across two lines.
                org.desklink.mobile.ui.compose.components.CappedFontScale(1.3f) {
                    androidx.compose.foundation.layout.FlowRow(
                        Modifier.padding(horizontal = 16.dp),
                        horizontalArrangement = Arrangement.spacedBy(20.dp, Alignment.CenterHorizontally),
                        verticalArrangement = Arrangement.spacedBy(4.dp),
                        itemVerticalAlignment = Alignment.CenterVertically,
                    ) {
                        code.chunked(3).forEach { group ->
                            Text(
                                group, softWrap = false,
                                style = org.desklink.mobile.ui.compose.DeskLinkType.code.copy(textDirection = androidx.compose.ui.text.style.TextDirection.Ltr),
                            )
                        }
                    }
                }
            }
        }
    }
    BoxWithConstraints(Modifier.fillMaxSize().background(t.bg).safeContentHorizontal(), contentAlignment = Alignment.TopCenter) {
    // A phone on its side, a small split window: the code goes beside the question. Under it, it was below the fold, and
    // "They match" could be pressed without the code ever having been seen.
    val short = maxHeight < 520.dp
    org.desklink.mobile.ui.compose.Atmosphere()
    Column(Modifier.widthIn(max = 720.dp).fillMaxSize().screenTopPadding().navigationBarsPadding()) {
        Row(Modifier.weight(1f).fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        Column(
            Modifier
                .weight(1f)
                .fillMaxHeight()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 28.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(16.dp, Alignment.CenterVertically),
        ) {
            Spacer(Modifier.height(24.dp))
            if (!short) Box(Modifier.size(72.dp).background(t.accentContainer, DeskLinkShape.hero).clearAndSetSemantics { }, contentAlignment = Alignment.Center) {
                Icon(painterResource(R.drawable.sym_desktop_windows), contentDescription = null, tint = t.onAccentContainer, modifier = Modifier.size(36.dp))
            }
            Text(
                if (scanned) stringResource(R.string.show_code_approve_title, state.name) else stringResource(
                    when (state.stage) {
                        PairStage.ASKED -> R.string.pair_code_title
                        PairStage.WAITING -> R.string.pair_code_waiting_title
                        PairStage.IDLE -> R.string.pair_code_idle_title
                    },
                ),
                style = DeskLinkType.screenTitle,
                textAlign = TextAlign.Center,
                modifier = Modifier.semantics { heading(); liveRegion = LiveRegionMode.Polite },
            )
            // One flowing line: the name moves to the next line whole instead of breaking in the middle.
            androidx.compose.foundation.layout.FlowRow(Modifier.background(t.surface, DeskLinkShape.stadium).padding(horizontal = 16.dp, vertical = 8.dp), horizontalArrangement = Arrangement.Center, verticalArrangement = Arrangement.Center) {
                Text(stringResource(R.string.pair_code_with), style = org.desklink.mobile.ui.compose.DeskLinkType.rowSummary, color = t.textDim)
                Text(state.name, style = org.desklink.mobile.ui.compose.DeskLinkType.rowSummary.copy(fontFamily = MonoFamily), color = t.text)
            }
            if (!short) codeCard(Modifier.padding(vertical = 24.dp).fillMaxWidth())
            when (state.stage) {
                PairStage.ASKED -> Text(stringResource(if (scanned) R.string.show_code_approve_body else R.string.pair_code_mismatch), style = org.desklink.mobile.ui.compose.DeskLinkType.meta, color = t.textDim, textAlign = TextAlign.Center)
                PairStage.WAITING -> Row(Modifier.background(t.accentContainer, DeskLinkShape.stadium).padding(horizontal = 16.dp, vertical = 10.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    CircularProgressIndicator(Modifier.size(18.dp), strokeWidth = 2.dp, color = t.onAccentContainer)
                    Text(stringResource(R.string.pair_code_waiting, state.name), style = org.desklink.mobile.ui.compose.DeskLinkType.meta, color = t.onAccentContainer, textAlign = TextAlign.Center)
                }
                PairStage.IDLE -> Text(stringResource(R.string.pair_request_hint), style = org.desklink.mobile.ui.compose.DeskLinkType.meta, color = t.textDim, textAlign = TextAlign.Center)
            }
            // An error says so with a glyph and words, not by colour alone.
            state.message?.let {
                Row(Modifier.fillMaxWidth().background(t.coralContainer, DeskLinkShape.card).padding(16.dp).semantics(mergeDescendants = true) { liveRegion = LiveRegionMode.Assertive }, horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.Top) {
                    Icon(painterResource(R.drawable.sym_info), contentDescription = null, tint = t.coralText, modifier = Modifier.size(20.dp))
                    Text(it, style = org.desklink.mobile.ui.compose.DeskLinkType.rowSummary, color = t.text, modifier = Modifier.weight(1f))
                }
            }
            Spacer(Modifier.height(24.dp))
        }
        if (short) codeCard(Modifier.weight(1f).padding(end = 24.dp))
        }
        // Side by side; stacked full width (the primary on top) past a font scale of 1.3, where two
        // buttons on one row broke "Cancel" and "Request pairing" in the middle (UI-REDESIGN 2.8.13).
        val primary: (@Composable (Modifier) -> Unit)? = when (state.stage) {
            // One tap: the button then says it is working, so a second tap is not the way to see something happen.
            PairStage.ASKED -> { m -> PrimaryButton(stringResource(if (matched) R.string.pair_code_pairing else if (scanned) R.string.show_code_approve else R.string.pair_codes_match), { matched = true; onMatch() }, m, enabled = !matched) }
            PairStage.IDLE -> { m -> PrimaryButton(stringResource(R.string.request_pairing), onRequest, m) }
            PairStage.WAITING -> null
        }
        val padding = Modifier.fillMaxWidth().padding(start = 24.dp, end = 24.dp, bottom = 18.dp)
        if (LocalDensity.current.fontScale > 1.3f) {
            Column(padding, verticalArrangement = Arrangement.spacedBy(10.dp)) {
                primary?.invoke(Modifier.fillMaxWidth())
                SecondaryButton(stringResource(if (state.stage == PairStage.ASKED && !scanned) R.string.pair_codes_no_match else R.string.cancel), onCancel, Modifier.fillMaxWidth())
            }
        } else {
            Row(padding, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                SecondaryButton(stringResource(if (state.stage == PairStage.ASKED && !scanned) R.string.pair_codes_no_match else R.string.cancel), onCancel, Modifier.weight(1f))
                primary?.invoke(Modifier.weight(1.3f))
            }
        }
    }
    }
}
