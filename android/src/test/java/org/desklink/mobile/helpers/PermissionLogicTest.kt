/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.helpers

import android.content.Intent
import org.desklink.mobile.helpers.NotificationAccessRoute.Route
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class PermissionLogicTest {
    @Test fun accessRouteDecisions() {
        assertEquals(Route.ALREADY_ON, NotificationAccessRoute.decide(true, true, 34))
        assertEquals(Route.SYSTEM_PAGE, NotificationAccessRoute.decide(false, true, 32))
        assertEquals(Route.SYSTEM_PAGE, NotificationAccessRoute.decide(false, false, 34))
        assertEquals(Route.GUIDED_STEPS, NotificationAccessRoute.decide(false, true, 34))
        assertEquals(Route.GUIDED_STEPS, NotificationAccessRoute.decide(false, null, 33))
    }

    @Test fun rebindIsRateLimitedAndNeedsAccessWithoutConnection() {
        val gap = ListenerRebind.MIN_INTERVAL_MS
        assertTrue(ListenerRebind.shouldRebind(5, 0, accessGranted = true, connected = false))
        assertFalse(ListenerRebind.shouldRebind(5, 0, accessGranted = false, connected = false))
        assertFalse(ListenerRebind.shouldRebind(5, 0, accessGranted = true, connected = true))
        assertFalse(ListenerRebind.shouldRebind(gap, 1, accessGranted = true, connected = false))
        assertTrue(ListenerRebind.shouldRebind(gap + 1, 1, accessGranted = true, connected = false))
    }

    @Test fun aListenerAndroidIsStillStartingIsNotCalledStopped() {
        assertFalse(ListenerRebind.stuck(unbound = true, firstAt = 0, now = 9_000))
        assertFalse(ListenerRebind.stuck(unbound = true, firstAt = 1_000, now = 2_000))
        assertTrue(ListenerRebind.stuck(unbound = true, firstAt = 1_000, now = 6_000))
        assertFalse(ListenerRebind.stuck(unbound = false, firstAt = 1_000, now = 60_000))
    }

    @Test fun oemCandidatesPerManufacturerEndWithTheGenericList() {
        val xiaomi = OemBackground.candidates("Xiaomi", "p")
        assertEquals("com.miui.securitycenter", xiaomi.first().component?.packageName)
        assertEquals("com.oplus.battery", OemBackground.candidates("realme", "p").first().component?.packageName)
        assertEquals("com.samsung.android.lool", OemBackground.candidates("samsung", "p").first().component?.packageName)
        assertEquals(1, OemBackground.candidates("google", "p").size)
        for (m in listOf("xiaomi", "oppo", "samsung", "google")) assertEquals(android.provider.Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS, OemBackground.candidates(m, "p").last().action)
    }

    @Test fun oemPicksFirstResolvableElseNull() {
        val list = OemBackground.candidates("xiaomi", "p")
        assertEquals(list[1], OemBackground.pick(list) { it === list[1] || it === list[2] })
        assertEquals(list.last(), OemBackground.pick(list) { it === list.last() })
        assertNull(OemBackground.pick(list) { false })
    }

    @Test fun oemIsSettledByAVisitHoweverThePersonGotThere() {
        // No signal for autostart outside Xiaomi: the visit is what counts there.
        val app = androidx.test.core.app.ApplicationProvider.getApplicationContext<android.content.Context>()
        assertNull(OemBackground.autostartAllowed(app, "realme"))
        assertTrue(OemBackground.settled(app, visited = true))
        assertFalse(OemBackground.settled(app, visited = false))
        // Every way there counts as the visit (Home's Fix did not, so the need stayed listed for good).
        val prefs = androidx.preference.PreferenceManager.getDefaultSharedPreferences(app)
        prefs.edit().clear().commit()
        OemBackground.open(app, "realme")
        assertTrue(prefs.getBoolean(org.desklink.mobile.ui.compose.screen.settings.KEY_OEM_VISITED, false))
    }

    @Test fun batteryFallsBackToTheListWhenTheDialogCannotResolve() {
        assertEquals(android.provider.Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS, BatteryExemption.intent(true, "p").action)
        assertEquals(android.provider.Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS, BatteryExemption.intent(false, "p").action)
    }

    @Test fun watchdogNotifiesOnceWhenWantedAndGone() {
        assertTrue(ServiceWatchdog.shouldNotify(wanted = true, alive = false, told = false))
        assertFalse(ServiceWatchdog.shouldNotify(true, false, told = true))
        assertFalse(ServiceWatchdog.shouldNotify(true, alive = true, told = false))
        assertFalse(ServiceWatchdog.shouldNotify(wanted = false, alive = false, told = false))
    }

    @Test fun lanListenerFailureNeedsAProviderThatCouldNotBind() {
        assertTrue(LanListener.failed(providerExists = true, tcpUp = false))
        assertFalse(LanListener.failed(true, true))
        assertFalse(LanListener.failed(false, false))
    }

    @Test fun deniedForGoodNeedsNothingGrantedAndNoRationale() {
        assertTrue(PermissionRecovery.deniedForGood(anyGranted = false, showedRationale = true, showsRationale = false))
        assertFalse("the dialog was only closed", PermissionRecovery.deniedForGood(anyGranted = false, showedRationale = false, showsRationale = false))
        assertFalse(PermissionRecovery.deniedForGood(anyGranted = false, showedRationale = false, showsRationale = true))
        assertFalse(PermissionRecovery.deniedForGood(anyGranted = true, showedRationale = true, showsRationale = false))
    }
}
