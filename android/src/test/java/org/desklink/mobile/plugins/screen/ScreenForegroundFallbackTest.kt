/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.screen

import android.content.pm.ServiceInfo.FOREGROUND_SERVICE_TYPE_CONNECTED_DEVICE
import android.content.pm.ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import java.io.File

/** Started with startForegroundService, the capture service must enter the foreground even when the share is refused, or Android kills the app. */
@RunWith(RobolectricTestRunner::class)
class ScreenForegroundFallbackTest {
    @Test
    fun aRefusedProjectionStillEntersTheForegroundBeforeStopping() {
        val tried = mutableListOf<Int>()
        val ok = PhoneScreenCaptureService.enterForeground { type ->
            tried += type
            if (type == FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION) throw SecurityException("the grant has lapsed")
        }
        assertFalse(ok)
        assertEquals(listOf(FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION, FOREGROUND_SERVICE_TYPE_CONNECTED_DEVICE), tried)
    }

    @Test
    fun anAllowedProjectionGoesOn() {
        val tried = mutableListOf<Int>()
        assertTrue(PhoneScreenCaptureService.enterForeground { tried += it })
        assertEquals(listOf(FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION), tried)
    }

    /** A type the manifest does not declare for the service is itself refused (API 34+). */
    @Test
    fun theFallbackTypeIsDeclaredForTheService() {
        val entry = File("src/main/AndroidManifest.xml").readText()
            .substringAfter("plugins.screen.PhoneScreenCaptureService\"").substringBefore("/>")
        assertTrue(entry, Regex("foregroundServiceType=\"[^\"]*connectedDevice").containsMatchIn(entry))
    }
}
