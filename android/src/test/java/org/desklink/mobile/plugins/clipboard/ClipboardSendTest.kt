/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.clipboard

import android.app.Application
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.os.Looper
import androidx.test.core.app.ApplicationProvider
import io.mockk.every
import io.mockk.mockk
import org.desklink.mobile.DeskLinkApplication
import org.desklink.mobile.Device
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

@RunWith(RobolectricTestRunner::class)
class ClipboardSendTest {
    private val app = ApplicationProvider.getApplicationContext<Application>()

    @Test
    fun aBurstOfCopiesIsPacedToOneEveryHalfSecond() {
        assertEquals(0L, ClipboardListener.SendPacing.waitMs(0, 10_000))
        assertEquals(400L, ClipboardListener.SendPacing.waitMs(10_000, 10_100))
        assertEquals(0L, ClipboardListener.SendPacing.waitMs(10_000, 10_600))
    }

    @Test
    fun theStatusLineSaysWhyNothingWasSent() {
        assertEquals(ClipboardStatus.Why.SHARING_OFF, ClipboardStatus.why(sharingOn = false, connected = true))
        assertEquals(ClipboardStatus.Why.NOT_CONNECTED, ClipboardStatus.why(true, false))
        assertEquals(ClipboardStatus.Why.OK, ClipboardStatus.why(true, true))
        ClipboardStatus.sent(app, "d", now = 1234L)
        assertEquals(1234L, ClipboardStatus.lastSent(app, "d"))
    }

    @Test
    fun tappingSendReadsTheClipboardInTheFocusedActivityAndSendsIt() {
        val cm = app.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
        cm.setPrimaryClip(ClipData.newPlainText("t", "hello from the phone"))
        val got = CountDownLatch(1)
        var text: String? = null
        val observer = object : ClipboardListener.ClipboardObserver {
            override fun clipboardChanged(content: String, copiedAt: Long) {
                text = content
                got.countDown()
            }
        }
        val listener = ClipboardListener.instance(app)
        listener.registerObserver(observer)
        // A computer that takes it; with none, the screen says so and reads nothing.
        val devices = DeskLinkApplication.getInstance().devices
        val desk = mockk<Device>(relaxed = true)
        every { desk.isPaired } returns true
        every { desk.hasActiveWebRtcFeatureTransport } returns true
        every { desk.getPlugin(ClipboardPlugin::class.java) } returns ClipboardPlugin()
        devices["taker"] = desk
        try {
            val controller = Robolectric.buildActivity(ClipboardFloatingActivity::class.java, ClipboardFloatingActivity.getIntent(app, true)).setup()
            controller.get().onWindowFocusChanged(true) // the activity has focus: Android lets it read
            shadowOf(Looper.getMainLooper()).idle()
            assertTrue("sent within a few seconds", got.await(5, TimeUnit.SECONDS))
            assertEquals("hello from the phone", text)
            assertNotNull(listener.currentContent)
        } finally {
            devices.remove("taker")
            listener.removeObserver(observer)
        }
    }

    /** Asked for with no computer to take it: the clipboard is left alone and the reason is told. */
    @Test
    fun tappingSendWithNoComputerSaysSoAndSendsNothing() {
        DeskLinkApplication.getInstance().devices.clear()
        val controller = Robolectric.buildActivity(ClipboardFloatingActivity::class.java, ClipboardFloatingActivity.getIntent(app, true)).setup()
        controller.get().onWindowFocusChanged(true)
        shadowOf(Looper.getMainLooper()).idle()
        val said = org.robolectric.shadows.ShadowToast.getTextOfLatestToast()
        assertEquals(ClipboardPlugin.noTaker(app), said)
        assertTrue(controller.get().isFinishing)
    }
}
