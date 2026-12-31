package org.desklink.mobile.plugins.screen

import androidx.activity.ComponentActivity
import androidx.compose.material3.Text
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithText
import io.mockk.every
import io.mockk.mockk
import org.desklink.mobile.Device
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.webrtc.VideoFrame
import org.webrtc.VideoSink
import org.webrtc.VideoTrack

/**
 * "Connecting…" over a picture that is plainly moving, and no control: the link dropped and came back while the viewer
 * stayed open, the device's plugins were rebuilt (it was out of reach for a moment), and both the frames and the screen
 * stayed with the destroyed plugin.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class ScreenViewLiveTest {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()

    private val device = mockk<Device>(relaxed = true) {
        every { deviceId } returns "desk"
        every { name } returns "desk"
    }

    /** As the device loads it: created, then onCreate. */
    private fun plugin() = ScreenControlPlugin().also { it.setContext(compose.activity, device); it.onCreate() }

    private fun track(): Pair<VideoTrack, MutableList<VideoSink>> {
        val sinks = mutableListOf<VideoSink>()
        val track = mockk<VideoTrack>(relaxed = true) {
            every { id() } returns "desk-video"
            every { addSink(any()) } answers { sinks += firstArg<VideoSink>() }
            every { removeSink(any()) } answers { sinks -= firstArg<VideoSink>() }
        }
        return track to sinks
    }

    private fun frame() = mockk<VideoFrame>(relaxed = true) {
        every { rotatedWidth } returns 1920
        every { rotatedHeight } returns 1080
    }

    /** The old plugin goes with the link and a new one is loaded; the renderer attached through the old one stays. */
    private fun reconnect(old: ScreenControlPlugin): Pair<ScreenControlPlugin, MutableList<VideoSink>> {
        old.clearRemoteVideoTrack()
        old.onRemoteSessionEnded()
        old.onDestroy()
        val fresh = plugin()
        val (second, sinks) = track()
        fresh.onRemoteVideoTrack(second)
        fresh.onRemoteScreenRequesting()
        return fresh to sinks
    }

    @Test
    fun `frames after the plugins were rebuilt make the live plugin live`() {
        val old = plugin()
        val renderer = mockk<VideoSink>(relaxed = true)
        old.onRemoteVideoTrack(track().first)
        old.attachRemoteVideoSink(renderer)

        val (fresh, sinks) = reconnect(old)
        sinks.toList().forEach { it.onFrame(frame()) }

        assertTrue("the frames reach the renderer", sinks.isNotEmpty())
        assertTrue("the plugin the screen reads is live", fresh.remoteLive)
        fresh.detachRemoteVideoSink(renderer)
        fresh.onDestroy()
    }

    /** The desk screen reads the plugin through [ScreenControlPlugin.of]: it follows the rebuilt plugin and shows the picture. */
    @Test
    fun `a screen showing the view follows the rebuilt plugin`() {
        val old = plugin()
        val renderer = mockk<VideoSink>(relaxed = true)
        old.onRemoteVideoTrack(track().first)
        old.attachRemoteVideoSink(renderer)
        compose.setContent { Text(if (ScreenControlPlugin.of("desk")?.remoteLive == true) "live" else "connecting") }
        compose.onNodeWithText("connecting").assertExists()

        val (fresh, sinks) = reconnect(old)
        compose.runOnIdle { sinks.toList().forEach { it.onFrame(frame()) } }

        compose.onNodeWithText("live").assertExists()
        fresh.detachRemoteVideoSink(renderer)
        fresh.onDestroy()
    }

    /** A frame still on its way when the computer ended the view must not bring it back: the reason stays on screen. */
    @Test
    fun `a late frame does not revive an ended view`() {
        val plugin = plugin()
        val (track, sinks) = track()
        plugin.onRemoteVideoTrack(track)
        plugin.attachRemoteVideoSink(mockk(relaxed = true))
        plugin.onRemoteScreenRequesting()

        plugin.onRemoteViewFailed("Sessions were ended at the desk")
        sinks.toList().forEach { it.onFrame(frame()) }

        assertFalse(plugin.remoteLive)
        assertEquals("Sessions were ended at the desk", ScreenControlPlugin.latestStatus)

        // Asked anew, its frames count again.
        plugin.onRemoteScreenRequesting()
        sinks.toList().forEach { it.onFrame(frame()) }
        assertTrue(plugin.remoteLive)
    }

    /** Out of reach, a device's plugins unload: the open viewer keeps saying why, or it spins as if connecting for good. */
    @Test
    fun `an unloaded plugin leaves the reason on the screen`() {
        val plugin = plugin()
        plugin.onRemoteScreenRequesting()
        plugin.onRemoteViewFailed("Sharing was stopped at the desk")

        plugin.onDestroy()

        assertEquals("Sharing was stopped at the desk", ScreenControlPlugin.latestStatus)
    }
}
