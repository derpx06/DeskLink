/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.shots

import androidx.activity.ComponentActivity
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performTextReplacement
import androidx.compose.ui.test.performClick
import androidx.preference.PreferenceManager
import org.desklink.mobile.ui.compose.AccentChoice
import org.desklink.mobile.ui.compose.AccentTheme
import org.desklink.mobile.ui.compose.DeskLinkFixedTheme
import org.desklink.mobile.ui.compose.screen.settings.AccentPickerContent
import org.desklink.mobile.ui.compose.screen.settings.AppearancePage
import org.desklink.mobile.ui.compose.screen.settings.SettingsColumn
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

private val noopActions = org.desklink.mobile.ui.compose.screen.settings.SettingsActions(onPhoneClipboard = {}, onPhoneNotifications = {}, onDeskSetting = { _, _ -> }, onPhoneMedia = {}, onUnpair = {}, onEncryptionInfo = {}, onRecreate = {}, onMessage = {})

private fun ShotTest.shootPage() {
    shoot("appearance-custom") { SettingsColumn("Appearance", {}, subtitle = "Theme and accent colour", flat = true, wide = true) { AppearancePage(noopActions) } }
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w412dp-h900dp-xhdpi")
class AccentCustomPhoneShots : ShotTest() {
    override val form = "accent-p412"
    @Test fun page() { AccentChoice.set(compose.activity, AccentChoice(null, 0xFFE6B800.toInt())); shootPage() }
    @Test fun sheet() {
        shoot("sheet") { AccentPickerContent(0xFF3A7BFF.toInt(), {}, {}) }
    }
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w412dp-h900dp-xhdpi")
class AccentCustomLargeFontShots : ShotTest() {
    override val form = "accent-p412-f2"
    @Before fun fontScale() = RuntimeEnvironment.setFontScale(2.0f)
    @Test fun page() { AccentChoice.set(compose.activity, AccentChoice(null, 0xFFE6B800.toInt())); shootPage() }
    @Test fun sheet() { shoot("sheet") { AccentPickerContent(0xFF3A7BFF.toInt(), {}, {}) } }
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w1100dp-h800dp-mdpi")
class AccentCustomTabletShots : ShotTest() {
    override val form = "accent-t1100"
    @Test fun page() { AccentChoice.set(compose.activity, AccentChoice(null, 0xFFE6B800.toInt())); shootPage() }
    @Test fun presetPage() { AccentChoice.set(compose.activity, AccentChoice(AccentTheme.TEAL)); shoot("appearance-teal") { SettingsColumn("Appearance", {}, flat = true, wide = true) { AppearancePage(noopActions) } } }
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w412dp-h900dp-xhdpi")
class AccentCustomRtlShots : ShotTest() {
    override val form = "accent-p412-rtl"
    override val rtl = true
    @Test fun page() { AccentChoice.set(compose.activity, AccentChoice(null, 0xFFE6B800.toInt())); shootPage() }
}

/** Behaviour: the Custom swatch opens the picker, a typed hex applies, a bad one cannot be applied, Cancel changes nothing. */
@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w412dp-h900dp-xhdpi")
class AccentCustomBehaviourTest {
    @get:org.junit.Rule val compose = createAndroidComposeRule<ComponentActivity>()
    private fun open() = compose.setContent { DeskLinkFixedTheme(compose.activity, true) { AppearancePage(noopActions) } }

    @Test fun typedHexIsApplied() {
        open()
        compose.onNodeWithContentDescription("Custom accent colour").performSemanticsAction(SemanticsActions.OnClick)
        compose.onNodeWithText("Hex colour").performTextReplacement("#12AB34")
        compose.onNodeWithText("Apply").performClick()
        assertEquals(AccentChoice(null, 0xFF12AB34.toInt()), AccentChoice.get(compose.activity))
    }

    @Test fun badHexCannotBeAppliedAndCancelChangesNothing() {
        open()
        compose.onNodeWithContentDescription("Custom accent colour").performSemanticsAction(SemanticsActions.OnClick)
        compose.onNodeWithText("Hex colour").performTextReplacement("#12AB3")
        compose.onNodeWithText("Use six hex digits, like #3A7BFF").assertExists()
        compose.onNodeWithText("Apply").performClick()
        assertEquals(AccentTheme.BLUE, AccentChoice.get(compose.activity).preset)
        compose.onNodeWithText("Cancel").performClick()
        assertEquals(AccentTheme.BLUE, AccentChoice.get(compose.activity).preset)
    }
}
