/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.shots

import android.Manifest
import androidx.activity.ComponentActivity
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import org.desklink.mobile.helpers.PermissionRecovery
import org.desklink.mobile.ui.compose.DeskLinkFixedTheme
import org.desklink.mobile.ui.compose.components.PrimerGate
import org.desklink.mobile.ui.compose.components.PrimerHost
import org.desklink.mobile.ui.compose.components.PrimerKind
import org.desklink.mobile.ui.compose.components.PrimerPolicy
import org.desklink.mobile.ui.compose.components.PrimerSession
import org.desklink.mobile.ui.compose.components.PrimerTable
import org.desklink.mobile.ui.compose.components.SEND_TAP_DELAY_MS
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** The permission primer: when it is shown, what its buttons start, what "Not now" remembers. Literal labels, real clicks. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w412dp-h900dp-xxhdpi")
class PrimerBehaviourTest {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()

    @Before @After fun clean() { PrimerSession.reset(); PrimerGate.pending.value = null; PrimerGate.unregister(compose.activity) }

    private fun host() = compose.setContent { DeskLinkFixedTheme(compose.activity, false) { PrimerHost() } }
    private val camera = arrayOf(Manifest.permission.CAMERA)

    @Test fun thePolicyTable() {
        // known, granted, blocked, silenced, auto
        assertEquals(PrimerKind.NONE, PrimerPolicy.decide(true, true, false, false, false))
        assertEquals(PrimerKind.NONE, PrimerPolicy.decide(false, false, false, false, false))
        assertEquals(PrimerKind.ASK, PrimerPolicy.decide(true, false, false, false, false))
        assertEquals(PrimerKind.SETTINGS, PrimerPolicy.decide(true, false, true, false, false))
        assertEquals(PrimerKind.SKIP, PrimerPolicy.decide(true, false, false, true, true))
        assertEquals("a tap shows it again", PrimerKind.ASK, PrimerPolicy.decide(true, false, false, true, false))
        assertEquals(PrimerKind.SKIP, PrimerPolicy.decide(true, false, true, true, true))
        assertEquals("an unknown permission is never primed, auto or not", PrimerKind.NONE, PrimerPolicy.decide(false, false, false, false, true))
        assertEquals("a tap on a blocked, silenced one opens settings", PrimerKind.SETTINGS, PrimerPolicy.decide(true, false, true, true, false))
    }

    @Test fun everyEntryIsShortAndNoPermissionIsInTwoEntries() {
        for (s in PrimerTable.all) assertTrue("${s.id} gives one short reason", compose.activity.getString(s.reason).length in 20..110)
        val all = PrimerTable.all.flatMap { it.permissions }
        assertEquals(all.size, all.toSet().size)
        assertEquals("camera", PrimerTable.forPermissions(camera.asList())?.id)
        assertEquals("calls", PrimerTable.forPermissions(listOf(Manifest.permission.CALL_PHONE))?.id)
        assertNull(PrimerTable.forPermissions(listOf("android.permission.NOPE")))
    }

    @Test fun nothingIsShownAndTheRequestGoesStraightOnWhenNoPrimerIsHosted() {
        var launched = 0
        PrimerGate.request(compose.activity, camera) { launched++ }
        assertEquals(1, launched)
        assertNull(PrimerGate.pending.value)
    }

    @Test fun theCameraPrimerAsksWhyAndContinueStartsThePromptOnlyOnceArmed() {
        compose.mainClock.autoAdvance = false
        // The request is up before the window opens, as a dialog's own composition is (see SheetsBehaviourTest).
        PrimerGate.register(compose.activity)
        var launched = 0
        PrimerGate.request(compose.activity, camera) { launched++ }
        host()
        compose.onNodeWithText("Allow the camera?").assertExists()
        compose.onNodeWithText("Not now").assertExists()
        compose.onNodeWithText("Continue").performClick()
        assertEquals("a tap in the first moments starts nothing", 0, launched)
        compose.mainClock.advanceTimeBy(SEND_TAP_DELAY_MS + 100)
        compose.onNodeWithText("Continue").performClick()
        assertEquals(1, launched)
        assertNull(PrimerGate.pending.value)
    }

    @Test fun notNowIsRememberedForAnAutomaticAskAndShownAgainOnATap() {
        host()
        var launched = 0
        var declined = 0
        PrimerGate.request(compose.activity, camera, auto = true, declined = { declined++ }) { launched++ }
        compose.onNodeWithText("Not now").performClick()
        assertEquals(1, declined)
        // The app asks by itself again: no primer, no prompt.
        PrimerGate.request(compose.activity, camera, auto = true, declined = { declined++ }) { launched++ }
        assertNull(PrimerGate.pending.value)
        assertEquals(2, declined)
        assertEquals(0, launched)
        // The person taps the feature: shown again.
        PrimerGate.request(compose.activity, camera, declined = { declined++ }) { launched++ }
        assertNotNull(PrimerGate.pending.value)
    }

    @Test fun aRevokedPermissionIsAskedAboutFirstAndOnlyAnImmediateNoShowsOpenSettings() {
        host()
        PermissionRecovery.markAsked(compose.activity, camera.asList()) // asked before, and Robolectric offers no rationale
        var launched = 0
        var declined = 0
        PermissionRecovery.requestOrExplain(compose.activity, camera, onDeclined = { declined++ }) { launched++ }
        compose.waitForIdle()
        compose.mainClock.advanceTimeBy(SEND_TAP_DELAY_MS + 600)
        compose.onNodeWithText("Allow the camera?").assertIsDisplayed()
        compose.onNodeWithText("Open settings").assertDoesNotExist()
        compose.onNodeWithText("Continue").performClick()
        assertEquals("Continue starts Android's prompt", 1, launched)
        // Android answered at once without asking: now the Open settings primer.
        assertTrue(PermissionRecovery.onResult(compose.activity, false, declined = { declined++ }))
        compose.waitForIdle()
        compose.mainClock.advanceTimeBy(SEND_TAP_DELAY_MS + 600)
        compose.onNodeWithText("Camera access is off").assertIsDisplayed()
        compose.onNodeWithText("Continue").assertDoesNotExist()
        compose.onNodeWithText("Open settings").performClick()
        assertEquals(1, declined)
    }

    /** A slow phone's automatic "no" for a permission known to be refused for good still ends in Open settings, not in nothing. */
    @Test fun aSlowAutomaticNoOnABlockedPermissionStillOffersSettings() {
        host()
        PermissionRecovery.markAsked(compose.activity, camera.asList())
        PermissionRecovery.requestOrExplain(compose.activity, camera) { }
        compose.waitForIdle()
        compose.mainClock.advanceTimeBy(SEND_TAP_DELAY_MS + 600)
        compose.onNodeWithText("Continue").performClick()
        assertTrue(PermissionRecovery.onResult(compose.activity, false, now = android.os.SystemClock.elapsedRealtime() + 2_000))
        assertEquals(camera.asList(), PermissionRecovery.blocked(compose.activity, camera.asList()))
    }

    /** Refused for good once, allowed and taken away again in Settings: Android does ask, and a dialog closed after a while is no answer. */
    @Test fun aDialogClosedAfterAWhileIsNotTakenForTheOldBlock() {
        host()
        PermissionRecovery.markAsked(compose.activity, camera.asList())
        ask()
        assertEquals(false, answer())
        assertEquals(emptyList<String>(), PermissionRecovery.blocked(compose.activity, camera.asList()))
    }

    @Test fun aSlowNoIsAnAnswerNotABlockWhileAndroidWouldStillExplain() {
        // A rationale on offer: Android will ask again, so a slow Deny is an answer and shows nothing; with none left it is "don't ask again".
        assertEquals(false, PermissionRecovery.deniedForGood(anyGranted = false, showedRationale = true, showsRationale = true))
        assertEquals(true, PermissionRecovery.deniedForGood(anyGranted = false, showedRationale = true, showsRationale = false))
        assertEquals(false, PermissionRecovery.deniedForGood(anyGranted = true, showedRationale = true, showsRationale = false))
        assertNull(PrimerGate.pending.value)
    }

    @Test fun closingAndroidsDialogIsNoAnswerAndTheSecondRealNoIsFinal() {
        host()
        val system = org.robolectric.Shadows.shadowOf(compose.activity.packageManager)
        ask()
        // Back on Android's dialog the first time: nothing granted, no rationale before or after. It asks again next time.
        assertEquals(false, answer())
        assertEquals(emptyList<String>(), PermissionRecovery.blocked(compose.activity, camera.asList()))
        system.setShouldShowRequestPermissionRationale(camera[0], true)
        ask()
        system.setShouldShowRequestPermissionRationale(camera[0], false)
        assertEquals(true, answer())
        assertEquals(camera.asList(), PermissionRecovery.blocked(compose.activity, camera.asList()))
    }

    private fun answer() = PermissionRecovery.onResult(compose.activity, false, now = android.os.SystemClock.elapsedRealtime() + 5_000)

    private fun ask() {
        PermissionRecovery.requestOrExplain(compose.activity, camera) { }
        compose.waitForIdle()
        compose.mainClock.advanceTimeBy(SEND_TAP_DELAY_MS + 600)
        compose.onNodeWithText("Continue").performClick()
    }

    @Test fun aRequestFromAnActivityWithNoHostIsNeverParkedWhateverOtherActivitiesHost() {
        host() // compose.activity hosts; the other one does not
        val other = org.robolectric.Robolectric.buildActivity(ComponentActivity::class.java).create().get()
        var launched = 0
        PrimerGate.request(other, camera) { launched++ }
        assertEquals(1, launched)
        assertNull(PrimerGate.pending.value)
    }

    @Test fun aPendingPrimerIsDroppedWithItsActivitySoItNeverResurfaces() {
        PrimerGate.register(compose.activity)
        PrimerGate.request(compose.activity, camera) { }
        assertNotNull(PrimerGate.pending.value)
        PrimerGate.unregister(compose.activity)
        assertNull(PrimerGate.pending.value)
    }

    @Test fun aDroppedPrimerIsDeclinedAndASecondRequestDoesNotReplaceTheFirst() {
        PrimerGate.register(compose.activity)
        var first = 0; var second = 0; var secondLaunched = 0
        PrimerGate.request(compose.activity, camera, declined = { first++ }) { }
        val up = PrimerGate.pending.value
        assertNotNull(up)
        assertEquals(false, PrimerGate.request(compose.activity, camera, declined = { second++ }) { secondLaunched++ })
        assertEquals("the second is refused, not parked", 1, second)
        assertEquals(0, secondLaunched)
        assertEquals("the first is still the one up", up, PrimerGate.pending.value)
        assertEquals(0, first)
        PrimerGate.unregister(compose.activity)
        assertEquals("a primer taken with its activity is declined", 1, first)
        assertNull(PrimerGate.pending.value)
    }
}
