/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notifications

import android.app.Application
import android.content.ComponentName
import android.provider.Settings
import androidx.test.core.app.ApplicationProvider
import io.mockk.every
import io.mockk.mockk
import org.desklink.mobile.Device
import org.desklink.mobile.NetworkPacket
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

/** Notification access taken away while linked: the desk kept showing the old notifications. */
@RunWith(RobolectricTestRunner::class)
class NotificationAccessRevokedTest {
    private val app = ApplicationProvider.getApplicationContext<Application>()
    private val sent = mutableListOf<NetworkPacket>()
    private val device = mockk<Device>(relaxed = true) {
        every { deviceId } returns "desk-revoked-1"
        every { sendPacket(any()) } answers { sent += firstArg<NetworkPacket>() }
    }

    private fun access(on: Boolean) {
        val listener = ComponentName(app, NotificationReceiver::class.java).flattenToString()
        Settings.Secure.putString(app.contentResolver, "enabled_notification_listeners", if (on) listener else "")
    }

    @After
    fun off() = access(false)

    @Test
    fun accessTakenAwayClearsTheDeskAndSaysSo() {
        access(false)
        NotificationsPlugin().apply { setContext(app, device) }.onListenerDisconnected()
        val snapshot = sent.single()
        assertTrue(snapshot.getBoolean("snapshot"))
        assertFalse(snapshot.getBoolean("accessGranted", true))
        assertEquals(0, snapshot.getJSONArray("ids")!!.length())
    }

    @Test
    fun aMomentaryUnbindSendsNothing() {
        access(true)
        assertTrue(NotificationReceiver.hasReadNotificationsPermission(app))
        NotificationsPlugin().apply { setContext(app, device) }.onListenerDisconnected()
        assertTrue(sent.isEmpty())
    }
}
