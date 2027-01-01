/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.capture

import android.Manifest
import android.app.Application
import android.app.Notification
import android.app.NotificationManager
import android.os.Looper
import androidx.test.core.app.ApplicationProvider
import org.desklink.mobile.R
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import java.io.File
import java.util.concurrent.TimeUnit

/** A tablet with floating windows closes the camera and leaves our screen hidden: the picture must not wait unseen. */
@RunWith(RobolectricTestRunner::class)
class CaptureLeftBehindTest {
    @Test
    fun aPictureTakenWhileTheScreenIsLeftBehindIsSaid() {
        val app = ApplicationProvider.getApplicationContext<Application>()
        shadowOf(app).grantPermissions(Manifest.permission.CAMERA, Manifest.permission.POST_NOTIFICATIONS)
        PhoneCapture.request(app, "Desk", CaptureRequest.of("d", "c", "photo", "file")!!)
        val shown = shadowOf(app.getSystemService(NotificationManager::class.java))
        val said = { shown.allNotifications.map { it.extras.getCharSequence(Notification.EXTRA_TEXT).toString() } }
        val screen = Robolectric.buildActivity(CaptureActivity::class.java).create().start().resume()
        assertTrue("its own screen takes the heads-up down", said().isEmpty())

        screen.pause().stop() // the camera covers it
        shadowOf(Looper.getMainLooper()).idleFor(4, TimeUnit.SECONDS)
        assertTrue("nothing is said while the camera is open", said().isEmpty())
        val shot = File(shadowOf(screen.get()).peekNextStartedActivityForResult().intent.clipDataFile(app))
        shot.writeBytes(ByteArray(64))
        shadowOf(Looper.getMainLooper()).idleFor(4, TimeUnit.SECONDS)
        assertEquals(listOf(app.getString(R.string.capture_taken)), said())
        screen.destroy()
    }

    /** A Wi-Fi blip while pages are being scanned: they stay, and are sent when the link is back. */
    @Test
    fun aLostLinkDropsOnlyARequestNobodyOpened() {
        val app = ApplicationProvider.getApplicationContext<Application>()
        shadowOf(app).grantPermissions(Manifest.permission.POST_NOTIFICATIONS) // refused, a request ends at once
        PhoneCapture.request(app, "Desk", CaptureRequest.of("d", "waiting", "scan", "file")!!)
        PhoneCapture.withdrawn(app, "d")
        assertEquals("never opened: gone", null, PhoneCapture.current)

        PhoneCapture.request(app, "Desk", CaptureRequest.of("d", "open", "scan", "file")!!)
        PhoneCapture.opened(app)
        PhoneCapture.withdrawn(app, "d")
        assertEquals("on screen: stays", "open", PhoneCapture.current?.captureId)
        PhoneCapture.cancelledByDesk(app, "d", "open") // the computer still can
        assertEquals(null, PhoneCapture.current)
    }

    /** Camera refused: the page that says so stays, though the computer was told and the request is over. */
    @Test
    fun aRefusedCameraKeepsItsPageOpen() {
        val app = ApplicationProvider.getApplicationContext<Application>()
        shadowOf(app).grantPermissions(Manifest.permission.POST_NOTIFICATIONS) // refused, a request ends at once
        PhoneCapture.request(app, "Desk", CaptureRequest.of("d", "refused", "photo", "file")!!)
        // Drawn only once refused: the spinner of the waiting page runs Robolectric's clock on, past the page's own ten minutes.
        val screen = Robolectric.buildActivity(CaptureActivity::class.java).create().start().resume()
        CaptureActivity::class.java.getDeclaredMethod("denied").apply { isAccessible = true }.invoke(screen.get())
        screen.visible()
        shadowOf(Looper.getMainLooper()).idleFor(11, TimeUnit.MINUTES)
        assertEquals(null, PhoneCapture.current)
        org.junit.Assert.assertFalse(screen.get().isFinishing)
        screen.destroy()
    }

    /** The file the camera was asked to write. */
    private fun android.content.Intent.clipDataFile(app: Application): String {
        val uri = getParcelableExtra(android.provider.MediaStore.EXTRA_OUTPUT, android.net.Uri::class.java)!!
        return File(PhoneCapture.folder(app), uri.lastPathSegment!!.substringAfterLast('/')).path
    }
}
