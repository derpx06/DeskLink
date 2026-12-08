/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notifications

import android.app.Application
import android.app.Notification
import android.os.Process
import android.service.notification.StatusBarNotification
import androidx.test.core.app.ApplicationProvider
import io.mockk.every
import io.mockk.mockk
import io.mockk.verify
import org.desklink.mobile.Device
import org.desklink.mobile.webrtc.SyncDigest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

/** A reconnect that sends nothing (the desk holds the set) still leaves a new plugin able to dismiss what the desk shows. */
@RunWith(RobolectricTestRunner::class)
class NotificationsRefillTest {
    private val app = ApplicationProvider.getApplicationContext<Application>()

    @Test
    fun anUnchangedResyncStillRefillsWhatTheDeskMayDismiss() {
        val digest = mockk<SyncDigest> { every { shouldSend(any(), any()) } returns false }
        val device = mockk<Device>(relaxed = true) {
            every { deviceId } returns "desk-refill-1"
            every { sync } returns digest
        }
        val p = NotificationsPlugin().apply { setContext(app, device) }
        val db = AppDatabase.getInstance(app).also { it.preload() }
        NotificationsPlugin::class.java.getDeclaredField("appDatabase").apply { isAccessible = true }.set(p, db)
        val sbn = StatusBarNotification(
            "com.example", "com.example", 1, null, 1000, 1, 0, Notification(), Process.myUserHandle(), 0L,
        )
        p.sendCurrentNotifications(arrayOf(sbn), resync = true)
        assertEquals(1, p.currentNotifications.size)
        verify(exactly = 0) { device.sendSnapshot(any(), any(), any(), any()) }
        verify(exactly = 0) { device.sendPacket(any(), any()) }
        assertTrue(digest.shouldSend(SyncDigest.NOTIFICATIONS, "x") == false)
    }

    /** An app switched off while the desk shows its card: the card's removal still reaches the desk (NOTIF-1a). */
    @Test
    fun aDisabledAppsRemovalStillCancelsWhatTheDeskShows() {
        val device = mockk<Device>(relaxed = true) { every { deviceId } returns "desk-refill-2" }
        val p = NotificationsPlugin().apply { setContext(app, device) }
        val db = AppDatabase.getInstance(app).also { it.preload() }
        NotificationsPlugin::class.java.getDeclaredField("appDatabase").apply { isAccessible = true }.set(p, db)
        val sbn = StatusBarNotification(
            "com.example.off", "com.example.off", 7, null, 1000, 1, 0, Notification(), Process.myUserHandle(), 0L,
        )
        NotificationsPlugin::class.java.getDeclaredField("mainHandler").apply { isAccessible = true }
            .set(p, android.os.Handler(android.os.Looper.getMainLooper()))
        db.setEnabled("com.example.off", false)
        val key = sbn.key
        p.currentNotifications.add(key)
        p.onNotificationRemoved(sbn)
        verify { device.sendPacket(match { it.getBoolean("isCancel") && it.getString("id") == key }) }
    }
}
