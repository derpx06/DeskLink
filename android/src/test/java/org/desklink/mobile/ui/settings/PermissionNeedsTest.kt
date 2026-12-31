/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.settings

import android.app.Application
import androidx.test.core.app.ApplicationProvider
import org.desklink.mobile.helpers.PermissionRecovery
import org.desklink.mobile.ui.compose.screen.settings.PermissionNeeds
import org.desklink.mobile.ui.compose.screen.settings.permissionRows
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class PermissionNeedsTest {
    @get:org.junit.Rule val compose = androidx.compose.ui.test.junit4.createComposeRule()

    /** Accessibility and notification access start after the person is back: the lists are read again when they do. */
    @Test
    fun aListOfPermissionsIsReadAgainWhenAnAccessStartsAfterTheReturn() {
        val seen = mutableListOf<Int>()
        compose.setContent { seen += org.desklink.mobile.ui.compose.screen.settings.rememberResumeTick() }
        compose.waitForIdle()
        val before = seen.last()
        org.desklink.mobile.helpers.PluginAccess.changed()
        compose.waitForIdle()
        assertTrue("$before -> $seen", seen.last() != before)
    }

    private val app = ApplicationProvider.getApplicationContext<Application>()

    @Test
    fun permissionsNothingUsesAreNotCountedAsWaiting() {
        val nothing = permissionRows(app, "Desk", {}, PermissionNeeds(accessibility = false, notificationAccess = false, calls = false, contacts = false))
        val waiting = nothing.filter { !it.granted && !it.unknown }.map { it.title }
        assertFalse("accessibility is not waiting when no feature needs it: $waiting", waiting.any { it.contains("ccessibility") })
        assertFalse(waiting.any { it.contains("otification access", ignoreCase = true) })
        assertTrue("no calls row when calls are off", nothing.none { it.title == app.getString(org.desklink.mobile.R.string.settings_perm_calls) })
    }

    @Test
    fun aFeatureThatIsOnMakesItsPermissionWaiting() {
        val all = permissionRows(app, "Desk", {}, PermissionNeeds())
        val waiting = all.filter { !it.granted && !it.unknown }.map { it.title }
        assertTrue(waiting.any { it == app.getString(org.desklink.mobile.R.string.settings_perm_calls) })
        assertTrue(waiting.any { it == app.getString(org.desklink.mobile.R.string.settings_perm_contacts) })
    }

    @Test
    fun anAllowThatAndroidWillNotAnswerOpensTheAppsPermissionPage() {
        assertTrue(PermissionRecovery.mustOpenSettings(askedBefore = true, showsRationale = false))
        assertFalse("never asked: ask", PermissionRecovery.mustOpenSettings(askedBefore = false, showsRationale = false))
        assertFalse("denied once: Android still asks", PermissionRecovery.mustOpenSettings(askedBefore = true, showsRationale = true))
        assertEquals(emptyList<String>(), PermissionRecovery.blocked(app, listOf("android.permission.CAMERA")))
    }

    @Test
    fun anAnswerThatCameBackBeforeAnyoneCouldReadADialogMeansTheSystemDidNotAsk() {
        assertTrue(PermissionRecovery.systemDidNotAsk(elapsedMs = 80, anyGranted = false))
        assertFalse("a person took a second to answer", PermissionRecovery.systemDidNotAsk(elapsedMs = 1_500, anyGranted = false))
        assertFalse("granted is granted", PermissionRecovery.systemDidNotAsk(elapsedMs = 80, anyGranted = true))
    }

    @Test
    fun aDeviceThatCannotCallIsNeverAskedForCallPermissions() {
        val app = org.robolectric.RuntimeEnvironment.getApplication()
        org.robolectric.Shadows.shadowOf(app.getSystemService(android.telephony.TelephonyManager::class.java)).setPhoneType(android.telephony.TelephonyManager.PHONE_TYPE_NONE)
        assertFalse(permissionRows(app, "Desk", {}, PermissionNeeds()).any { it.id == "calls" })
    }
}
