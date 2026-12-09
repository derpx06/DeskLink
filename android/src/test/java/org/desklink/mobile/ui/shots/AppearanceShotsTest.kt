/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.shots

import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.performSemanticsAction
import androidx.activity.ComponentActivity
import androidx.preference.PreferenceManager
import org.desklink.mobile.ui.compose.AccentTheme
import org.desklink.mobile.ui.compose.DeskLinkFixedTheme
import org.desklink.mobile.ui.compose.REDUCE_MOTION_KEY
import org.desklink.mobile.ui.compose.screen.onboarding.OnboardingScreen
import org.desklink.mobile.ui.compose.screen.settings.AppearancePage
import org.desklink.mobile.ui.compose.screen.settings.SettingsActions
import org.desklink.mobile.ui.compose.screen.settings.SettingsColumn
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

private val noop = SettingsActions(onPhoneClipboard = {}, onPhoneNotifications = {}, onDeskSetting = { _, _ -> }, onPhoneMedia = {}, onUnpair = {}, onEncryptionInfo = {}, onRecreate = {}, onMessage = {})

/** Settings > Appearance and the welcome in every accent colour (blue is the default), light and dark: `<form>-appearance-<accent>-<theme>.png`. */
@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w360dp-h900dp-xhdpi")
class AccentShots : ShotTest() {
    override val form = "p360"

    private fun accent(a: AccentTheme) {
        AccentTheme.set(compose.activity, a)
        shoot("appearance-${a.key}") { SettingsColumn("Appearance", {}, subtitle = "Theme and accent colour", flat = true) { AppearancePage(noop) } }
    }

    @Test fun blue() = accent(AccentTheme.BLUE)
    @Test fun teal() = accent(AccentTheme.TEAL)
    @Test fun violet() = accent(AccentTheme.VIOLET)
    @Test fun rose() = accent(AccentTheme.ROSE)
    @Test fun amber() = accent(AccentTheme.AMBER)
    @Test fun green() = accent(AccentTheme.GREEN)

    @Test fun welcomeInRose() {
        AccentTheme.set(compose.activity, AccentTheme.ROSE)
        shoot("welcome-rose") { OnboardingScreen(paired = false, onPair = {}, onSkip = {}) }
    }
}

/** What the page writes: the accent, the theme and reduce motion each land in the preferences, and the swatches are named. */
@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w360dp-h900dp-xhdpi")
class AppearancePageBehaviourTest {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()

    private fun open() = compose.setContent { DeskLinkFixedTheme(compose.activity, true) { AppearancePage(noop) } }
    private val prefs get() = PreferenceManager.getDefaultSharedPreferences(compose.activity)

    @Test fun aSwatchChoosesTheAccent() {
        open()
        compose.onNodeWithContentDescription("Teal").performSemanticsAction(SemanticsActions.OnClick)
        assertEquals(AccentTheme.TEAL, AccentTheme.get(compose.activity))
    }

    @Test fun theThemeButtonsWriteThePreference() {
        open()
        compose.onNodeWithText("Dark").performSemanticsAction(SemanticsActions.OnClick)
        assertEquals("dark", prefs.getString("theme_pref", null))
        compose.onNodeWithText("System").performSemanticsAction(SemanticsActions.OnClick)
        assertEquals("default", prefs.getString("theme_pref", null))
    }

    @Test fun reduceMotionIsOffUntilTurnedOn() {
        open()
        assertTrue(!prefs.getBoolean(REDUCE_MOTION_KEY, false))
        compose.onNodeWithText("Reduce motion").performClick()
        assertTrue(prefs.getBoolean(REDUCE_MOTION_KEY, false))
    }

    @Test fun wallpaperColoursAreOffByDefault() {
        open()
        assertTrue(!prefs.getBoolean("dynamic_colors", false))
    }
}
