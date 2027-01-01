/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile

import android.app.Application
import androidx.test.core.app.ApplicationProvider
import io.mockk.every
import io.mockk.mockk
import org.desklink.mobile.backends.lan.LanLink
import org.desklink.mobile.helpers.TrustedDevices
import org.desklink.mobile.protocol.desklinkv9.DeskLinkProtocol
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import java.util.concurrent.CountDownLatch
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit

/** Keys and pointer have a sender of their own: an ordinary packet that is stuck never holds them up. */
@RunWith(RobolectricTestRunner::class)
class InputSenderTest {
    private val app = ApplicationProvider.getApplicationContext<Application>()

    private fun onFailure(run: () -> Unit) = object : Device.SendPacketStatusCallback() {
        override fun onSuccess() = Unit
        override fun onFailure(e: Throwable) = run()
    }

    @Test
    fun `a stuck packet does not hold up input and input keeps its order`() {
        val id = "0123456789abcdef0123456789abcd03"
        TrustedDevices.addTrustedDevice(app, id)
        TrustedDevices.getDeviceSettings(app, id).edit().putString("certificate", QueueAgeTest.CERTIFICATE).putString("deviceName", "Desk").commit()
        val device = Device(app, id)
        val link = mockk<LanLink>(relaxed = true)
        every { link.deviceInfo } returns device.deviceInfo
        val stuck = CountDownLatch(1)
        val release = CountDownLatch(1)
        try {
            assertTrue(device.addLink(link))
            // With WebRTC down both kinds fail at once, each on its own sender's thread.
            device.sendPacket(NetworkPacket(DeskLinkProtocol.PACKET_TYPE_MPRIS_REQUEST), onFailure { stuck.countDown(); release.await() })
            assertTrue(stuck.await(5, TimeUnit.SECONDS))
            val done = LinkedBlockingQueue<Int>()
            for (n in 1..3) device.sendPacket(NetworkPacket(DeskLinkProtocol.PACKET_TYPE_MOUSEPAD_REQUEST), onFailure { done += n })
            assertEquals(listOf<Int?>(1, 2, 3), List(3) { done.poll(5, TimeUnit.SECONDS) })
        } finally {
            release.countDown()
            device.removeLink(link)
            TrustedDevices.removeTrustedDevice(app, id)
        }
    }
}
