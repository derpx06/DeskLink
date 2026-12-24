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

    /** The owner's report: Accessibility switched on by hand went off again by itself. */
    @Test fun aServiceThePersonSwitchedOnIsNeverSwitchedOff() {
        shadowOf(app).grantPermissions(android.Manifest.permission.WRITE_SECURE_SETTINGS)
        AccessibilitySetupActivity.acceptDisclosure(app)
        val ours = android.content.ComponentName(app, MouseReceiverService::class.java).flattenToString()
        android.provider.Settings.Secure.putString(app.contentResolver, android.provider.Settings.Secure.ENABLED_ACCESSIBILITY_SERVICES, ours)
        AccessibilityGate.busyProbe = { false }
        AccessibilityGate.acquire(app)
        AccessibilityGate.sessionEnded(app)
        AccessibilityGate.released(app)
        shadowOf(android.os.Looper.getMainLooper()).idleFor(java.time.Duration.ofSeconds(300))
        assertTrue(AccessibilitySetupActivity.enabled(app))
        // Unless they then say "keep it off when not in use".
        AccessibilityGate.keepOffNow(app)
        shadowOf(android.os.Looper.getMainLooper()).idleFor(java.time.Duration.ofSeconds(90))
        assertFalse(AccessibilitySetupActivity.enabled(app))
    }

    /** A link that drops for a moment while Glide is armed switched the service off after 1 s, and on again at the reconnect. */
    @Test fun aShortDropLeavesTheServiceOn() {
        shadowOf(app).grantPermissions(android.Manifest.permission.WRITE_SECURE_SETTINGS)
        AccessibilitySetupActivity.acceptDisclosure(app)
        AccessibilityGate.acquire(app)
        AccessibilityGate.busyProbe = { false }
        AccessibilityGate.released(app)
        shadowOf(android.os.Looper.getMainLooper()).idleFor(java.time.Duration.ofSeconds(50))
        assertTrue(AccessibilitySetupActivity.enabled(app))
        shadowOf(android.os.Looper.getMainLooper()).idleFor(java.time.Duration.ofSeconds(30))
        assertFalse(AccessibilitySetupActivity.enabled(app))
    }

    /** Listed but never started: "available" said all was well while Glide did nothing. */
    @Test fun aServiceThatWillNotStartIsNotCalledAvailable() {
        shadowOf(app).grantPermissions(android.Manifest.permission.WRITE_SECURE_SETTINGS)
        AccessibilitySetupActivity.acceptDisclosure(app)
        val worker = Thread { AccessibilityGate.acquire(app) }.apply { start() }
        // Robolectric's clock stands still for the worker: it is moved on until the wait is over.
        val end = System.nanoTime() + 20_000_000_000L
        while (worker.isAlive && System.nanoTime() < end) { android.os.SystemClock.sleep(100); Thread.sleep(5) }
        assertFalse(worker.isAlive)
        assertFalse(AccessibilityGate.available(app))
        AccessibilityGate.serviceConnected()
        assertTrue(AccessibilityGate.available(app))
    }

    /** The desk gives a pointer at the edge 1 s: a short wait never takes the service out and puts it back (300 ms more) nor calls it broken. */
    @Test fun aShortWaitNeverRestartsTheService() {
        shadowOf(app).grantPermissions(android.Manifest.permission.WRITE_SECURE_SETTINGS)
        AccessibilitySetupActivity.acceptDisclosure(app)
        val ours = android.content.ComponentName(app, MouseReceiverService::class.java).flattenToString()
        fun wentMissing(waitMs: Long): Boolean {
            android.provider.Settings.Secure.putString(app.contentResolver, android.provider.Settings.Secure.ENABLED_ACCESSIBILITY_SERVICES, ours)
            var missing = false
            val worker = Thread { AccessibilityGate.acquire(app, waitMs) }.apply { start() }
            val end = System.nanoTime() + 20_000_000_000L
            while (worker.isAlive && System.nanoTime() < end) {
                if (!AccessibilitySetupActivity.enabled(app)) missing = true
                android.os.SystemClock.sleep(20); Thread.sleep(5)
            }
            assertFalse(worker.isAlive)
            return missing
        }
        assertFalse(wentMissing(800))
        assertTrue(AccessibilityGate.available(app))
        assertTrue("the full wait does restart it", wentMissing(2_000))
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
