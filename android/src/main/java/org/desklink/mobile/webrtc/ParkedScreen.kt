package org.desklink.mobile.webrtc

import android.content.Context
import android.content.Intent
import android.os.Handler
import android.os.Looper
import android.util.Log
import org.desklink.mobile.R
import org.desklink.mobile.helpers.DeskNames
import org.desklink.mobile.plugins.screen.PhoneScreenCaptureService
import org.desklink.mobile.plugins.screen.SessionLiveNotification
import org.webrtc.CapturerObserver
import org.webrtc.ScreenCapturerAndroid
import org.webrtc.SurfaceTextureHelper
import org.webrtc.VideoFrame

/**
 * Where a capture's frames go: the video source of the peer that shows them, or nowhere between two peers. Frames are handed on
 * under the lock that changes [target], so none is still on its way into a source that is about to be disposed.
 */
internal class CaptureSink : CapturerObserver {
    private var target: CapturerObserver? = null

    /** Android ended the projection: this capture can never give another frame. */
    @Volatile var dead = false
        private set

    /** Told once the projection ends: the owner of the capture now (its peer's transport, or [ParkedScreen]). */
    @Volatile var onProjectionStopped: () -> Unit = {}

    fun projectionStopped() {
        dead = true
        onProjectionStopped()
    }

    /** Frames go to [next] from now on. A source learns that its capture runs, or stopped, as from a capturer of its own. */
    @Synchronized
    fun switchTo(next: CapturerObserver?, running: Boolean) {
        target?.onCapturerStopped()
        target = next
        if (running) next?.onCapturerStarted(true)
    }

    @Synchronized override fun onCapturerStarted(success: Boolean) { target?.onCapturerStarted(success) }
    @Synchronized override fun onCapturerStopped() { target?.onCapturerStopped() }
    @Synchronized override fun onFrameCaptured(frame: VideoFrame) { target?.onFrameCaptured(frame) }
}

/** A running capture of this phone's screen, apart from the peer connection it is sent on. */
internal class ScreenCapture(
    val capturer: ScreenCapturerAndroid,
    val helper: SurfaceTextureHelper,
    val refinement: StaticRefinement,
    val sink: CaptureSink,
    val width: Int,
    val height: Int,
    val fps: Int,
    val longSide: Int,
) {
    fun end() {
        refinement.stop()
        runCatching { capturer.stopCapture() }
        runCatching { capturer.dispose() }
        runCatching { helper.dispose() }
    }
}

/**
 * The share that lost its connection. A peer that is rebuilt (Wi-Fi changed, the link went quiet) used to end the capture with
 * it, and Android's consent is single use, so every short drop brought its "Share your screen?" sheet back. The capture is kept
 * here instead, sending nothing, with its notification and Stop still up; when the same computer asks again it carries on at once.
 *
 * It ends for good on Stop, on unpair, when Android ends the projection, or [KEEP_MS] after the drop, and the person is told.
 * One at a time: Android gives this app one projection, and [PhoneScreenCaptureService] serves one computer.
 */
internal object ParkedScreen {
    /** As long as a second display is kept for a phone in the background. */
    const val KEEP_MS = 5 * 60_000L

    /** Once connected: the computer's window asks again after 3 s at least, and only when it is still open. */
    const val ASK_MS = 30_000L

    private class Held(val context: Context, val deviceId: String, val capture: ScreenCapture)

    private var held: Held? = null
    private val main by lazy { Handler(Looper.getMainLooper()) }
    private val expire = Runnable { giveUp() }

    /** Where captures are torn down: stopping one waits for its thread, so never on the caller's. */
    @androidx.annotation.VisibleForTesting
    internal var teardown: (Runnable) -> Unit = { org.desklink.mobile.helpers.ThreadHelper.execute(it) }

    @Synchronized
    fun holds(deviceId: String?): Boolean = deviceId != null && held?.deviceId == deviceId

    /** Keeps [capture] for [deviceId]; false (and nothing kept) when Android has already ended it. */
    fun park(context: Context, deviceId: String, capture: ScreenCapture): Boolean {
        val previous = synchronized(this) {
            val before = held
            held = Held(context.applicationContext, deviceId, capture)
            capture.sink.onProjectionStopped = { if (holds(deviceId)) giveUp() }
            before
        }
        previous?.let { teardown(Runnable { it.capture.end() }) }
        // Android may have ended it before it was ours to hear.
        if (capture.sink.dead) { drop(deviceId); return false }
        shortened = false
        waitFor(deviceId, KEEP_MS)
        Log.i(TAG, "screen share kept while the connection comes back")
        return true
    }

    /** Connected again: a computer that still shows this screen asks for it within seconds; one that does not is not waited for. */
    fun connected(deviceId: String) {
        if (!holds(deviceId)) return
        shortened = true
        waitFor(deviceId, ASK_MS)
    }

    /**
     * The connection dropped again before the computer could ask: the long wait starts over. Only after it had been back: every failed
     * try to reconnect ends here too, and starting over at each kept the screen captured for ever for a computer that was switched off.
     */
    fun linkLost(deviceId: String) {
        if (!holds(deviceId) || !shortened) return
        shortened = false
        waitFor(deviceId, KEEP_MS)
    }

    /** [connected] cut the wait to [ASK_MS] since it was last started. */
    @Volatile private var shortened = false

    private fun waitFor(deviceId: String, ms: Long) {
        if (!holds(deviceId)) return
        main.removeCallbacks(expire)
        main.postDelayed(expire, ms)
    }

    /** The capture kept for [deviceId], now the caller's. */
    @Synchronized
    fun take(deviceId: String): ScreenCapture? {
        val mine = held?.takeIf { it.deviceId == deviceId } ?: return null
        held = null
        main.removeCallbacks(expire)
        return mine.capture.takeUnless { it.sink.dead }
    }

    /** Ends what is kept for [deviceId] without a word: the person stopped it, or it was unpaired. */
    fun drop(deviceId: String?) {
        val gone = synchronized(this) { held?.takeIf { it.deviceId == deviceId }?.also { held = null } } ?: return
        main.removeCallbacks(expire)
        teardown(Runnable { gone.capture.end() })
    }

    /** The connection did not come back in time, or Android ended the projection meanwhile: the share is over, and said so. */
    private fun giveUp() {
        val gone = synchronized(this) { held.also { held = null } } ?: return
        main.removeCallbacks(expire)
        Log.i(TAG, "the kept screen share ended")
        teardown(Runnable { gone.capture.end() })
        gone.context.stopService(Intent(gone.context, PhoneScreenCaptureService::class.java))
        val desk = DeskNames.of(gone.deviceId)
        SessionLiveNotification.shareEnded(gone.context, gone.deviceId, gone.context.getString(R.string.screen_share_stopped_link, desk))
    }

    private const val TAG = "DeskLink/PhoneScreen"
}
