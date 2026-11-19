/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.findmyphone

import android.app.NotificationManager
import android.content.Context
import android.os.Build
import androidx.activity.ComponentActivity
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.test.core.app.ApplicationProvider
import io.mockk.every
import io.mockk.mockk
import org.desklink.mobile.Device
import org.desklink.mobile.NetworkPacket
import org.desklink.mobile.ui.compose.DeskLinkDarkTheme
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import java.io.File

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w412dp-h900dp-xxhdpi")
class RingScreenTest {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()

    @After fun clean() = RingState.end("d")

    @Test fun theScreenNamesTheComputerAndBothButtonsEndTheRing() {
        val log = mutableListOf<String>()
        compose.setContent { DeskLinkDarkTheme(compose.activity) { RingScreen("arch-desk", { log += "stop" }, { log += "found" }, reduced = false) } }
        compose.onNodeWithText("Ringing from arch-desk").assertIsDisplayed()
        compose.onNodeWithText("Stop ringing").performClick()
        compose.onNodeWithText("Found it").performClick()
        assertEquals(listOf("stop", "found"), log)
    }

    @Test fun reducedMotionDrawsTheSameScreenStill() {
        compose.setContent { DeskLinkDarkTheme(compose.activity) { RingScreen("arch-desk", {}, {}, reduced = true) } }
        compose.onNodeWithText("Ringing from arch-desk").assertIsDisplayed()
        compose.mainClock.advanceTimeBy(5_000) // would loop forever if the rings were animating
        compose.onNodeWithText("Stop ringing").assertIsDisplayed()
    }

    @Test fun inFrontOrBeforeAndroid10ItIsTheScreenOtherwiseAHeadsUpNotification() {
        assertEquals(RingRules.Display.ACTIVITY, RingRules.display(Build.VERSION_CODES.UPSIDE_DOWN_CAKE, appInFront = true))
        assertEquals(RingRules.Display.NOTIFICATION, RingRules.display(Build.VERSION_CODES.UPSIDE_DOWN_CAKE, appInFront = false))
        assertEquals(RingRules.Display.ACTIVITY, RingRules.display(Build.VERSION_CODES.P, appInFront = false))
    }

    @Test fun theScreenIsNotExportedAndNoFullScreenIntentIsDeclared() {
        val manifest = listOf(File("src/main/AndroidManifest.xml"), File("desklink-mobile/src/main/AndroidManifest.xml")).first { it.exists() }.readText()
        val activity = manifest.substringAfter("plugins.findmyphone.FindMyPhoneActivity").substringBefore("/>")
        assertTrue("FindMyPhoneActivity is not exported: $activity", "android:exported=\"false\"" in activity)
        assertTrue("USE_FULL_SCREEN_INTENT" !in manifest)
    }

    @Test fun anOpenedScreenWithNothingRingingClosesAtOnce() {
        val activity = Robolectric.buildActivity(FindMyPhoneActivity::class.java, FindMyPhoneActivity.intent(ApplicationProvider.getApplicationContext(), "d")).create().get()
        assertTrue(activity.isFinishing)
    }

    @Test fun aRingRequestPostsAnAlarmNotificationWithStopAndTheEndOfTheRingClearsItAndTheState() {
        val app = ApplicationProvider.getApplicationContext<Context>()
        val plugin = FindMyPhonePlugin()
        plugin.setContext(app, mockk<Device>(relaxed = true) { every { deviceId } returns "d" })
        assertTrue(plugin.onCreate())
        plugin.onPacketReceived(NetworkPacket("desklink.findmyphone.request"))
        assertEquals("d", RingState.active.value)
        val notification = shadowOf(app.getSystemService(NotificationManager::class.java)).allNotifications.single()
        assertEquals(android.app.Notification.CATEGORY_ALARM, notification.category)
        assertEquals("Stop ringing", notification.actions.single().title.toString())
        plugin.stopPlaying()
        assertNull("Stop ends the ring state, so the screen closes", RingState.active.value)
        plugin.onDestroy()
        assertTrue(shadowOf(app.getSystemService(NotificationManager::class.java)).allNotifications.isEmpty())
    }

    @Test fun anotherComputersPluginGoingAwayDoesNotEndThisRing() {
        RingState.begin("d")
        RingState.end("other")
        assertEquals("d", RingState.active.value)
    }
}
