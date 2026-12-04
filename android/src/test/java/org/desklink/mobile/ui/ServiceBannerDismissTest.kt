/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui

import android.content.Context
import androidx.activity.ComponentActivity
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.assertIsDisplayed
import org.desklink.mobile.helpers.ServiceWatchdog
import org.desklink.mobile.ui.compose.DeskLinkFixedTheme
import org.desklink.mobile.ui.compose.screen.home.ServiceStoppingBanner
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** "Background keeps stopping": Not now removes the card at once, and it stays away (also in a new composition) until the next stop. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w412dp-h900dp-xxhdpi")
class ServiceBannerDismissTest {
    @get:Rule
    val compose = createAndroidComposeRule<ComponentActivity>()

    private fun stops(vararg at: Long) {
        compose.activity.getSharedPreferences("service_watchdog", Context.MODE_PRIVATE).edit().clear().putString("stops", at.joinToString(",")).apply()
    }

    @Before fun twoStopsThisWeek() = stops(System.currentTimeMillis() - 1_000, System.currentTimeMillis() - 2_000)

    private fun show() = compose.setContent {
        DeskLinkFixedTheme(compose.activity, false) {
            // The same read as Home's state: due now, re-read when a dismissal bumps the counter.
            val due = remember(ServiceWatchdog.changes.intValue) { ServiceWatchdog.bannerDue(compose.activity) }
            if (due) ServiceStoppingBanner(onFix = {}, onDismiss = { ServiceWatchdog.dismissBanner(compose.activity) })
        }
    }

    @Test fun notNowRemovesTheCardAtOnce() {
        show()
        compose.onNodeWithText("Background keeps stopping").assertIsDisplayed()
        compose.onNodeWithText("Not now").performClick()
        compose.waitForIdle()
        compose.onNodeWithText("Background keeps stopping").assertDoesNotExist()
    }

    @Test fun itStaysGoneAfterARecreateAndComesBackOnTheNextStop() {
        show()
        compose.onNodeWithText("Not now").performClick()
        compose.waitForIdle()
        // A new composition (a recreate, a tab switch) reads the stored answer.
        assertFalse(ServiceWatchdog.bannerDue(compose.activity))
        // The next stop makes it due again.
        val now = System.currentTimeMillis()
        stops(now - 3_000, now - 2_000, now - 1_000)
        assertTrue(ServiceWatchdog.bannerDue(compose.activity))
    }
}
