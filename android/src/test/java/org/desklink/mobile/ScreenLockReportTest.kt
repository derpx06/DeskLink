/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile

import android.app.Application
import android.content.Intent
import androidx.test.core.app.ApplicationProvider
import io.mockk.every
import io.mockk.mockkObject
import io.mockk.unmockkObject
import io.mockk.verify
import org.desklink.mobile.plugins.permissions.PermissionsReporter
import org.junit.After
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.shadows.ShadowLooper

/** At screen off the keyguard is not up yet: a report made at once said "unlocked", and nothing corrected it. */
@RunWith(RobolectricTestRunner::class)
class ScreenLockReportTest {
    private val app = ApplicationProvider.getApplicationContext<Application>()

    @Before
    fun watch() {
        mockkObject(PermissionsReporter)
        every { PermissionsReporter.reportAll() } returns Unit
    }

    @After
    fun unwatch() = unmockkObject(PermissionsReporter)

    @Test
    fun screenOffReportsOnceTheKeyguardIsUp() {
        DeskLinkBroadcastReceiver().onReceive(app, Intent(Intent.ACTION_SCREEN_OFF))
        verify(exactly = 0) { PermissionsReporter.reportAll() }
        ShadowLooper.idleMainLooper(500, java.util.concurrent.TimeUnit.MILLISECONDS)
        verify(exactly = 1) { PermissionsReporter.reportAll() }
    }

    @Test
    fun screenOnReports() {
        DeskLinkBroadcastReceiver().onReceive(app, Intent(Intent.ACTION_SCREEN_ON))
        verify(atLeast = 1) { PermissionsReporter.reportAll() }
    }
}
