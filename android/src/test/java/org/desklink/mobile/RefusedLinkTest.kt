/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile

import androidx.test.core.app.ApplicationProvider
import io.mockk.every
import io.mockk.mockk
import io.mockk.verify
import org.desklink.mobile.backends.lan.LanLink
import org.junit.Assert.assertNull
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

/**
 * A6: a link Device.addLink refused (its certificate is not the pairing record's) was still registered as the bootstrap
 * session, replacing the healthy link's transport, and its claimed instanceId could drop the live WebRTC peer.
 */
@RunWith(RobolectricTestRunner::class)
class RefusedLinkTest {
    @Test
    fun `a refused link never registers a session nor changes the instance id`() {
        val app = ApplicationProvider.getApplicationContext<DeskLinkApplication>()
        val id = "0123456789abcdef0123456789abcd02"
        val device = mockk<Device>(relaxed = true)
        every { device.deviceId } returns id
        every { device.addLink(any()) } returns false
        val link = mockk<LanLink>(relaxed = true)
        every { link.deviceId } returns id
        app.devices[id] = device
        try {
            app.connectionListener.onConnectionReceived(link)
            assertNull("no session for a refused link", app.sessionManager.currentBinding(id))
            verify(exactly = 0) { device.peerInstanceId = any() }
        } finally {
            app.devices.remove(id)
        }
    }
}
