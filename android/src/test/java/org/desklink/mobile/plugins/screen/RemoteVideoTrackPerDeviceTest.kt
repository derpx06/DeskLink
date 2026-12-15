/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.screen

import android.app.Application
import androidx.test.core.app.ApplicationProvider
import io.mockk.every
import io.mockk.mockk
import io.mockk.verify
import org.desklink.mobile.Device
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.webrtc.VideoSink
import org.webrtc.VideoTrack

/** A phone paired with two computers keeps each one's picture to itself (the track used to be one field for the whole app). */
@RunWith(RobolectricTestRunner::class)
class RemoteVideoTrackPerDeviceTest {
    private val app = ApplicationProvider.getApplicationContext<Application>()

    private fun plugin(id: String): ScreenControlPlugin {
        val device = mockk<Device>(relaxed = true)
        every { device.deviceId } returns id
        every { device.name } returns id
        return ScreenControlPlugin().also { it.setContext(app, device) }
    }

    @Test
    fun aSecondComputersTrackNeitherTakesNorBlanksTheFirstOnesPicture() {
        val a = plugin("desk-a-video")
        val b = plugin("desk-b-video")
        val trackA = mockk<VideoTrack>(relaxed = true)
        val trackB = mockk<VideoTrack>(relaxed = true)
        val viewerA = mockk<VideoSink>(relaxed = true)

        a.onRemoteVideoTrack(trackA)
        a.attachRemoteVideoSink(viewerA)
        verify(exactly = 1) { trackA.addSink(any()) }

        // The other computer's track arrives: A's renderer stays on A's track.
        b.onRemoteVideoTrack(trackB)
        verify(exactly = 0) { trackA.removeSink(any()) }
        verify(exactly = 0) { trackB.addSink(any()) }

        // The other computer's peer closes: A's picture is untouched.
        b.clearRemoteVideoTrack()
        verify(exactly = 0) { trackA.removeSink(any()) }

        // A's own peer closing takes its renderer off.
        a.clearRemoteVideoTrack()
        verify(exactly = 1) { trackA.removeSink(any()) }
        a.detachRemoteVideoSink(viewerA)
    }
}
