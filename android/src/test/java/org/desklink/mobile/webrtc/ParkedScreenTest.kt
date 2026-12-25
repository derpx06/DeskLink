package org.desklink.mobile.webrtc

import io.mockk.every
import io.mockk.mockkObject
import io.mockk.unmockkObject
import org.desklink.mobile.helpers.DeskNames
import io.mockk.mockk
import io.mockk.verify
import org.junit.After
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.shadows.ShadowLooper
import org.webrtc.CapturerObserver
import org.webrtc.ScreenCapturerAndroid
import org.webrtc.SurfaceTextureHelper
import org.webrtc.VideoFrame

/** A phone share outlives the connection it was sent on, for the same computer and not for ever. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class)
class ParkedScreenTest {
    private val context get() = androidx.test.core.app.ApplicationProvider.getApplicationContext<android.app.Application>()
    private val desk = "0123456789abcdef"
    private val capturer = mockk<ScreenCapturerAndroid>(relaxed = true)
    private val sink = CaptureSink()
    private val capture = ScreenCapture(
        capturer, mockk<SurfaceTextureHelper>(relaxed = true), StaticRefinement(100, 5, { _, _ -> }, {}, {}), sink, 1080, 2400, 60, 1920,
    )

    @Before fun here() {
        ParkedScreen.teardown = { it.run() }
        // The name comes from the running app, which is there only when another test of this process made one.
        mockkObject(DeskNames)
        every { DeskNames.of(any()) } returns "desk"
    }

    @After fun clear() {
        ParkedScreen.drop(desk)
        unmockkObject(DeskNames)
    }

    private fun pass(ms: Long) = ShadowLooper.idleMainLooper(ms, java.util.concurrent.TimeUnit.MILLISECONDS)

    @Test
    fun theSameComputerCarriesOnWithTheRunningCapture() {
        assertTrue(ParkedScreen.park(context, desk, capture))
        assertTrue(ParkedScreen.holds(desk))
        assertNull("another computer never gets it", ParkedScreen.take("another"))
        assertSame(capture, ParkedScreen.take(desk))
        pass(ParkedScreen.KEEP_MS * 2)
        verify(exactly = 0) { capturer.stopCapture() } // it is the new peer's now: the old deadline does not end it
    }

    @Test
    fun itEndsWhenTheConnectionDoesNotComeBack() {
        ParkedScreen.park(context, desk, capture)
        pass(ParkedScreen.KEEP_MS - 1_000)
        assertTrue(ParkedScreen.holds(desk))
        pass(2_000)
        assertFalse(ParkedScreen.holds(desk))
        verify(exactly = 1) { capturer.stopCapture() }
    }

    @Test
    fun aComputerThatIsBackButDoesNotAskIsNotWaitedFor() {
        ParkedScreen.park(context, desk, capture)
        ParkedScreen.connected(desk)
        pass(ParkedScreen.ASK_MS / 2)
        ParkedScreen.linkLost(desk) // it dropped again: the long wait starts over
        pass(ParkedScreen.ASK_MS)
        assertTrue(ParkedScreen.holds(desk))
        ParkedScreen.connected(desk)
        pass(ParkedScreen.ASK_MS + 100)
        assertFalse(ParkedScreen.holds(desk))
    }

    @Test
    fun failedReconnectsDoNotKeepTheScreenCapturedForEver() {
        ParkedScreen.park(context, desk, capture)
        // A computer that was switched off: every failed try ends in linkLost, and none may start the wait over.
        repeat(6) { pass(ParkedScreen.KEEP_MS / 5); ParkedScreen.linkLost(desk) }
        assertFalse(ParkedScreen.holds(desk))
        verify(exactly = 1) { capturer.stopCapture() }
    }

    @Test
    fun aCaptureAndroidEndedIsNeverHandedOn() {
        sink.projectionStopped()
        assertFalse(ParkedScreen.park(context, desk, capture))
        assertFalse(ParkedScreen.holds(desk))
    }

    @Test
    fun androidEndingItWhileItWaitsEndsTheShare() {
        ParkedScreen.park(context, desk, capture)
        sink.projectionStopped()
        assertFalse(ParkedScreen.holds(desk))
        assertNull(ParkedScreen.take(desk))
    }

    @Test
    fun framesGoOnlyToThePeerThatHasTheCapture() {
        val old = mockk<CapturerObserver>(relaxed = true)
        val new = mockk<CapturerObserver>(relaxed = true)
        val frame = mockk<VideoFrame>(relaxed = true)
        sink.switchTo(old, running = false)
        sink.onFrameCaptured(frame)
        sink.switchTo(null, running = false)
        sink.onFrameCaptured(frame)
        sink.switchTo(new, running = true)
        sink.onFrameCaptured(frame)
        verify(exactly = 1) { old.onFrameCaptured(any()) }
        verify(exactly = 1) { old.onCapturerStopped() }
        verify(exactly = 1) { new.onCapturerStarted(true) }
        verify(exactly = 1) { new.onFrameCaptured(any()) }
    }
}
