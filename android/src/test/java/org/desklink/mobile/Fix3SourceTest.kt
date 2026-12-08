/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile

import java.io.File
import org.junit.Assert.assertTrue
import org.junit.Test

/** Source pins for round-3 fixes that have no JVM seam (each names its audit id). */
class Fix3SourceTest {
    private fun src(path: String) = File("src/main/java/org/desklink/mobile/$path").readText()

    @Test
    fun desksScreen2_aReleaseSentWhileTheLinkWasNotReadyIsOwedToTheNextFeatureReady() {
        val c = src("webrtc/WebRtcSessionCoordinator.kt")
        assertTrue("owedRelease = it" in c)
        assertTrue(c.substringAfter("private fun completeFeatureReadyLocked").substringBefore("device.onFeatureReady()").contains("sendReleaseLocked(owed)"))
    }

    @Test
    fun shell1_everyWidgetIsRedrawnBySystemEvery30MinutesAndByTheWatchdogAlarm() {
        File("src/main/res/xml").listFiles { f -> f.name.endsWith("_info.xml") && f.readText().contains("appwidget-provider") }!!.forEach {
            assertTrue("${it.name} redraws every 30 minutes", "updatePeriodMillis=\"1800000\"" in it.readText())
        }
        assertTrue("DeskWidgets.updateAll" in src("helpers/ServiceWatchdog.kt").substringAfter("class ServiceWatchdogReceiver"))
    }

    @Test
    fun shell9_aRefusedForegroundStartIsNotReportedAsAStop() {
        val b = src("BackgroundService.kt")
        assertTrue("val wasInitialized = initialized && foregroundStarted" in b)
        assertTrue(b.indexOf("foregroundStarted = true") > b.indexOf("startForeground(FOREGROUND_NOTIFICATION_ID, createForegroundNotification())\n        }"))
    }

    @Test
    fun surfaces2_theOldWidgetsClipboardButtonGoesThroughTheLiveGate() {
        val w = src("ui/surfaces/DeskWidgetProvider.kt")
        assertTrue("WidgetAction.CLIPBOARD" in w)
        assertTrue("ClipboardFloatingActivity.getIntent" !in w)
    }
}
