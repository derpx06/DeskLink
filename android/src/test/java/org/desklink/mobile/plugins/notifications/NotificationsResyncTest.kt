/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notifications

import android.app.Application
import androidx.test.core.app.ApplicationProvider
import io.mockk.every
import io.mockk.mockk
import io.mockk.verify
import org.desklink.mobile.Device
import org.desklink.mobile.NetworkPacket
import org.desklink.mobile.protocol.desklinkv9.DeskLinkProtocol
import org.desklink.mobile.webrtc.SyncDigest
import org.json.JSONObject
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

/** A reconnect where the desk already holds this exact set sends nothing: no snapshot, no bodies, no icons. */
@RunWith(RobolectricTestRunner::class)
class NotificationsResyncTest {
    private val app = ApplicationProvider.getApplicationContext<Application>()

    @Test
    fun anUnchangedSetIsNotSentAgainOnReconnect() {
        val digest = SyncDigest { "me" }
        val device = mockk<Device>(relaxed = true) {
            every { deviceId } returns "desk-resync-1"
            every { sync } returns digest
        }
        // The rev the desk echoes is the one it was sent: the set's rev with the access suffix.
        val access = if (NotificationReceiver.hasReadNotificationsPermission(app)) "+a" else "-a"
        digest.onHave(NetworkPacket(DeskLinkProtocol.PACKET_TYPE_SYNC_HAVE).apply {
            this["peerInstance"] = "me"
            this["have"] = JSONObject().put(SyncDigest.NOTIFICATIONS, NotificationsPlugin.snapshotRev(emptyList()) + access)
        })
        NotificationsPlugin().apply { setContext(app, device) }.sendCurrentNotifications(emptyArray(), resync = true)
        verify(exactly = 0) { device.sendSnapshot(any(), any(), any(), any()) }
        verify(exactly = 0) { device.sendPacket(any()) }
    }
}
