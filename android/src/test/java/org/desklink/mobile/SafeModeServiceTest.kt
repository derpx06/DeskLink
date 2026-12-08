/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile

import android.app.Application
import android.app.Notification
import androidx.test.core.app.ApplicationProvider
import org.desklink.mobile.helpers.CrashLoop
import org.junit.After
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner

/**
 * A4: in safe mode onCreate returns before the application instance is set, and the foreground notification read it:
 * startForeground threw (swallowed), so a startForegroundService start was never answered and Android crashed the app.
 */
@RunWith(RobolectricTestRunner::class)
class SafeModeServiceTest {
    private val app = ApplicationProvider.getApplicationContext<Application>()

    @After
    fun tearDown() {
        CrashLoop.clear(app)
    }

    @Test
    fun `the foreground notification is built in safe mode`() {
        val now = System.currentTimeMillis()
        repeat(CrashLoop.LIMIT) { CrashLoop.recordCrash(app, now) }
        val controller = Robolectric.buildService(BackgroundService::class.java).create()
        assertNull("created in safe mode", BackgroundService.instance)
        val build = BackgroundService::class.java.getDeclaredMethod("createForegroundNotification").apply { isAccessible = true }
        assertNotNull(build.invoke(controller.get()) as Notification)
        controller.destroy()
    }
}
