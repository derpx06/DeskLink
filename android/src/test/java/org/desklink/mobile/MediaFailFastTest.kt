/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile

import android.app.Application
import androidx.test.core.app.ApplicationProvider
import org.desklink.mobile.helpers.TrustedDevices
import org.desklink.mobile.protocol.desklinkv9.DeskLinkProtocol
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

/** MEDIA-8: a media tap with no link is refused at once, never queued to replay on reconnect. */
@RunWith(RobolectricTestRunner::class)
class MediaFailFastTest {
    private val app = ApplicationProvider.getApplicationContext<Application>()

    @Test
    fun `a media request with WebRTC down fails at once instead of queueing`() {
        val id = "0123456789abcdef0123456789abcd02"
        TrustedDevices.addTrustedDevice(app, id)
        TrustedDevices.getDeviceSettings(app, id).edit().putString("certificate", QueueAgeTest.CERTIFICATE).putString("deviceName", "Desk").commit()
        val device = Device(app, id)
        val failures = mutableListOf<Throwable>()
        val cb = object : Device.SendPacketStatusCallback() {
            override fun onSuccess() = Unit
            override fun onFailure(e: Throwable) { failures += e }
        }
        assertFalse(device.sendPacketBlocking(NetworkPacket(DeskLinkProtocol.PACKET_TYPE_MPRIS_REQUEST), cb))
        assertEquals(1, failures.size)
        TrustedDevices.removeTrustedDevice(app, id)
    }
}
