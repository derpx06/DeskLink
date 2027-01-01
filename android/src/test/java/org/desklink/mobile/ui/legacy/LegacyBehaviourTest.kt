/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.legacy

import android.view.View
import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.Box
import androidx.compose.material3.SnackbarHostState
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.platform.ComposeView
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTextClearance
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.longClick
import androidx.compose.ui.viewinterop.AndroidView
import org.desklink.mobile.ui.compose.DeskLinkTheme
import org.desklink.mobile.ui.compose.components.AlertDialogCompose
import org.desklink.mobile.ui.compose.components.DeskToast
import org.desklink.mobile.ui.compose.components.EncryptionDialog
import org.desklink.mobile.ui.compose.components.LocalInlineDialogs
import org.desklink.mobile.ui.compose.components.ShareContactsDialog
import org.desklink.mobile.ui.compose.components.TilePickerDialog
import org.desklink.mobile.ui.compose.screen.legacy.AppPrivacy
import org.desklink.mobile.ui.compose.screen.legacy.CustomDevicesScreen
import org.desklink.mobile.ui.compose.screen.legacy.CustomHostRow
import org.desklink.mobile.ui.compose.screen.legacy.FilterApp
import org.desklink.mobile.ui.compose.screen.legacy.HostCheck
import org.desklink.mobile.ui.compose.screen.legacy.NotificationFilterScreen
import org.desklink.mobile.ui.compose.screen.legacy.TrustedNetworksScreen
import org.desklink.mobile.ui.compose.screen.legacy.checkHost
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import org.robolectric.shadows.ShadowToast

/**
 * The ported legacy dialogs and screens with real clicks and the words a person reads: every confirm and cancel callback, the tap
 * protection's armed delay on the dialogs that start something, the address list's rules and undo, the networks list, the
 * notification apps, and the toast helper.
 */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w412dp-h900dp-xxhdpi")
class LegacyBehaviourTest {
    @get:Rule
    val compose = createAndroidComposeRule<ComponentActivity>()

    @After fun clear() = DeskToast.clear()

    private fun inline(content: @androidx.compose.runtime.Composable () -> Unit) = compose.setContent {
        DeskLinkTheme(compose.activity) { androidx.compose.runtime.CompositionLocalProvider(LocalInlineDialogs provides true) { content() } }
    }

    // ---- dialogs -------------------------------------------------------------------------------

    @Test fun shareContactsAsksFirstAndShareIsDeadUntilArmed() {
        compose.mainClock.autoAdvance = false
        val log = mutableListOf<String>()
        inline { ShareContactsDialog("arch-desk", { log += "share" }, { log += "cancel" }) }
        compose.onNodeWithText("Share contacts with arch-desk?").assertExists()
        compose.onNodeWithText("Share").assertIsNotEnabled()
        compose.mainClock.advanceTimeBy(500)
        compose.onNodeWithText("Share").assertIsEnabled()
        compose.onNodeWithText("Share").performClick()
        compose.onNodeWithText("Cancel").performClick()
        assertEquals(listOf("share", "cancel"), log)
    }

    @Test fun encryptionShowsTheTextAndOkCloses() {
        val log = mutableListOf<String>()
        inline { EncryptionDialog("My fingerprint\nAB:CD\n\nProtocol version 9") { log += "ok" } }
        compose.onNodeWithText("Encryption").assertExists()
        compose.onNodeWithText("My fingerprint", substring = true).assertExists()
        compose.onNodeWithText("OK").performClick()
        assertEquals(listOf("ok"), log)
    }

    @Test fun tilePickerPicksByName() {
        compose.mainClock.autoAdvance = false
        val log = mutableListOf<String>()
        inline { TilePickerDialog(listOf("Lock computer", "Keep awake", "Ring computer", "Send clipboard"), { log += "pick:$it" }, { log += "cancel" }) }
        compose.mainClock.advanceTimeBy(500)
        compose.onNodeWithText("Ring computer").performClick()
        compose.onNodeWithText("Cancel").performClick()
        assertEquals(listOf("pick:2", "cancel"), log)
    }

    @Test fun theFragmentsContentKeepsItsWordsAndCallbacks() {
        compose.mainClock.autoAdvance = false
        val log = mutableListOf<String>()
        compose.setContent {
            AndroidView(factory = { ctx ->
                ComposeView(ctx).also { AlertDialogCompose.bind(it, "Location access", "DeskLink needs it to read the Wi-Fi name.", "OK", "Cancel", { log += "ok" }, { log += "no" }, { log += "cancel" }) }
            })
        }
        compose.onNodeWithText("Location access").assertExists()
        compose.onNodeWithText("DeskLink needs it to read the Wi-Fi name.").assertExists()
        // The positive button ignores taps for the first moments (it goes on to a permission request).
        compose.onNodeWithText("OK").assertIsNotEnabled()
        compose.mainClock.advanceTimeBy(500)
        compose.onNodeWithText("OK").performClick()
        compose.onNodeWithText("Cancel").performClick()
        assertEquals(listOf("ok", "no"), log)
    }

    // ---- toasts --------------------------------------------------------------------------------

    @Test fun aToastInAnOpenScreenIsTheFlatBarAndAnotherReplacesIt() {
        compose.setContent { Box {} }
        DeskToast.show(compose.activity, "Saved")
        compose.onNodeWithText("Saved").assertExists()
        DeskToast.show(compose.activity, "Deleted", long = true)
        compose.onNodeWithText("Saved").assertDoesNotExist()
        compose.onNodeWithText("Deleted").assertExists()
        assertTrue(ShadowToast.getLatestToast() == null)
        DeskToast.clear()
        compose.onNodeWithText("Deleted").assertDoesNotExist()
    }

    @Test fun withoutAWindowTheSystemToastIsUsed() {
        compose.setContent { Box {} }
        DeskToast.show(compose.activity.applicationContext, "Sent")
        assertEquals("Sent", ShadowToast.getTextOfLatestToast())
        DeskToast.system(compose.activity, "Gone", true)
        assertEquals("Gone", ShadowToast.getTextOfLatestToast())
    }

    // ---- the address list ----------------------------------------------------------------------

    @Test fun addressRulesAreTheOldOnes() {
        val have = listOf("192.168.1.20", "my-pc.local")
        assertTrue(checkHost(" 10.0.0.5 ", have, -1) is HostCheck.Ok)
        assertEquals("10.0.0.5", (checkHost(" 10.0.0.5 ", have, -1) as HostCheck.Ok).host)
        assertTrue(checkHost("", have, -1) is HostCheck.Bad)
        assertTrue(checkHost("not an address!", have, -1) is HostCheck.Bad)
        assertEquals(org.desklink.mobile.R.string.device_host_duplicate, (checkHost("my-pc.local", have, -1) as HostCheck.Bad).message)
        // Saving an entry being edited without a change is allowed.
        assertTrue(checkHost("my-pc.local", have, 1) is HostCheck.Unchanged)
        assertTrue(checkHost("my-pc.local", have, 0) is HostCheck.Bad)
    }

    @Test fun addingAnAddressChecksItUnderTheFieldAndSavesOnlyAGoodOne() {
        val saved = mutableListOf<Pair<Int, String>>()
        inline { CustomDevicesScreen(emptyList(), SnackbarHostState(), {}, { i, h -> saved += i to h }, {}) }
        compose.onNode(androidx.compose.ui.test.hasSetTextAction()).performTextInput("not an address!")
        compose.onNodeWithText("Connect").performClick()
        compose.onNodeWithText("That address doesn’t look right. Use something like 192.168.1.20 or my-pc.local.").assertExists()
        assertTrue(saved.isEmpty())
        compose.onNode(androidx.compose.ui.test.hasSetTextAction()).performTextClearance()
        compose.onNode(androidx.compose.ui.test.hasSetTextAction()).performTextInput(" 192.168.1.9 ")
        compose.onNodeWithText("Connect").performClick()
        assertEquals(listOf(-1 to "192.168.1.9"), saved)
    }

    @Test fun tappingARowEditsItAndTheBinRemovesIt() {
        val saved = mutableListOf<Pair<Int, String>>()
        val deleted = mutableListOf<Int>()
        val rows = listOf(CustomHostRow("192.168.1.20", "Answered in 4 ms"), CustomHostRow("my-pc.local", "No answer. Check that DeskLink is open on it."))
        inline { CustomDevicesScreen(rows, SnackbarHostState(), {}, { i, h -> saved += i to h }, { deleted += it }) }
        compose.onNodeWithText("Answered in 4 ms").assertExists()
        compose.onNodeWithContentDescription("Remove my-pc.local").performClick()
        assertEquals(listOf(1), deleted)
        compose.onNodeWithText("my-pc.local").performClick()
        compose.onAllNodesWithText("my-pc.local").assertCountEquals(2) // the row and the field
        compose.onNodeWithText("Connect").performClick() // unchanged: saves nothing
        assertTrue(saved.isEmpty())
    }

    // ---- trusted networks ----------------------------------------------------------------------

    @Test fun trustedNetworksListAddAndRemoveAreAsked() {
        val log = mutableListOf<String>()
        val allow = mutableStateOf(false)
        inline { TrustedNetworksScreen(allow.value, listOf("Home"), "Cafe", {}, { log += "all:$it"; allow.value = it }, { log += "add:$it" }, { log += "remove:$it" }) }
        compose.onNodeWithText("Add Cafe").performClick()
        compose.onNodeWithText("Home").performClick()
        compose.onNodeWithText("Remove Home?").assertExists()
        compose.onNodeWithText("Cancel").performClick()
        compose.onNodeWithText("Home").performClick()
        compose.onNodeWithText("Remove").performClick()
        compose.onNodeWithText("Allow all").performClick()
        assertEquals(listOf("add:Cafe", "remove:Home", "all:true"), log)
        // Allow all hides the list and its button.
        compose.onNodeWithText("Add Cafe").assertDoesNotExist()
    }

    @Test fun anEmptyNetworkListSaysSo() {
        compose.setContent { DeskLinkTheme(compose.activity) { TrustedNetworksScreen(false, emptyList(), null, {}, {}, {}, {}) } }
        compose.onNodeWithText("No Wi-Fi chosen yet, so DeskLink looks for computers on none. Add the one you are on.").assertExists()
        // No name to offer: why, and the way to it.
        compose.onNodeWithText("Open Location settings").assertExists()
    }

    /** Without the location permission the list cannot be made, but going back to every network needs none. */
    @Test fun allowAllCanBeTurnedOnAgainWithoutThePermission() {
        val helper = org.desklink.mobile.helpers.TrustedNetworkHelper(compose.activity)
        helper.allNetworksAllowed = false
        val screen = org.robolectric.Robolectric.buildActivity(org.desklink.mobile.ui.TrustedNetworksActivity::class.java).setup()
        try {
            org.desklink.mobile.ui.TrustedNetworksActivity::class.java.getDeclaredMethod("chooseAllowAll", Boolean::class.javaPrimitiveType)
                .apply { isAccessible = true }.invoke(screen.get(), true)
            assertTrue(helper.allNetworksAllowed)
        } finally {
            helper.allNetworksAllowed = true
            screen.pause().stop().destroy()
        }
    }

    // ---- notification apps ---------------------------------------------------------------------

    @Test fun chooseAppsTogglesFiltersAndKeepsPrivacyPerApp() {
        val log = mutableListOf<String>()
        val apps = listOf(FilterApp("a.mail", "Mail", null, true), FilterApp("a.chat", "Chat", null, false))
        inline {
            run {
                NotificationFilterScreen(
                    screenOffOnly = false, allEnabled = false, apps = apps, privacyOf = { AppPrivacy(false, true) }, onBack = {},
                    onScreenOffOnly = { log += "off:$it" }, onAll = { log += "all:$it" }, onApp = { p, on -> log += "$p:$on" },
                    onPrivacy = { p, c, i -> log += "$p:contents=$c:images=$i" },
                )
            }
        }
        compose.onNodeWithText("Send notifications only if the screen is off").performClick()
        compose.onNodeWithText("All").performClick()
        compose.onNodeWithText("Chat").performClick()
        compose.onNodeWithText("Mail").performTouchInput { longClick() }
        compose.onNodeWithText("Privacy options").assertExists()
        compose.onNodeWithText("Block contents of notifications").performClick()
        compose.onNodeWithText("OK").performClick()
        assertEquals(listOf("off:true", "all:true", "a.chat:true", "a.mail:contents=true:images=true"), log)
        // A search narrows the list by name.
        compose.onNodeWithContentDescription("Search").performTextInput("mai")
        compose.onNodeWithText("Chat").assertDoesNotExist()
    }

    @Test fun whileTheAppsAreReadTheListIsNotShown() {
        compose.setContent {
            DeskLinkTheme(compose.activity) {
                NotificationFilterScreen(false, false, null, { AppPrivacy(false, false) }, {}, {}, {}, { _, _ -> }, { _, _, _ -> })
            }
        }
        compose.onNodeWithText("All").assertDoesNotExist()
        compose.onNodeWithText("Only the apps you turn on here send their notifications to your computer.").assertExists()
    }
}
