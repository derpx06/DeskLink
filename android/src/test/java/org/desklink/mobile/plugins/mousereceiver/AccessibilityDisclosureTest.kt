/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.mousereceiver

import android.app.Application
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.test.core.app.ApplicationProvider
import org.desklink.mobile.R
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * Nobody is sent to Accessibility settings before they have read what the service can see and agreed. The dialogs are the app's
 * Compose ones now (the same buttons and words as the AlertDialogs they replaced), so they are driven through the compose tree.
 */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w412dp-h900dp-xxhdpi")
class AccessibilityDisclosureTest {
    private val app = ApplicationProvider.getApplicationContext<Application>()
    @get:Rule val compose = createAndroidComposeRule<AccessibilitySetupActivity>()

    @Before
    fun fresh() {
        app.getSharedPreferences("accessibility_disclosure", 0).edit().clear().commit()
    }

    @Test
    fun theFirstThingShownIsTheDisclosureWithAgreeAndNoThanks() {
        compose.waitForIdle()
        val text = app.getString(R.string.accessibility_disclosure_body)
        assertTrue("says what it can see", "see what is on this device" in text)
        compose.onNodeWithText(app.getString(R.string.accessibility_disclosure_title)).assertIsDisplayed()
        compose.onNodeWithText(app.getString(R.string.accessibility_disclosure_agree)).assertIsDisplayed()
        compose.onNodeWithText("No thanks").assertIsDisplayed()
        assertFalse("the settings are not offered yet", AccessibilitySetupActivity.disclosureAccepted(app))
    }

    @Test
    fun agreeingRecordsConsentAndOnlyThenOffersTheSettings() {
        compose.mainClock.advanceTimeBy(500) // Agree is armed after 400 ms
        compose.onNodeWithText(app.getString(R.string.accessibility_disclosure_agree)).performClick()
        compose.waitForIdle()
        assertTrue(AccessibilitySetupActivity.disclosureAccepted(app))
        compose.onNodeWithText(app.getString(R.string.accessibility_setup_open)).assertIsDisplayed()
        // The payment-app sentence is part of the steps, in the owner's honest words.
        compose.onNodeWithText("payment and banking apps refuse to run", substring = true).assertIsDisplayed()
    }

    @Test
    fun sayingNoThanksFinishesWithoutConsent() {
        compose.onNodeWithText("No thanks").performClick()
        compose.waitForIdle()
        assertTrue(compose.activity.isFinishing)
        assertFalse(AccessibilitySetupActivity.disclosureAccepted(app))
    }
}
