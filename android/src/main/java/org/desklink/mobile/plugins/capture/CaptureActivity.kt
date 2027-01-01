/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.capture

import org.desklink.mobile.ui.compose.screenTopPadding
import org.desklink.mobile.ui.compose.components.DeskToast
import android.Manifest
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.net.Uri
import android.os.Bundle
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.appcompat.app.AppCompatActivity
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.ContextCompat
import androidx.core.content.FileProvider
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.lifecycleScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.desklink.mobile.DeskLinkApplication
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.DeskLinkDarkTheme
import org.desklink.mobile.ui.compose.components.LargeTitle
import org.desklink.mobile.ui.compose.PrimaryButton
import org.desklink.mobile.ui.compose.SecondaryButton
import org.desklink.mobile.ui.compose.components.ScreenHeader
import org.desklink.mobile.ui.compose.screen.pairing.QrCamera
import org.desklink.mobile.ui.compose.tokens
import java.io.File
import kotlin.math.hypot

/**
 * F3 "Insert from phone": what the desk asked for — a photo, a scanned document, the text in a
 * picture, or a QR code — captured here and sent back, or cancelled with a reason.
 */
class CaptureActivity : AppCompatActivity() {
    private var request by mutableStateOf<CaptureRequest?>(null)
    private var stage by mutableStateOf(Stage.STARTING)
    private var photo by mutableStateOf<Bitmap?>(null)
    private var quad by mutableStateOf<Quad?>(null)
    private var filter by mutableStateOf(ScanFilter.COLOUR)
    private var page by mutableStateOf<Bitmap?>(null)
    private val pages = mutableStateListOf<Bitmap>()
    private var text by mutableStateOf("")
    private var busy by mutableStateOf(false)
    private var shot: File? = null
    /** The camera is open and has not answered. */
    private var waiting = false
    /** Answers still to come from a camera opened for a request that was replaced meanwhile. */
    private var stale = 0
    /** The picture was whole while this was hidden behind another window. */
    private var leftBehind = false
    private var sent = false

    enum class Stage { DENIED, STARTING, PHOTO, CORNERS, PAGE, TEXT, QR, QR_RESULT }

    private val cameraPermission = registerForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        if (granted) begin()
        else if (!org.desklink.mobile.helpers.PermissionRecovery.onResult(this, false, declined = ::denied)) denied()
    }

    private val takePicture = registerForActivityResult(ActivityResultContracts.TakePicture()) { ok ->
        // A newer request closed the camera of the one before: that answer must not end the new one.
        if (stale > 0) { stale--; return@registerForActivityResult }
        waiting = false
        openCap.removeCallbacks(watch)
        val asked = PhoneCapture.current
        if (asked != null && asked.captureId != request?.captureId) return@registerForActivityResult // onNewIntent starts it
        PhoneCapture.opened(this)
        val file = shot
        // Brought back from behind another window the camera says "cancelled", with the picture taken.
        val taken = ok || leftBehind
        if (!taken || file == null || !file.exists() || file.length() == 0L) {
            // Back from the camera: nothing taken. With pages already scanned, stay on them.
            // "Retake" and then Back in the camera: the picture that was on screen stays.
            when {
                photo != null && stage != Stage.PAGE && stage != Stage.STARTING -> {}
                pages.isEmpty() -> cancel("user")
                else -> stage = Stage.PAGE
            }
            return@registerForActivityResult
        }
        onShot(file)
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        request = PhoneCapture.opened(this) ?: return finish()
        shot = savedInstanceState?.getString(SHOT)?.let(::File)
        waiting = shot != null
        armCap()
        setContent {
            DeskLinkDarkTheme(this) {
                // The desk withdrew it, or it timed out: nothing more to do here.
                LaunchedEffect(PhoneCapture.current) { if (PhoneCapture.current == null && !sent && stage != Stage.DENIED) finish() }
                BackHandler { cancel("user") }
                CaptureScreen()
                org.desklink.mobile.ui.compose.components.PrimerHost()
            }
        }
        // Made anew by Android (another language, say) the pictures are gone: it starts over, unless the camera is still open.
        if (!waiting) {
            if (ContextCompat.checkSelfPermission(this, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) begin()
            // The primer (why, will / will not) comes first; Open settings when Android will no longer ask; Not now ends the request.
            else org.desklink.mobile.helpers.PermissionRecovery.requestOrExplain(this, arrayOf(Manifest.permission.CAMERA), onDeclined = ::denied) { cameraPermission.launch(Manifest.permission.CAMERA) }
        }
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        if (waiting) outState.putString(SHOT, shot?.path)
    }

    /**
     * The computer keeps a request for 10 minutes (`FORGET_AFTER`, webrtc/capture.rs): one still open just before that ends here
     * and says so, not on a result nobody takes. Counted from the request, so a scan of many pages has all of it.
     */
    private fun armCap() {
        openCap.removeCallbacks(cap)
        openCap.postDelayed(cap, ((request?.at ?: return) + OPEN_CAP_MS - System.currentTimeMillis()).coerceIn(0, OPEN_CAP_MS))
    }

    private val cap = Runnable { if (!sent && !isFinishing) { DeskToast.show(this, R.string.capture_timed_out, true); cancel("timeout") } }

    /** A newer request while this one is open (it replaced it): start over with it. */
    override fun onNewIntent(intent: android.content.Intent) {
        super.onNewIntent(intent)
        if (intent.getBooleanExtra(PhoneCapture.EXTRA_AWAY, false)) this.intent = intent
        val next = PhoneCapture.opened(this) ?: return
        if (next.captureId == request?.captureId) return
        openCap.removeCallbacks(watch)
        if (waiting) { waiting = false; stale++ }
        cleanUp()
        shot = null
        request = next
        armCap()
        stage = Stage.STARTING
        filter = ScanFilter.COLOUR
        text = ""
        begin()
    }

    private fun begin() {
        if (request?.kind == "qr") stage = Stage.QR else shoot()
    }

    private fun shoot() {
        val file = File(PhoneCapture.folder(this), "shot-${System.currentTimeMillis()}.jpg")
        shot = file
        val uri: Uri = FileProvider.getUriForFile(this, "$packageName.fileprovider", file)
        leftBehind = false
        runCatching { takePicture.launch(uri) }.onFailure { return cancel("unsupported") }
        waiting = true
        openCap.removeCallbacks(watch)
        openCap.postDelayed(watch, WATCH_MS)
    }

    /**
     * Tablets with floating windows give the camera a screen of its own, and leave this one behind the others when it
     * closes: Android then keeps the picture until this is opened again. A whole picture while this is hidden says so.
     */
    private val watch = object : Runnable {
        private var before = 0L

        override fun run() {
            val size = shot?.length() ?: return
            val whole = size > 0 && size == before
            before = size
            if (whole && !lifecycle.currentState.isAtLeast(Lifecycle.State.STARTED)) {
                leftBehind = true
                PhoneCapture.taken(this@CaptureActivity)
            } else openCap.postDelayed(this, WATCH_MS)
        }
    }

    private fun onShot(file: File) {
        busy = true
        lifecycleScope.launch {
            val bitmap = withContext(Dispatchers.Default) { ScanImage.load(this@CaptureActivity, Uri.fromFile(file)) }
            busy = false
            if (bitmap == null) return@launch cancel("unsupported")
            photo = bitmap
            when (request?.kind) {
                "scan" -> {
                    quad = withContext(Dispatchers.Default) { ScanImage.detect(bitmap) }
                    stage = Stage.CORNERS
                }
                "text" -> recognise(bitmap)
                else -> stage = Stage.PHOTO
            }
            file.delete()
        }
    }

    private fun recognise(bitmap: Bitmap) {
        busy = true
        stage = Stage.TEXT
        DeviceTextRecogniser.recognise(bitmap, onResult = { text = it; busy = false }, onError = { text = ""; busy = false })
    }

    /** Camera refused: a page that says so and offers the settings, instead of a toast and a window that vanishes. The computer is told now. */
    private fun denied() {
        stage = Stage.DENIED
        openCap.removeCallbacks(cap) // the request is over: nothing is left to time out
        PhoneCapture.finish(this, "permission")
    }

    private fun cancel(reason: String) {
        // Said here as well as to the computer: a window that just closes leaves the person guessing.
        when (reason) {
            "unsupported" -> DeskToast.show(this, R.string.capture_no_camera, true)
            "permission" -> DeskToast.show(this, R.string.capture_camera_denied, true)
        }
        PhoneCapture.finish(this, reason)
        cleanUp()
        finish()
    }

    private fun cleanUp() {
        shot?.delete()
        photo = null
        page = null
        pages.clear()
    }

    private fun done(ok: Boolean) {
        sent = ok
        if (!ok) {
            // What was taken stays here, to send again.
            DeskToast.show(this, R.string.capture_not_sent, true)
            busy = false
            return
        }
        cleanUp()
        finish()
    }

    // ---- sending ----------------------------------------------------------------------------------

    private fun sendPhoto() {
        val request = request ?: return
        val bitmap = photo ?: return
        busy = true
        lifecycleScope.launch {
            val file = withContext(Dispatchers.IO) { ScanImage.writeJpeg(bitmap, File(PhoneCapture.folder(this@CaptureActivity), "photo.jpg")) }
            done(PhoneCapture.sendFile(request, file, "image/jpeg", pages = 1))
        }
    }

    private fun sendScan() {
        val request = request ?: return
        if (pages.isEmpty()) return
        busy = true
        lifecycleScope.launch {
            val folder = PhoneCapture.folder(this@CaptureActivity)
            // The clipboard holds one picture: the page on screen. A file is the whole PDF.
            val ok = if (request.target == "clipboard") {
                val file = withContext(Dispatchers.IO) { ScanImage.writeJpeg(pages.last(), File(folder, "scan.jpg")) }
                PhoneCapture.sendFile(request, file, "image/jpeg", pages = 1)
            } else {
                val file = withContext(Dispatchers.IO) { ScanImage.writePdf(pages.toList(), File(folder, "scan.pdf")) }
                PhoneCapture.sendFile(request, file, "application/pdf", pages = pages.size)
            }
            done(ok)
        }
    }

    private fun sendText() {
        val request = request ?: return
        done(PhoneCapture.sendText(request, text))
    }

    /** The corners are right: flatten the page and show it with its filter. */
    private fun flatten() {
        val bitmap = photo ?: return
        val corners = quad ?: return
        busy = true
        lifecycleScope.launch {
            page = withContext(Dispatchers.Default) { ScanImage.filter(ScanImage.flatten(bitmap, corners), filter) }
            busy = false
            stage = Stage.PAGE
        }
    }

    private fun refilter(next: ScanFilter) {
        filter = next
        flatten()
    }

    // ---- screens ----------------------------------------------------------------------------------

    @Composable
    private fun CaptureScreen() {
        val t = tokens
        val request = request ?: return
        val desk = remember { DeskLinkApplication.getInstance().getDevice(request.deviceId)?.name ?: PhoneCapture.deskName }
        CaptureFrame(
            onBack = { cancel("user") },
            title = stringResource(PhoneCapture.titleFor(request.kind), desk),
            subtitle = subtitle(request),
            actions = { Actions(desk) },
        ) {
            when (stage) {
                Stage.STARTING -> Busy()
                Stage.DENIED -> org.desklink.mobile.ui.compose.components.EmptyState(R.drawable.sym_lock, stringResource(R.string.capture_denied_title), stringResource(R.string.capture_denied_body))
                Stage.PHOTO -> PhotoPreview()
                Stage.CORNERS -> Corners()
                Stage.PAGE -> PagePreview()
                Stage.TEXT -> TextPreview()
                Stage.QR -> Box(Modifier.fillMaxSize().clip(RoundedCornerShape(16.dp))) {
                    QrCamera(onError = { cancel("unsupported") }) { code -> text = code; stage = Stage.QR_RESULT }
                }
                Stage.QR_RESULT -> QrResult()
            }
            if (busy) Busy()
        }
    }

    @Composable
    private fun subtitle(request: CaptureRequest): String = stringResource(
        when {
            request.kind == "text" || request.kind == "qr" -> R.string.capture_to_text
            request.kind == "scan" && request.target == "file" -> R.string.capture_to_pdf
            else -> R.string.capture_to_clipboard
        },
    )

    @Composable
    private fun Busy() {
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { CircularProgressIndicator(color = tokens.accent) }
    }

    @Composable
    private fun PhotoPreview() {
        photo?.let { CapturePicture(it, stringResource(R.string.capture_photo_description)) }
    }

    @Composable
    private fun Corners() {
        val bitmap = photo ?: return
        val corners = quad ?: return
        CropOverlay(bitmap, corners, onCorners = { quad = it })
    }

    @Composable
    private fun PagePreview() {
        Column(Modifier.fillMaxSize(), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Box(Modifier.weight(1f).fillMaxWidth()) {
                page?.let { CapturePicture(it, stringResource(R.string.capture_page_description, pages.size + 1)) }
            }
            FilterBar(filter, ::refilter)
            if (pages.isNotEmpty()) PageStrip(pages)
        }
    }

    @Composable
    private fun TextPreview() = TextCheck(text, { text = it }, busy)

    @Composable
    private fun QrResult() = QrResultCard(text)

    @Composable
    private fun Actions(desk: String) {
        val primary: Pair<String, () -> Unit>?
        val secondary: Pair<String, () -> Unit>?
        when (stage) {
            Stage.PHOTO -> {
                primary = stringResource(R.string.capture_send) to ::sendPhoto
                secondary = stringResource(R.string.capture_retake) to ::shoot
            }
            Stage.CORNERS -> {
                primary = stringResource(R.string.capture_crop) to ::flatten
                secondary = stringResource(R.string.capture_retake) to ::shoot
            }
            Stage.PAGE -> {
                primary = pluralSend(desk) to {
                    page?.let { pages += ScanImage.forPage(it) }
                    page = null
                    sendScan()
                }
                val full = pages.size + 1 >= ScanImage.MAX_PAGES
                val fullMessage = stringResource(R.string.capture_pages_full, ScanImage.MAX_PAGES)
                secondary = stringResource(R.string.capture_add_page) to {
                    if (full) {
                        DeskToast.show(this@CaptureActivity, fullMessage)
                    } else {
                        page?.let { pages += ScanImage.forPage(it) }
                        page = null
                        filter = ScanFilter.COLOUR
                        shoot()
                    }
                }
            }
            Stage.TEXT -> {
                primary = stringResource(R.string.capture_send) to ::sendText
                secondary = stringResource(R.string.capture_retake) to ::shoot
            }
            Stage.QR_RESULT -> {
                primary = stringResource(R.string.capture_send) to ::sendText
                secondary = stringResource(R.string.capture_scan_again) to { text = ""; stage = Stage.QR }
            }
            Stage.DENIED -> {
                primary = stringResource(R.string.capture_open_settings) to { org.desklink.mobile.helpers.PermissionRecovery.openSettings(this@CaptureActivity) }
                secondary = stringResource(android.R.string.cancel) to { finish() }
            }
            else -> {
                primary = null
                secondary = null
            }
        }
        CaptureActions(
            secondary?.let { CaptureAction(it.first, it.second) },
            primary?.let { CaptureAction(it.first, it.second) },
            enabled = !busy,
            primaryEnabled = stage != Stage.TEXT || text.isNotBlank(),
        )
    }

    @Composable
    private fun pluralSend(desk: String): String {
        val count = pages.size + (if (page != null) 1 else 0)
        return if (request?.target == "file") {
            androidx.compose.ui.res.pluralStringResource(R.plurals.capture_send_pages, count, count)
        } else {
            stringResource(R.string.capture_send)
        }
    }

    /** Asked for over another app: DeskLink's window goes back behind it. */
    override fun finish() {
        if (!isTaskRoot && intent.getBooleanExtra(PhoneCapture.EXTRA_AWAY, false)) moveTaskToBack(true)
        super.finish()
    }

    private val openCap = android.os.Handler(android.os.Looper.getMainLooper())

    override fun onDestroy() {
        openCap.removeCallbacksAndMessages(null)
        // Leaving without sending is a cancel (closed from recents, the desk's own cancel already handled).
        if (isFinishing && !sent && PhoneCapture.current?.captureId == request?.captureId) PhoneCapture.finish(this, "user")
        super.onDestroy()
    }

    private companion object {
        const val OPEN_CAP_MS = 580_000L
        const val SHOT = "shot"
        const val WATCH_MS = 1_500L
    }
}
