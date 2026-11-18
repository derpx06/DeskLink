/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.mousereceiver

import android.app.Application
import androidx.test.core.app.ApplicationProvider
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Shadows.shadowOf
import org.robolectric.RobolectricTestRunner

/** Without the permission everything is as it was; with it and consent the gate manages the service. */
@RunWith(RobolectricTestRunner::class)
class AccessibilityGateContextTest {
    private val app = ApplicationProvider.getApplicationContext<Application>()

    @Before fun fresh() {
        app.getSharedPreferences("accessibility_disclosure", 0).edit().clear().commit()
        androidx.preference.PreferenceManager.getDefaultSharedPreferences(app).edit().clear().commit()
        MouseReceiverService.instance = null
        AccessibilityGate.resetForTest()
    }

    @Test fun withoutThePermissionNothingIsManagedAndNothingIsSwitchedOn() {
        AccessibilitySetupActivity.acceptDisclosure(app)
        assertFalse(AccessibilityGate.canSelfToggle(app))
        assertFalse(AccessibilityGate.managed(app))
        assertFalse(AccessibilityGate.available(app))
        assertNull(AccessibilityGate.acquire(app, 10))
        assertFalse(AccessibilitySetupActivity.enabled(app))
    }

    @Test fun withPermissionButNoConsentItStillDoesNothing() {
        shadowOf(app).grantPermissions(android.Manifest.permission.WRITE_SECURE_SETTINGS)
        assertTrue(AccessibilityGate.canSelfToggle(app))
        assertFalse(AccessibilityGate.managed(app))
        assertNull(AccessibilityGate.acquire(app, 10))
    }

    @Test fun withPermissionAndConsentTheServiceCountsAsAvailableAndTheSettingDefaultsOn() {
        shadowOf(app).grantPermissions(android.Manifest.permission.WRITE_SECURE_SETTINGS)
        AccessibilitySetupActivity.acceptDisclosure(app)
        assertTrue(AccessibilityGate.keepOff(app))
        assertTrue(AccessibilityGate.available(app))
        androidx.preference.PreferenceManager.getDefaultSharedPreferences(app).edit().putBoolean(AccessibilityGate.KEY_KEEP_OFF, false).commit()
        assertFalse(AccessibilityGate.available(app))
    }

    @Test fun acquireSwitchesTheServiceOnInTheSystemListAndOffMarksItOurs() {
        shadowOf(app).grantPermissions(android.Manifest.permission.WRITE_SECURE_SETTINGS)
        AccessibilitySetupActivity.acceptDisclosure(app)
        // Robolectric runs the test on the main thread, so acquire does not wait; the list is written at once.
        AccessibilityGate.acquire(app)
        assertTrue(AccessibilitySetupActivity.enabled(app))
        AccessibilitySetupActivity.markRunning(app)
        AccessibilityGate.busyProbe = { false }
        shadowOf(android.os.Looper.getMainLooper()).idleFor(java.time.Duration.ofSeconds(61))
        assertFalse(AccessibilitySetupActivity.enabled(app))
        assertFalse("our own switch-off is not Android's", AccessibilitySetupActivity.stoppedByAndroid(app))
    }

    @Test fun aBusySessionIsNeverSwitchedOff() {
        shadowOf(app).grantPermissions(android.Manifest.permission.WRITE_SECURE_SETTINGS)
        AccessibilitySetupActivity.acceptDisclosure(app)
        AccessibilityGate.acquire(app)
        AccessibilityGate.busyProbe = { true }
        shadowOf(android.os.Looper.getMainLooper()).idleFor(java.time.Duration.ofSeconds(300))
        assertTrue(AccessibilitySetupActivity.enabled(app))
        AccessibilityGate.busyProbe = { false }
        AccessibilityGate.sessionEnded(app)
        shadowOf(android.os.Looper.getMainLooper()).idleFor(java.time.Duration.ofSeconds(2))
        assertFalse("off right after a session ends", AccessibilitySetupActivity.enabled(app))
    }
}
